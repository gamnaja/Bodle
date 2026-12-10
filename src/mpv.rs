use std::ffi::{c_char, c_void, CStr, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: isize, flags: u32) -> isize;
    fn GetProcAddress(module: isize, name: *const c_char) -> *const c_void;
    fn FreeLibrary(module: isize) -> i32;
}

#[repr(C)]
struct Event {
    id: i32,
    error: i32,
    tag: u64,
    data: *const c_void,
}
#[repr(C)]
struct FileEnd {
    reason: i32,
    error: i32,
}
pub enum Update {
    None,
    Loaded,
    SeekReply(bool),
    End(Option<String>),
    Shutdown,
    Other,
}
type Ctx = *mut c_void;
type OptionFn = unsafe extern "C" fn(Ctx, *const c_char, *const c_char) -> i32;
type Cmd = unsafe extern "C" fn(Ctx, *const *const c_char) -> i32;
type Get = unsafe extern "C" fn(Ctx, *const c_char) -> *mut c_char;
type ErrorFn = unsafe extern "C" fn(i32) -> *const c_char;
pub struct Player {
    module: isize,
    ctx: Ctx,
    option: OptionFn,
    set: OptionFn,
    get: Get,
    cmd: Cmd,
    cmd_async: unsafe extern "C" fn(Ctx, u64, *const *const c_char) -> i32,
    free: unsafe extern "C" fn(*mut c_void),
    init: unsafe extern "C" fn(Ctx) -> i32,
    wait: unsafe extern "C" fn(Ctx, f64) -> *const Event,
    destroy: unsafe extern "C" fn(Ctx),
    error: ErrorFn,
}
impl Player {
    pub fn new(dll: &Path) -> Result<Self, String> {
        unsafe {
            let name: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
            let module = LoadLibraryExW(name.as_ptr(), 0, 0x1100);
            if module == 0 {
                return Err(crate::strings::engine_open_failed(
                    &dll.display().to_string(),
                    &std::io::Error::last_os_error().to_string(),
                ));
            }
            macro_rules! sym {
                ($n:literal,$ty:ty) => {{
                    let p = GetProcAddress(module, concat!($n, "\0").as_ptr().cast());
                    if p.is_null() {
                        FreeLibrary(module);
                        return Err(crate::strings::engine_missing($n));
                    }
                    std::mem::transmute::<*const c_void, $ty>(p)
                }};
            }
            let create = sym!("mpv_create", unsafe extern "C" fn() -> Ctx);
            let mut p = Self {
                module,
                ctx: null_mut(),
                option: sym!("mpv_set_option_string", OptionFn),
                set: sym!("mpv_set_property_string", OptionFn),
                get: sym!("mpv_get_property_string", Get),
                cmd: sym!("mpv_command", Cmd),
                cmd_async: sym!(
                    "mpv_command_async",
                    unsafe extern "C" fn(Ctx, u64, *const *const c_char) -> i32
                ),
                free: sym!("mpv_free", unsafe extern "C" fn(*mut c_void)),
                init: sym!("mpv_initialize", unsafe extern "C" fn(Ctx) -> i32),
                wait: sym!(
                    "mpv_wait_event",
                    unsafe extern "C" fn(Ctx, f64) -> *const Event
                ),
                destroy: sym!("mpv_terminate_destroy", unsafe extern "C" fn(Ctx)),
                error: sym!("mpv_error_string", ErrorFn),
            };
            p.ctx = create();
            if p.ctx.is_null() {
                return Err(crate::strings::engine_init_failed().into());
            }
            Ok(p)
        }
    }
    fn check(&self, code: i32) -> Result<(), String> {
        if code < 0 {
            Err(unsafe { CStr::from_ptr((self.error)(code)) }
                .to_string_lossy()
                .into_owned())
        } else {
            Ok(())
        }
    }
    pub fn initialize(&self, host: Option<isize>, resume_dir: Option<&Path>) -> Result<(), String> {
        let mut options = vec![
            ("config", "no"),
            ("load-scripts", "no"),
            ("osc", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("terminal", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("audio-display", "embedded-first"),
            ("sub-auto", "exact"),
            ("slang", "ko,kor,en,eng"),
            ("sub-codepage", "auto"),
            ("audio-file-auto", "exact"),
            ("screenshot-directory", ""),
            ("ytdl", "no"),
        ];
        let id = host.unwrap_or(0).to_string();
        let resume_path = resume_dir
            .filter(|dir| std::fs::create_dir_all(dir).is_ok())
            .map(Path::to_string_lossy);
        if let Some(path) = resume_path.as_deref() {
            options.extend([
                ("watch-later-directory", path),
                ("watch-later-options", "start"),
                ("resume-playback-check-mtime", "yes"),
            ]);
        } else {
            options.push(("resume-playback", "no"));
        }
        if host.is_some() {
            options.extend([
                ("wid", id.as_str()),
                ("vo", "gpu,direct3d"),
                ("hwdec", "auto-safe"),
            ]);
        } else {
            options.extend([("vo", "null"), ("ao", "null"), ("hwdec", "no")]);
        }
        for (k, v) in options {
            self.opt(k, v).map_err(|e| format!("{k}: {e}"))?;
        }
        self.check(unsafe { (self.init)(self.ctx) })
    }
    /// The hidden engine behind timeline thumbnails: no window, no sound, no subtitles, exact
    /// seeks decoded for speed (a keyframe can sit far from the pointer), and frames scaled to fit 320x240.
    pub fn initialize_thumbs(&self) -> Result<(), String> {
        for (k, v) in [
            ("config", "no"),
            ("load-scripts", "no"),
            ("terminal", "no"),
            ("idle", "yes"),
            ("keep-open", "always"),
            ("pause", "yes"),
            ("vo", "null"),
            ("ao", "null"),
            ("audio", "no"),
            ("sid", "no"),
            ("sub-auto", "no"),
            ("audio-file-auto", "no"),
            ("hwdec", "no"),
            ("hr-seek", "yes"),
            ("hr-seek-framedrop", "yes"),
            ("vd-lavc-skiploopfilter", "all"),
            ("vd-lavc-fast", "yes"),
            ("resume-playback", "no"),
            ("ytdl", "no"),
            ("vf", "scale=w=320:h=240:force_original_aspect_ratio=decrease"),
        ] {
            self.opt(k, v).map_err(|e| format!("{k}: {e}"))?;
        }
        self.check(unsafe { (self.init)(self.ctx) })
    }
    /// Waits up to `timeout` seconds for the next event and returns its id (0: none).
    pub fn wait_id(&self, timeout: f64) -> i32 {
        unsafe { (*(self.wait)(self.ctx, timeout)).id }
    }
    pub fn save_resume_position(&self, seek_target: Option<f64>) {
        if self.get("resume-playback").as_deref() != Some("yes")
            || self.get("seekable").as_deref() != Some("yes")
        {
            return;
        }
        if let Some(target) = seek_target {
            if (self.number("time-pos") - target).abs() > 0.2
                && self.command(&["seek", &target.to_string(), "absolute+exact"]).is_ok()
            {
                let deadline = Instant::now() + Duration::from_millis(500);
                while Instant::now() < deadline && (self.number("time-pos") - target).abs() > 0.2 {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        if self.get("eof-reached").as_deref() == Some("yes") {
            let _ = self.command(&["delete-watch-later-config"]);
        } else if self.number("time-pos") > 0. {
            let _ = self.command(&["write-watch-later-config"]);
        }
    }
    fn opt(&self, k: &str, v: &str) -> Result<(), String> {
        self.pair(self.option, k, v)
    }
    fn pair(&self, f: OptionFn, k: &str, v: &str) -> Result<(), String> {
        let k = CString::new(k).map_err(|e| e.to_string())?;
        let v = CString::new(v).map_err(|e| e.to_string())?;
        self.check(unsafe { f(self.ctx, k.as_ptr(), v.as_ptr()) })
    }
    pub fn set(&self, k: &str, v: &str) -> Result<(), String> {
        self.pair(self.set, k, v)
    }
    pub fn get(&self, k: &str) -> Option<String> {
        let k = CString::new(k).ok()?;
        unsafe {
            let p = (self.get)(self.ctx, k.as_ptr());
            if p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.free)(p.cast());
            Some(s)
        }
    }
    pub fn number(&self, k: &str) -> f64 {
        self.get(k).and_then(|x| x.parse().ok()).unwrap_or(0.)
    }
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let a = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let p = a
            .iter()
            .map(|s| s.as_ptr())
            .chain(Some(null()))
            .collect::<Vec<_>>();
        self.check(unsafe { (self.cmd)(self.ctx, p.as_ptr()) })
    }
    pub fn event(&self) -> Update {
        unsafe {
            let e = &*(self.wait)(self.ctx, 0.);
            match e.id {
                0 => Update::None,
                1 => Update::Shutdown,
                5 if e.tag == 1 => Update::SeekReply(e.error >= 0),
                8 => Update::Loaded,
                7 if !e.data.is_null() => {
                    let f = &*e.data.cast::<FileEnd>();
                    Update::End(if f.reason == 4 {
                        self.check(f.error).err()
                    } else {
                        None
                    })
                }
                _ => Update::Other,
            }
        }
    }
    pub fn set_speed(&self, s: f64) -> Result<(), String> {
        self.set("speed", &s.to_string())
    }
    pub fn seek_async(&self, target: f64) -> Result<(), String> {
        let target = CString::new(target.to_string()).unwrap();
        let args = [
            c"seek".as_ptr(),
            target.as_ptr(),
            c"absolute+exact".as_ptr(),
            null(),
        ];
        self.check(unsafe { (self.cmd_async)(self.ctx, 1, args.as_ptr()) })
    }
    pub fn tracks(&self) -> Vec<Track> {
        (0..self.number("track-list/count") as usize)
            .map(|n| {
                let field = |s: &str| self.get(&format!("track-list/{n}/{s}")).unwrap_or_default();
                Track {
                    id: field("id"),
                    kind: field("type"),
                    lang: field("lang"),
                    title: field("title"),
                    file: field("external-filename"),
                    external: field("external") == "yes",
                    selected: field("selected") == "yes",
                    default: field("default") == "yes",
                    albumart: field("albumart") == "yes",
                }
            })
            .collect()
    }
    pub fn pick_tracks(&self) {
        let ts = self.tracks();
        if let Some(t) = ts.iter().filter(|t| t.kind == "sub").max_by_key(|t| {
            (
                t.external,
                t.lang == "kor" || t.lang == "ko",
                t.default,
                t.selected,
            )
        }) {
            let _ = self.set("sid", &t.id);
        }
        if let Some(t) = ts
            .iter()
            .filter(|t| t.kind == "audio")
            .max_by_key(|t| (!t.external, t.default, t.selected))
        {
            let _ = self.set("aid", &t.id);
        }
    }
}
pub struct Track {
    pub id: String,
    pub kind: String,
    pub lang: String,
    pub title: String,
    pub file: String,
    pub external: bool,
    pub selected: bool,
    pub default: bool,
    pub albumart: bool,
}
impl Track {
    pub fn label(&self) -> String {
        let file = Path::new(&self.file)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = if self.external && !file.is_empty() {
            file
        } else {
            self.title.clone()
        };
        let lang = match self.lang.as_str() {
            "ko" | "kor" => crate::strings::korean(),
            "en" | "eng" => crate::strings::english(),
            "ja" | "jpn" => crate::strings::japanese(),
            other => other,
        };
        let mut parts = vec![];
        if !lang.is_empty() {
            parts.push(lang.to_owned());
        }
        if !name.is_empty() {
            parts.push(name);
        }
        if parts.is_empty() {
            parts.push(crate::strings::track(&self.id));
        }
        if self.external {
            parts.push(crate::strings::external_file().into());
        }
        parts.join(" · ")
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Node {
    u: u64,
    format: i32,
}
#[repr(C)]
struct NodeList {
    num: i32,
    values: *const Node,
    keys: *const *const c_char,
}
#[repr(C)]
struct ByteArray {
    data: *const u8,
    size: usize,
}
/// A decoded frame as top-down BGRA rows (alpha unused).
#[derive(Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}
impl Player {
    /// The current video frame (no subtitles) as BGRA, via `screenshot-raw`.
    pub fn frame(&self) -> Option<Frame> {
        unsafe {
            type Ret = unsafe extern "C" fn(Ctx, *const *const c_char, *mut Node) -> i32;
            type FreeNode = unsafe extern "C" fn(*mut Node);
            let ret: Ret = std::mem::transmute(GetProcAddress(self.module, c"mpv_command_ret".as_ptr()));
            let free: FreeNode = std::mem::transmute(GetProcAddress(self.module, c"mpv_free_node_contents".as_ptr()));
            let args = [c"screenshot-raw".as_ptr(), c"video".as_ptr(), c"bgr0".as_ptr(), null()];
            let mut node = Node { u: 0, format: 0 };
            if ret(self.ctx, args.as_ptr(), &mut node) < 0 {
                return None;
            }
            let frame = (|| {
                // MPV_FORMAT_NODE_MAP
                if node.format != 8 {
                    return None;
                }
                let list = &*(node.u as *const NodeList);
                let (mut w, mut h, mut stride, mut data) = (0i64, 0i64, 0i64, None);
                for i in 0..list.num as usize {
                    let key = CStr::from_ptr(*list.keys.add(i)).to_bytes();
                    let v = *list.values.add(i);
                    match (key, v.format) {
                        (b"w", 4) => w = v.u as i64,
                        (b"h", 4) => h = v.u as i64,
                        (b"stride", 4) => stride = v.u as i64,
                        // MPV_FORMAT_BYTE_ARRAY
                        (b"data", 9) => data = Some(&*(v.u as *const ByteArray)),
                        _ => {}
                    }
                }
                let data = data?;
                if w <= 0 || h <= 0 || stride < w * 4 || (data.size as i64) < stride * h {
                    return None;
                }
                let (w, h, stride) = (w as usize, h as usize, stride as usize);
                let bytes = std::slice::from_raw_parts(data.data, data.size);
                let mut pixels = Vec::with_capacity(w * h);
                for row in 0..h {
                    let line = &bytes[row * stride..row * stride + w * 4];
                    pixels.extend(line.chunks_exact(4).map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0xff])));
                }
                Some(Frame { width: w, height: h, pixels })
            })();
            free(&mut node);
            frame
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            if !self.ctx.is_null() {
                (self.destroy)(self.ctx);
            }
            FreeLibrary(self.module);
        }
    }
}
