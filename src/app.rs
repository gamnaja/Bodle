use crate::{
    association,
    audioview::{AudioAction, AudioDisplay, AudioLayout, DRAG_HIT},
    input::{key_command, screenshot_name, speed_label, step_speed, Command, KeyContext},
    listview::{self, ListLayout},
    media,
    menu::{self, MenuContext},
    mpv::{Player, Update},
    playlist::{Playlist, Removed, Source},
    settings::{self, Settings, Shape},
    trackmemo::{self, Memo, Restore},
    thumbs::{self, Preview, Thumbs},
    procedure,
    strings,
    theme,
    toast::Toast,
    titlebar::{self, TopAction},
    transport::{Action, BarOptions, Layout, HIDE_AFTER},
    win::*,
    transport, vector, Input, INPUT,
};
use std::{
    path::{Path, PathBuf},
    ptr::null,
    time::{Duration, Instant},
};

const FRAME: u32 = 0x00cf0000;
const CHILD: u32 = 0x40000000;
const CLIPS: u32 = 0x06000000;
/// The music window: a popup that keeps its clip-children, system menu and minimise box (so the
/// taskbar button still minimises it), with no caption or sizing frame.
const MUSIC: u32 = 0x80000000 | 0x02000000 | 0x00080000 | 0x00020000;
/// WS_VISIBLE and WS_MINIMIZE carry over when the style switches.
const KEEP: u32 = 0x10000000 | 0x20000000;
const MAXIMIZED: u32 = 0x01000000;
const TOPMOST: H = -1;
const NOTOPMOST: H = -2;
const VOLUME_STEP: f64 = 5.;
const CENTER_TIMEOUT: Duration = Duration::from_millis(1500);
const NOTICE_FOR: Duration = Duration::from_millis(1500);
/// 자막/음성 menu ids for the "이 폴더의 …" section: the disabled header, the folder files
/// (`FOLDER_BASE..FOLDER_BASE + media::FOLDER_PICKS`) and "더 보기…".
const FOLDER_HEAD: u32 = 39;
const FOLDER_BASE: u32 = 40;
const FOLDER_MORE: u32 = 60;
pub(crate) fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
pub(crate) fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
pub(crate) fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
    Rect { l, t, r, b }
}
pub(crate) fn timestamp(n: f64) -> String {
    let n = n.max(0.) as u64;
    if n >= 3600 {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{}:{:02}", n / 60, n % 60)
    }
}
pub(crate) fn pos(l: isize) -> Point {
    Point {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}
pub(crate) fn clock_text(p: &Player) -> String {
    format!(
        "{}  /  {}",
        timestamp(p.number("time-pos")),
        timestamp(p.number("duration"))
    )
}
/// Where the empty screen puts its pieces, in DIP: a stack centred on the client.
pub(crate) struct EmptyLayout {
    pub tile: Rect,
    pub title: Rect,
    pub hint: Rect,
    pub button: Rect,
}
pub(crate) fn empty_layout(width: i32, height: i32) -> EmptyLayout {
    // 56 tile, 14 gap, 30 title, 4 gap, 20 hint, 20 gap, 34 button
    const STACK: i32 = 56 + 14 + 30 + 4 + 20 + 20 + 34;
    let top = (height - STACK) / 2;
    let centred = |w: i32, t: i32, h: i32| rect((width - w) / 2, t, (width - w) / 2 + w, t + h);
    EmptyLayout {
        tile: centred(56, top, 56),
        title: centred(width, top + 70, 30),
        hint: centred(width, top + 104, 20),
        button: centred(116, top + 144, 34),
    }
}
pub(crate) fn native_window(
    class: &str,
    title: &str,
    style: u32,
    parent: H,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Result<H, String> {
    unsafe {
        let result = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(title).as_ptr(),
            style,
            x,
            y,
            w,
            h,
            parent,
            0,
            GetModuleHandleW(null()),
            null(),
        );
        if result == 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(result)
        }
    }
}
pub(crate) fn overlay_window(parent: H, rail_alpha: Option<u8>) -> Result<H, String> {
    let window = native_window("Bodle.Window", "", CHILD | CLIPS, parent, 0, 0, 0, 0)?;
    unsafe {
        const LAYERED: i32 = 0x80000;
        const TRANSPARENT: i32 = 0x20;
        let style = GetWindowLongW(window, -20) | LAYERED;
        SetWindowLongW(window, -20, style | if rail_alpha.is_some() { TRANSPARENT } else { 0 });
        if rail_alpha.is_some_and(|alpha| SetLayeredWindowAttributes(window, 0, alpha, 2) == 0) {
            let error = std::io::Error::last_os_error().to_string();
            DestroyWindow(window);
            return Err(error);
        }
    }
    Ok(window)
}
pub(crate) struct Scrub {
    target: f64,
    fine_anchor: Option<f64>,
    sent: Option<f64>,
    released: Option<Instant>,
}
#[link(name = "user32")]
extern "system" {
    fn EnumDisplayMonitors(
        dc: H,
        clip: *const Rect,
        f: unsafe extern "system" fn(H, H, *mut Rect, isize) -> i32,
        data: isize,
    ) -> i32;
    fn RedrawWindow(h: H, update: *const Rect, region: H, flags: u32) -> i32;
}
unsafe extern "system" fn collect_work(monitor: H, _: H, _: *mut Rect, data: isize) -> i32 {
    let mut info: Monitor = std::mem::zeroed();
    info.size = std::mem::size_of::<Monitor>() as u32;
    if GetMonitorInfoW(monitor, &mut info) != 0 {
        (*(data as *mut Vec<Rect>)).push(info.work);
    }
    1
}
fn work_areas() -> Vec<Rect> {
    let mut v: Vec<Rect> = Vec::new();
    unsafe {
        EnumDisplayMonitors(0, null(), collect_work, &mut v as *mut Vec<Rect> as isize);
    }
    v
}
/// The window's restored (normal) rectangle in screen coordinates, even when maximized or minimized.
fn normal_rect(h: H) -> Rect {
    unsafe {
        let mut p = Placement::default();
        p.len = std::mem::size_of::<Placement>() as u32;
        // showCmd 2 = minimized, 3 = maximized; placement coordinates are workspace-relative
        if GetWindowPlacement(h, &mut p) != 0 && matches!(p.show, 2 | 3) {
            let d = workspace_offset(h);
            let n = p.normal;
            return Rect { l: n.l + d.x, t: n.t + d.y, r: n.r + d.x, b: n.b + d.y };
        }
        window_rect(h)
    }
}
/// How far the window's work area sits from its monitor's corner: placement rects are relative to
/// the work area, screen rects to the monitor.
fn workspace_offset(h: H) -> Point {
    unsafe {
        let mut info: Monitor = std::mem::zeroed();
        info.size = std::mem::size_of::<Monitor>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h, 2), &mut info) == 0 {
            return Point::default();
        }
        Point { x: info.work.l - info.screen.l, y: info.work.t - info.screen.t }
    }
}
/// Puts the window at `r` (screen) in the z-order slot `after`, with its frame recomputed. A
/// minimized window stays minimized and restores to `r` (maximized if asked) instead.
fn put_window(h: H, after: H, r: Rect, maximized: bool) {
    unsafe {
        if IsIconic(h) != 0 {
            let mut p = Placement { len: std::mem::size_of::<Placement>() as u32, ..Default::default() };
            if GetWindowPlacement(h, &mut p) != 0 {
                let d = workspace_offset(h);
                p.normal = Rect { l: r.l - d.x, t: r.t - d.y, r: r.r - d.x, b: r.b - d.y };
                // WPF_RESTORETOMAXIMIZED
                p.flags = if maximized { 2 } else { 0 };
                SetWindowPlacement(h, &p);
            }
            // SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED
            SetWindowPos(h, after, 0, 0, 0, 0, 0x33);
        } else {
            SetWindowPos(h, after, r.l, r.t, r.w(), r.h(), 0x30);
            if maximized {
                ShowWindow(h, 3);
            }
        }
    }
}
/// Collects handoff paths so several files opened at once become one list. Startup paths open at
/// once; a handoff that arrives within `COALESCE` of that startup open (one multi-file open
/// split over several processes) takes the startup paths into its batch, so the merged set
/// replaces the startup list.
#[derive(Default)]
struct Coalescer {
    since: Option<Instant>,
    paths: Vec<PathBuf>,
    startup: Option<(Instant, Vec<PathBuf>)>,
}
const COALESCE: Duration = Duration::from_millis(400);
/// The video window's smallest size (DIP).
const MIN_VIDEO: Point = Point { x: 360, y: 240 };
/// WM_GETMINMAXINFO's minimum track size: only for a top-level window with a sizing frame (the
/// framed video window); the music window and fullscreen have none and keep their own sizes.
pub(crate) fn min_track(style: u32, dpi: u32) -> Option<Point> {
    const SIZING: u32 = 0x00040000;
    if style & CHILD != 0 || style & SIZING == 0 {
        return None;
    }
    let dpi = (dpi as i32).max(96);
    let px = |n: i32| (n * dpi + 48) / 96;
    Some(Point { x: px(MIN_VIDEO.x), y: px(MIN_VIDEO.y) })
}
thread_local! {
    /// The running App while its loop waits in GetMessage or DispatchMessage; null otherwise.
    static SESSION: std::cell::Cell<*mut App> = const { std::cell::Cell::new(std::ptr::null_mut()) };
}
/// WM_QUERYENDSESSION / WM_ENDSESSION: runs the shutdown save inside the call when the App is
/// parked (Windows may end the process once WM_ENDSESSION returns). Elsewhere it does nothing and
/// the queued copy of the message saves.
pub(crate) fn save_for_session_end() {
    // take the pointer for the call, so a message sent meanwhile cannot reach the App twice
    let app = SESSION.with(|s| s.replace(std::ptr::null_mut()));
    if !app.is_null() {
        unsafe {
            (*app).shutdown();
        }
        SESSION.with(|s| s.set(app));
    }
}
/// A row being dragged in the list panel: where it started and the row it would land on.
#[derive(Clone, Copy)]
struct ListDrag {
    from: usize,
    to: usize,
}
/// The wheel scrolls the list by this many rows per notch.
const WHEEL_ROWS: isize = 3;
pub(crate) struct App {
    _graphics: vector::GraphicsRuntime,
    p: Player,
    window: H,
    host: H,
    bar: H,
    /// the fullscreen top bar: file name and window buttons
    top: H,
    top_visible: bool,
    top_hover: Option<TopAction>,
    progress: H,
    center: H,
    panel: H,
    toast: Toast,
    preview: Preview,
    thumbs: Thumbs,
    memo: trackmemo::Store,
    list_open: bool,
    list_scroll: usize,
    list_drag: Option<ListDrag>,
    add_down: bool,
    wheel: i32,
    progress_width: Option<i32>,
    center_visible: bool,
    mouse_activity: Option<Instant>,
    placement: Option<(u32, Rect)>,
    file: Option<PathBuf>,
    loaded: bool,
    video: bool,
    bar_visible: bool,
    notice: Option<(String, Instant)>,
    drag: Option<Action>,
    scrub: Option<Scrub>,
    seek_pending: bool,
    volume: f64,
    time: f64,
    duration: f64,
    paused: bool,
    pending: Vec<PathBuf>,
    last_mouse: Point,
    quit: bool,
    exe: PathBuf,
    #[allow(dead_code)]
    data: Option<PathBuf>,
    settings_path: Option<PathBuf>,
    pub settings: Settings,
    volume_dirty: bool,
    playlist_path: Option<PathBuf>,
    pub list: Playlist,
    pub speed: f64,
    pub muted: bool,
    eof_seen: bool,
    pub shots_dir: PathBuf,
    coalescer: Coalescer,
    /// the window is the music card or strip (the last load had no video track)
    audio: bool,
    /// the loaded file has embedded album art, shown by the mpv host over the art square
    art: bool,
    /// the list is open inside the card; never saved
    card_list: bool,
    card_scroll: usize,
    /// the video window's normal rect and maximized state, saved on entering the music window
    video_rect: Option<(Rect, bool)>,
}
impl App {
    pub(crate) fn create(exe: PathBuf, data_dir: Option<&Path>) -> Result<Self, String> {
        let graphics = vector::GraphicsRuntime::start()?;
        // before any window exists, so every menu the process opens is light
        crate::menu::force_light();
        unsafe {
            SetProcessDPIAware();
            let cls = wide("Bodle.Window");
            let icon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
            let wc = Class {
                style: 8,
                proc: procedure,
                cls_extra: 0,
                wnd_extra: 0,
                instance: GetModuleHandleW(null()),
                icon,
                cursor: LoadCursorW(0, 32512usize as *const u16),
                brush: 0,
                menu: null(),
                name: cls.as_ptr(),
            };
            if RegisterClassW(&wc) == 0 {
                let error = std::io::Error::last_os_error();
                // 1410: already registered by an earlier App in this process (tests)
                if error.raw_os_error() != Some(1410) {
                    return Err(error.to_string());
                }
            }
            let window = native_window(
                "Bodle.Window",
                strings::app_name(),
                FRAME | CLIPS,
                0,
                i32::MIN,
                i32::MIN,
                960,
                590,
            )?;
            let host = native_window(
                "STATIC",
                "",
                CHILD | CLIPS | 0x08000000,
                window,
                0,
                0,
                960,
                540,
            )?;
            title_style(window);
            let p = Player::new(&exe.with_file_name("libmpv-2.dll"))?;
            let watch_later = data_dir.map(|d| d.join("watch-later"));
            p.initialize(Some(host), watch_later.as_deref())?;
            // the floating bar is a per-pixel-alpha layered child above the video host
            let bar = overlay_window(window, None)?;
            let top = overlay_window(window, None)?;
            let progress = overlay_window(window, Some(255))?;
            let center = overlay_window(window, None)?;
            // the playlist panel never takes activation, so keys keep reaching the main window
            let panel = overlay_window(window, None)?;
            SetWindowLongW(panel, -20, GetWindowLongW(panel, -20) | 0x08000000);
            let toast = Toast::new(window)?;
            let preview = Preview::new(window)?;
            let thumbs = Thumbs::new(exe.with_file_name("libmpv-2.dll"), window);
            DragAcceptFiles(window, 1);
            DragAcceptFiles(bar, 1);
            DragAcceptFiles(top, 1);
            DragAcceptFiles(center, 1);
            DragAcceptFiles(panel, 1);
            ChangeWindowMessageFilterEx(window, 0x4a, 1, std::ptr::null_mut());
            let mut a = Self {
                _graphics: graphics,
                p,
                window,
                host,
                bar,
                top,
                top_visible: false,
                top_hover: None,
                progress,
                center,
                panel,
                toast,
                preview,
                thumbs,
                list_open: false,
                list_scroll: 0,
                list_drag: None,
                add_down: false,
                wheel: 0,
                progress_width: None,
                center_visible: false,
                mouse_activity: None,
                placement: None,
                file: None,
                loaded: false,
                video: false,
                bar_visible: false,
                notice: None,
                drag: None,
                scrub: None,
                seek_pending: false,
                volume: 100.,
                time: 0.,
                duration: 0.,
                paused: false,
                pending: Vec::new(),
                last_mouse: Point::default(),
                quit: false,
                exe,
                data: data_dir.map(|d| d.to_path_buf()),
                settings_path: data_dir.map(|d| d.join("settings.ini")),
                memo: trackmemo::Store::load(data_dir.map(|d| d.join("tracks.txt"))),
                settings: Settings::default(),
                volume_dirty: false,
                playlist_path: data_dir.map(|d| d.join("playlist.txt")),
                list: Playlist::empty(),
                speed: 1.,
                muted: false,
                eof_seen: false,
                coalescer: Coalescer::default(),
                audio: false,
                art: false,
                card_list: false,
                card_scroll: 0,
                video_rect: None,
                shots_dir: pictures_dir().unwrap_or_else(std::env::temp_dir).join("Bodle"),
            };
            if let Some(path) = &a.settings_path {
                a.settings = Settings::load(path);
            }
            a.volume = a.settings.volume;
            let _ = a.p.set("volume", &a.volume.to_string());
            if let Some(saved) = a.settings.video_rect {
                let r = settings::clamp_rect(saved, &work_areas());
                SetWindowPos(window, 0, r.l, r.t, r.w(), r.h(), 0x14);
            }
            a.layout();
            SetTimer(window, 1, 125, 0);
            Ok(a)
        }
    }
    fn redraw(&self, h: H) {
        unsafe {
            InvalidateRect(h, null(), 0);
        }
    }
    fn layout(&mut self) {
        if self.audio {
            return self.layout_audio();
        }
        unsafe {
            let r = area(self.window);
            let b = self.transport().bounds;
            // the video always fills the client; the bar floats above it
            SetWindowPos(self.host, 1, 0, 0, r.w(), r.h(), 0x10);
            if self.list_open {
                let p = self.list_layout().bounds;
                SetWindowPos(self.panel, 0, p.l, p.t, p.w(), p.h(), 0x10);
            }
            SetWindowPos(self.bar, 0, b.l, b.t, b.w(), b.h(), 0x10);
            if self.placement.is_some() {
                let dpi = self.transport().dpi;
                let size = (52 * dpi + 48) / 96;
                let thickness = (3 * dpi + 48) / 96;
                let center = self.center_bounds(size);
                SetWindowPos(self.progress, 0, 0, r.b - thickness, r.w(), thickness, 0x10);
                SetWindowPos(self.center, 0, center.l, center.t, size, size, 0x10);
                let t = self.top_layout().bounds;
                SetWindowPos(self.top, 0, t.l, t.t, t.w(), t.h(), 0x10);
                self.paint_top();
                self.redraw(self.progress);
                self.paint_center();
            }
            self.redraw(self.window);
            self.paint_bar();
            self.lift_subtitles();
            self.toast.place(r, self.transport().dpi);
            self.paint_list();
        }
    }
    pub(crate) fn bar_options(&self) -> BarOptions {
        BarOptions {
            prev_next: self.list.items.len() > 1,
            speed: self.speed,
            muted: self.muted,
            list_open: self.list_open,
        }
    }
    /// The bar floats over the video, but ends at the panel's left edge while the panel is open.
    fn transport(&self) -> Layout {
        let mut client = area(self.window);
        if self.list_open {
            client.r = self.list_layout().bounds.l;
        }
        Layout::new(client, unsafe { GetDpiForWindow(self.window) }, &self.bar_options())
    }
    fn list_layout(&self) -> ListLayout {
        let mut l = ListLayout::side(area(self.window), unsafe { GetDpiForWindow(self.window) });
        l.scroll = self.list_scroll.min(l.max_scroll(self.list.items.len()));
        l
    }
    fn paint_list(&self) {
        // the music card shows its own list instead of the side panel
        if !self.list_open || self.audio {
            return;
        }
        let mut l = self.list_layout();
        l.moving = self.list_drag.map(|d| (d.from, d.to));
        // ask the disk once per paint (the scene is drawn twice for the alpha matte)
        let last = self.list.items.len().min(l.scroll + l.rows_visible());
        let gone: Vec<&Path> = self.list.items[l.scroll..last].iter().filter(|p| !p.is_file()).map(|p| p.as_path()).collect();
        let drawn = paint_matte(self.panel, |dc, _| l.draw(dc, &self.list, &|p| gone.contains(&p)));
        // a layered window shows nothing until its first UpdateLayeredWindow
        if drawn {
            unsafe {
                ShowWindow(self.panel, 8);
            }
        }
    }
    /// Scrolls the panel `rows` rows (negative is up), stopping at both ends.
    fn scroll_by(&mut self, rows: isize) {
        let max = self.list_layout().max_scroll(self.list.items.len()) as isize;
        self.list_scroll = (self.list_scroll as isize + rows).clamp(0, max) as usize;
        self.paint_list();
    }
    fn scroll_list(&mut self, notches: isize) {
        self.scroll_by(notches * WHEEL_ROWS);
    }
    /// Scrolls just far enough to bring row `i` into view.
    fn reveal(&mut self, i: usize) {
        if self.audio {
            let rows = self.audio_layout().rows_visible();
            if rows > 0 {
                if i < self.card_scroll {
                    self.card_scroll = i;
                } else if i >= self.card_scroll + rows {
                    self.card_scroll = i + 1 - rows;
                }
                self.card_scroll = self.card_scroll.min(self.card_max_scroll());
            }
            return;
        }
        let l = self.list_layout();
        let rows = l.rows_visible().max(1);
        if i < self.list_scroll {
            self.list_scroll = i;
        } else if i >= self.list_scroll + rows {
            self.list_scroll = i + 1 - rows;
        }
        self.list_scroll = self.list_scroll.min(l.max_scroll(self.list.items.len()));
    }
    fn toggle_list(&mut self) {
        if self.audio {
            // the list opens under the card or the strip; the strip keeps its place on screen
            // (its top edge) and the list drops below it
            self.card_list = !self.card_list;
            if let Some(i) = self.list.current.filter(|_| self.card_list) {
                self.reveal(i);
            }
            return self.reshape(self.settings.shape == Shape::Strip);
        }
        self.list_open = !self.list_open;
        if self.list_open {
            if let Some(i) = self.list.current {
                self.reveal(i);
            }
        } else {
            self.list_drag = None;
            self.add_down = false;
            unsafe {
                ShowWindow(self.panel, 0);
            }
        }
        self.layout();
        self.wake();
    }
    fn center_bounds(&self, size: i32) -> Rect {
        let r = area(self.window);
        let x = (r.w() - size) / 2;
        let y = (r.h() - size) / 2;
        rect(x, y, x + size, y + size)
    }
    fn fullscreen_overlays(&self) -> bool {
        self.placement.is_some() && self.loaded && self.video && !self.bar_visible
    }
    fn sync_overlays(&mut self, over_player: bool) {
        let active = self.fullscreen_overlays();
        let width = (active && self.duration.is_finite() && self.duration > 0.).then(|| {
            let fraction = (self.time / self.duration).clamp(0., 1.);
            (fraction * area(self.progress).w() as f64).round() as i32
        });
        if self.progress_width != width {
            unsafe {
                if self.progress_width.is_some() != width.is_some() {
                    ShowWindow(self.progress, if width.is_some() { 8 } else { 0 });
                }
            }
            self.progress_width = width;
            self.redraw(self.progress);
        }
        let show_center = active
            && (self.paused
                || (over_player
                    && (self.mouse_activity.is_some_and(|t| t.elapsed() < CENTER_TIMEOUT)
                        || (self.center_visible
                            && unsafe { WindowFromPoint(self.last_mouse) == self.center }))));
        if self.center_visible != show_center {
            self.center_visible = show_center;
            self.paint_center();
            unsafe { ShowWindow(self.center, if show_center { 8 } else { 0 }) };
        }
    }
    fn controls(&mut self, show: bool) {
        if self.bar_visible != show {
            self.bar_visible = show;
            // a layered window shows nothing until its first UpdateLayeredWindow
            self.paint_bar();
            unsafe {
                ShowWindow(self.bar, if show { 8 } else { 0 });
            }
            self.lift_subtitles();
        }
    }
    /// Keeps subtitles above the floating bar while it shows. mpv measures sub-margin-y in
    /// pixels of a 720-high window; 22 is its default.
    fn lift_subtitles(&self) {
        let window = area(self.window).h() * 96 / self.transport().dpi;
        let lift = if self.bar_visible && window > 0 {
            ((transport::HEIGHT + transport::INSET) * 720 / window).min(600)
        } else {
            0
        };
        let _ = self.p.set("sub-margin-y", &(22 + lift).to_string());
    }
    fn wake(&mut self) {
        let mut cur = Point::default();
        unsafe {
            GetCursorPos(&mut cur);
        }
        let over_player = unsafe { GetAncestor(WindowFromPoint(cur), 2) == self.window };
        self.pointer(cur, over_player);
    }
    fn feedback(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.wake();
        // the notice text is the model; the toast pill is how it shows
        self.toast.show(&s, area(self.window), self.transport().dpi);
        self.notice = Some((s, Instant::now()));
    }
    fn fail(&mut self, s: String) {
        if self.file.is_some() {
            self.feedback(s)
        } else {
            message(self.window, &s)
        }
    }
    fn fullscreen(&mut self) {
        if self.audio {
            return;
        }
        unsafe {
            // Frame and screen coordinates are restored together, including on a maximized window.
            transitions(self.window, false);
            let (style, r) = if let Some(saved) = self.placement.take() {
                saved
            } else {
                let mut info: Monitor = std::mem::zeroed();
                info.size = std::mem::size_of::<Monitor>() as u32;
                GetMonitorInfoW(MonitorFromWindow(self.window, 2), &mut info);
                let style = GetWindowLongW(self.window, -16) as u32;
                self.placement = Some((style, window_rect(self.window)));
                ((style & !FRAME) | 0x80000000, info.screen)
            };
            SetWindowLongW(self.window, -16, style as i32);
            fullscreen_frame(self.window, self.placement.is_some());
            SetWindowPos(self.window, 0, r.l, r.t, r.w(), r.h(), 0x34);
            self.layout();
            self.mouse_activity = None;
            self.wake();
            DwmFlush();
            transitions(self.window, true);
        }
    }
    fn dpi(&self) -> i32 {
        (unsafe { GetDpiForWindow(self.window) } as i32).max(96)
    }
    fn audio_layout(&self) -> AudioLayout {
        let open = self.card_list;
        AudioLayout {
            shape: self.settings.shape,
            dpi: self.dpi(),
            // an empty open list keeps one row for its "empty" line
            list_rows: if open { self.list.items.len().max(1) } else { 0 },
        }
    }
    fn card_max_scroll(&self) -> usize {
        self.list.items.len().saturating_sub(self.audio_layout().rows_visible())
    }
    /// The music window's size in pixels.
    fn audio_size(&self) -> Point {
        let l = self.audio_layout();
        let s = l.size();
        Point { x: (s.x * l.dpi + 48) / 96, y: (s.y * l.dpi + 48) / 96 }
    }
    /// Moves and sizes the music window so its bottom-right corner sits at `corner`, kept on a
    /// monitor, above other windows while pinned.
    fn place_audio(&mut self, corner: Point) {
        let size = self.audio_size();
        let c = settings::clamp_corner(corner, size, &work_areas());
        let after = if self.settings.pinned { TOPMOST } else { NOTOPMOST };
        put_window(self.window, after, rect(c.x - size.x, c.y - size.y, c.x, c.y), false);
    }
    /// The bottom-right corner that resizes the window at `r` to the current layout: the same
    /// corner, or with `keep_top` the one that keeps the top edge (the strip above its list).
    fn audio_anchor(&self, r: Rect, keep_top: bool) -> Point {
        if keep_top {
            Point { x: r.r, y: r.t + self.audio_size().y }
        } else {
            Point { x: r.r, y: r.b }
        }
    }
    fn layout_audio(&mut self) {
        let l = self.audio_layout();
        DRAG_HIT.with(|d| *d.borrow_mut() = Some(l));
        // the list grew or shrank (rows added or removed): resize about the bottom-right corner,
        // or under the strip about its top edge so the strip stays put
        let (r, size) = (window_rect(self.window), self.audio_size());
        if (r.w(), r.h()) != (size.x, size.y) && unsafe { IsIconic(self.window) } == 0 {
            let keep_top = self.settings.shape == Shape::Strip && r.w() == size.x;
            self.place_audio(self.audio_anchor(r, keep_top));
        }
        self.card_scroll = self.card_scroll.min(self.card_max_scroll());
        let px = |n: i32| (n * l.dpi + 48) / 96;
        let a = l.art();
        unsafe {
            if self.art {
                SetWindowPos(self.host, 0, px(a.l), px(a.t), px(a.r) - px(a.l), px(a.b) - px(a.t), 0x14);
                ShowWindow(self.host, 8);
            } else {
                ShowWindow(self.host, 0);
            }
        }
        self.toast.place(area(self.window), l.dpi);
        self.paint_card();
    }
    /// Turns the video window into the music card or strip: remember the video placement, drop the
    /// frame, round the corners and anchor the bottom-right corner.
    fn enter_audio(&mut self) {
        if self.placement.is_some() {
            self.fullscreen();
        }
        unsafe {
            transitions(self.window, false);
            let style = GetWindowLongW(self.window, -16) as u32;
            self.capture_window();
            let zoomed = style & MAXIMIZED != 0;
            // minimized from maximized: WPF_RESTORETOMAXIMIZED says it should come back maximized
            let mut p = Placement { len: std::mem::size_of::<Placement>() as u32, ..Default::default() };
            let restores_maximized =
                IsIconic(self.window) != 0 && GetWindowPlacement(self.window, &mut p) != 0 && p.flags & 2 != 0;
            let normal = normal_rect(self.window);
            self.video_rect = Some((normal, zoomed || restores_maximized));
            if zoomed {
                ShowWindow(self.window, 9);
            }
            let corner = self.settings.audio_corner.unwrap_or(Point { x: normal.r, y: normal.b });
            self.audio = true;
            self.controls(false);
            ShowWindow(self.panel, 0);
            SetWindowLongW(self.window, -16, ((style & KEEP) | MUSIC) as i32);
            music_frame(self.window, true);
            self.place_audio(corner);
            self.layout();
            DwmFlush();
            transitions(self.window, true);
        }
    }
    /// Back to the framed video window at the rect it had before the music window, else the saved
    /// one, else the default.
    fn leave_audio(&mut self) {
        self.capture_window();
        self.audio = false;
        self.card_list = false;
        DRAG_HIT.with(|d| *d.borrow_mut() = None);
        unsafe {
            transitions(self.window, false);
            let style = GetWindowLongW(self.window, -16) as u32;
            SetWindowLongW(self.window, -16, ((style & KEEP) | FRAME | CLIPS) as i32);
            music_frame(self.window, false);
            let (r, maximized) = self.video_rect.take().unwrap_or_else(|| {
                let saved = self.settings.video_rect.map(|r| settings::clamp_rect(r, &work_areas()));
                (saved.unwrap_or_else(|| self.default_video_rect()), false)
            });
            put_window(self.window, NOTOPMOST, r, maximized);
            self.layout();
            DwmFlush();
            transitions(self.window, true);
        }
    }
    /// 960×590 centred on the work area of the window's monitor.
    fn default_video_rect(&self) -> Rect {
        unsafe {
            let mut info: Monitor = std::mem::zeroed();
            info.size = std::mem::size_of::<Monitor>() as u32;
            GetMonitorInfoW(MonitorFromWindow(self.window, 2), &mut info);
            let w = info.work;
            let (cw, ch) = (960.min(w.w()), 590.min(w.h()));
            let (l, t) = (w.l + (w.w() - cw) / 2, w.t + (w.h() - ch) / 2);
            rect(l, t, l + cw, t + ch)
        }
    }
    /// Applies a new shape or list state: resize about the bottom-right corner (or with
    /// `keep_top`, about the top edge) and save.
    fn reshape(&mut self, keep_top: bool) {
        let r = window_rect(self.window);
        if unsafe { IsIconic(self.window) } == 0 {
            self.place_audio(self.audio_anchor(r, keep_top));
        }
        self.capture_window();
        self.save_settings();
        self.layout();
    }
    fn toggle_shape(&mut self) {
        if !self.audio {
            return;
        }
        self.settings.shape = match self.settings.shape {
            Shape::Card => Shape::Strip,
            Shape::Strip => Shape::Card,
        };
        if self.settings.shape == Shape::Strip {
            self.card_list = false;
        }
        self.reshape(false);
    }
    fn toggle_pin(&mut self) {
        self.settings.pinned = !self.settings.pinned;
        let after = if self.settings.pinned { TOPMOST } else { NOTOPMOST };
        unsafe {
            // SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
            SetWindowPos(self.window, after, 0, 0, 0, 0, 0x13);
        }
        self.save_settings();
        self.paint_card();
    }
    /// Window client pixels to music-window DIP.
    fn card_point(&self, p: Point) -> Point {
        let dpi = self.dpi();
        Point { x: p.x * 96 / dpi, y: p.y * 96 / dpi }
    }
    fn audio_press(&mut self, pt: Point, double: bool, fine: bool) {
        let l = self.audio_layout();
        let action = l.hit(self.card_point(pt));
        // the second click of a double-click only plays a row or grabs the rail again; a button
        // already acted on the first click (and Fold may have moved the window away)
        if double && !matches!(action, Some(AudioAction::Row(_) | AudioAction::Seek)) {
            return;
        }
        match action {
            Some(AudioAction::Fold) => self.command(Command::ToggleShape),
            Some(AudioAction::Pin) => self.toggle_pin(),
            Some(AudioAction::Close) => self.quit = true,
            Some(AudioAction::Prev) => self.command(Command::Prev),
            Some(AudioAction::Next) => self.command(Command::Next),
            Some(AudioAction::Play) => {
                self.toggle_play();
            }
            Some(AudioAction::Volume) => self.command(Command::ToggleMute),
            Some(AudioAction::List) => self.command(Command::ToggleList),
            Some(AudioAction::Add) => self.add_files(),
            Some(AudioAction::Seek) if self.duration > 0. => {
                let at = |x: i32| l.seek_fraction(x as f64 * 96. / l.dpi as f64);
                self.drag = Some(Action::Seek);
                self.scrub = Some(Scrub {
                    target: self.time,
                    fine_anchor: fine.then(|| at(pt.x)),
                    sent: None,
                    released: None,
                });
                unsafe {
                    SetTimer(self.window, 1, 40, 0);
                    SetCapture(self.window);
                }
                self.audio_drag_to(pt.x);
            }
            Some(AudioAction::Row(slot)) => {
                let i = self.card_scroll + slot;
                if i < self.list.items.len() {
                    self.list.selected = Some(i);
                    if double {
                        self.play_index(i);
                    }
                }
            }
            _ => {}
        }
        self.paint_card();
        self.wake();
    }
    fn audio_drag_to(&mut self, x: i32) {
        let l = self.audio_layout();
        if let Some(scrub) = self.scrub.as_mut().filter(|_| self.drag == Some(Action::Seek)) {
            let position = l.seek_fraction(x as f64 * 96. / l.dpi as f64);
            let fraction = scrub.fine_anchor.map_or(position, |start| start + (position - start) * 0.1);
            scrub.target = self.duration * fraction;
            self.time = scrub.target;
            self.paint_card();
        }
    }
    /// Whether a drop lands on the open card list (rows, the add row and the space around them).
    fn drop_on_card_list(&self, drop: H) -> bool {
        if !self.audio {
            return false;
        }
        let mut p = Point::default();
        unsafe {
            DragQueryPoint(drop, &mut p);
        }
        self.audio_layout().in_list(self.card_point(p))
    }
    fn scroll_card(&mut self, notches: isize) {
        let max = self.card_max_scroll() as isize;
        self.card_scroll = (self.card_scroll as isize + notches * WHEEL_ROWS).clamp(0, max) as usize;
        self.paint_card();
    }
    fn paint_card(&self) {
        if !self.audio {
            return;
        }
        let l = self.audio_layout();
        let mut local = self.last_mouse;
        let over = unsafe { WindowFromPoint(self.last_mouse) } == self.window;
        unsafe {
            ScreenToClient(self.window, &mut local);
        }
        let hover = if self.drag == Some(Action::Seek) {
            Some(AudioAction::Seek)
        } else if over {
            l.hit(self.card_point(local))
        } else {
            None
        };
        let title = self.file.as_deref().map(name).unwrap_or_default();
        // ask the disk once per paint
        let last = self.list.items.len().min(self.card_scroll + l.rows_visible());
        let first = self.card_scroll.min(last);
        let gone: Vec<&Path> = self.list.items[first..last].iter().filter(|p| !p.is_file()).map(|p| p.as_path()).collect();
        let missing = |p: &Path| gone.contains(&p);
        let display = AudioDisplay {
            title: &title,
            time: self.time,
            duration: self.duration,
            paused: self.paused,
            silent: self.muted || self.volume < 0.5,
            pinned: self.settings.pinned,
            list_open: l.rows_visible() > 0,
            art: self.art,
            hover,
            list: &self.list,
            scroll: self.card_scroll,
            missing: &missing,
        };
        paint(self.window, |dc, _| l.draw(dc, &display));
    }
    fn open(&mut self, path: PathBuf) {
        self.load_file(path, false);
    }
    fn load_file(&mut self, path: PathBuf, paused: bool) {
        if !path.is_file() {
            self.fail(strings::cannot_open(&path.display().to_string()));
            return;
        }
        self.save_resume_position();
        let _ = self.p.set("sub-codepage", "auto");
        self.preview.forget();
        self.thumbs.close();
        if paused {
            let _ = self.p.set("pause", "yes");
        }
        let s = path.to_string_lossy();
        if let Err(e) = self.p.command(&["loadfile", &s, "replace"]) {
            self.fail(e);
            return;
        }
        self.pending.clear();
        self.clear_scrub();
        self.loaded = false;
        self.eof_seen = false;
        self.file = Some(path);
        self.layout();
        self.time = 0.;
        self.duration = 0.;
        self.notice = None;
        self.toast.hide();
        let _ = self.p.set("pause", if paused { "yes" } else { "no" });
        unsafe {
            SetWindowTextW(
                self.window,
                wide(&strings::window_title(&name(self.file.as_ref().unwrap()))).as_ptr(),
            );
        }
        self.wake();
    }
    fn save_list(&self) {
        if let Some(path) = &self.playlist_path {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = self.list.save(path);
        }
    }
    fn reset_speed(&mut self) {
        self.speed = 1.;
        let _ = self.p.set_speed(1.);
    }
    fn start_current(&mut self) {
        match self.list.current {
            Some(i) => self.play_index(i),
            None => self.save_list(),
        }
    }
    /// Replace the list only when the target can play; otherwise keep the old list and playback.
    fn replace_list(&mut self, new: Playlist) {
        match new.current.and_then(|i| new.items.get(i)) {
            None => self.feedback(strings::nothing_to_play()),
            Some(p) if !p.is_file() => self.feedback(strings::file_not_found()),
            Some(_) => {
                self.list = new;
                self.reset_speed();
                self.start_current();
                self.list_changed();
            }
        }
    }
    pub fn open_path(&mut self, p: PathBuf) {
        let new = if p.is_dir() {
            Playlist::from_files(vec![p])
        } else if media::kind(&p) == media::Kind::Other {
            // not a known media extension: let the engine try it as a single item
            Playlist {
                items: vec![p],
                current: Some(0),
                selected: None,
                source: Source::Manual,
            }
        } else {
            Playlist::from_open(&p)
        };
        self.replace_list(new);
    }
    /// One file opened on its own (Ctrl+O, a handoff): a subtitle attaches to what plays, as a
    /// drop does, instead of replacing the list; anything else opens.
    fn open_one(&mut self, p: PathBuf) {
        if self.file.is_some() && media::SUB.contains(&ext(&p).as_str()) {
            self.sidecar(p)
        } else {
            self.open_path(p)
        }
    }
    pub fn open_many(&mut self, ps: Vec<PathBuf>) {
        self.replace_list(Playlist::from_files(ps));
    }
    pub fn append(&mut self, ps: Vec<PathBuf>) {
        let n = self.list.append(ps);
        self.save_list();
        self.list_changed();
        // never auto-start: the list may have been empty while nothing plays
        self.feedback(strings::added(n));
    }
    /// The list's rows changed: the card list resizes the music window (and its hit layout) to
    /// the new row count; the side panel repaints.
    fn list_changed(&mut self) {
        if self.audio {
            self.layout();
        } else {
            self.paint_list();
        }
    }
    pub fn play_index(&mut self, i: usize) {
        let Some(path) = self.list.items.get(i).cloned() else {
            return;
        };
        if !path.is_file() {
            self.feedback(strings::file_not_found());
            return;
        }
        self.list.current = Some(i);
        self.save_list();
        self.reveal(i);
        self.open(path);
    }
    /// Takes row `i` out of the list (the file stays on disk). The current row going away plays
    /// the row that took its place, or stops with the empty screen when none did.
    fn remove_row(&mut self, i: usize) {
        let removed = self.list.remove(i);
        self.save_list();
        self.list_scroll = self.list_scroll.min(self.list_layout().max_scroll(self.list.items.len()));
        if removed == Removed::Current {
            match self.list.current {
                Some(next) if self.list.items[next].is_file() => self.play_index(next),
                Some(_) => {
                    self.stop_playback();
                    self.feedback(strings::file_not_found());
                }
                None => self.stop_playback(),
            }
        }
        self.layout();
    }
    /// Stops the engine and returns to the screen that shows with no file open.
    fn stop_playback(&mut self) {
        self.save_resume_position();
        self.preview.forget();
        self.thumbs.close();
        let _ = self.p.command(&["stop"]);
        self.time = 0.;
        self.duration = 0.;
        self.clear_playback();
    }
    fn clear_playback(&mut self) {
        self.clear_scrub();
        self.loaded = false;
        self.video = false;
        self.art = false;
        self.file = None;
        self.pending.clear();
        self.controls(false);
        // the empty screen belongs to the framed window
        if self.audio {
            self.leave_audio();
        }
        self.layout();
        unsafe {
            ShowWindow(self.host, 0);
            SetWindowTextW(self.window, wide(strings::app_name()).as_ptr());
        }
        self.redraw(self.window);
    }
    fn panel_press(&mut self, pt: Point, double: bool) {
        let l = self.list_layout();
        let p = l.local(pt);
        if l.add_button().contains(p.x, p.y) {
            if !double {
                self.add_down = true;
                unsafe {
                    SetCapture(self.panel);
                }
            }
            return;
        }
        let Some(i) = l.row_at(p).filter(|&i| i < self.list.items.len()) else {
            return;
        };
        self.list.selected = Some(i);
        if double {
            self.play_index(i);
        } else {
            self.list_drag = Some(ListDrag { from: i, to: i });
            unsafe {
                SetCapture(self.panel);
            }
        }
        self.paint_list();
    }
    fn panel_move(&mut self, pt: Point) {
        let Some(d) = self.list_drag else {
            return;
        };
        let l = self.list_layout();
        let slot = ((l.local(pt).y - listview::HEADER).div_euclid(listview::ROW)).clamp(0, l.rows_visible().max(1) as i32 - 1);
        let to = (l.scroll + slot as usize).min(self.list.items.len().saturating_sub(1));
        if to != d.to {
            self.list_drag = Some(ListDrag { to, ..d });
            self.paint_list();
        }
    }
    fn panel_release(&mut self, pt: Point) {
        self.panel_move(pt);
        unsafe {
            ReleaseCapture();
        }
        if let Some(d) = self.list_drag.take() {
            if d.to != d.from {
                self.list.move_item(d.from, d.to);
                self.save_list();
            }
            self.paint_list();
        }
        if std::mem::take(&mut self.add_down) {
            let l = self.list_layout();
            let p = l.local(pt);
            if l.add_button().contains(p.x, p.y) {
                self.add_files();
            }
        }
    }
    fn add_files(&mut self) {
        let globs = |kinds: &[&[&str]]| kinds.iter().flat_map(|k| k.iter()).map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
        let filter = format!(
            "{}\0{}\0{}\0*.*\0",
            strings::media_files(),
            globs(&[media::VIDEO, media::AUDIO]),
            strings::all_files()
        );
        let picked = file_dialog_multi(self.window, strings::add_to_playlist(), &filter);
        if !picked.is_empty() {
            self.append(picked);
        }
    }
    fn step_to(&mut self, i: usize, label: &str) {
        self.play_index(i);
        if let Some(p) = self.list.items.get(i).filter(|_| self.list.current == Some(i)) {
            let text = format!("{label}: {}", name(p));
            self.feedback(text);
        }
    }
    pub fn command(&mut self, c: Command) {
        match c {
            Command::TogglePause => {
                self.toggle_play();
                self.wake();
            }
            Command::Seek(d) => {
                self.clear_scrub();
                let _ = self
                    .p
                    .command(&["seek", &d.to_string(), "relative+exact"]);
                self.wake();
            }
            Command::Volume(d) => {
                self.set_volume(self.p.number("volume") + d);
                if self.file.is_some() && !self.bar_visible {
                    self.feedback(strings::volume(self.volume));
                }
            }
            Command::ToggleMute => {
                let mute = self.p.get("mute").as_deref() != Some("yes");
                if self.p.set("mute", if mute { "yes" } else { "no" }).is_ok() {
                    self.muted = mute;
                    self.feedback(if mute { strings::muted() } else { strings::unmuted() });
                }
            }
            Command::Speed(dir) => self.set_speed(step_speed(self.speed, dir)),
            Command::SpeedReset => self.set_speed(1.),
            Command::Screenshot => self.screenshot(),
            Command::Next => {
                if let Some(i) = self.list.next() {
                    self.step_to(i, strings::next());
                }
            }
            Command::Prev => {
                if let Some(i) = self.list.prev() {
                    self.step_to(i, strings::previous());
                }
            }
            Command::ToggleFullscreen | Command::ExitFullscreen => self.fullscreen(),
            Command::Open => self.browse(0),
            Command::SyncSub(d) => self.sync(false, d),
            Command::SyncAudio(d) => self.sync(true, d),
            Command::ToggleList => self.toggle_list(),
            Command::DeleteSelected => {
                if let Some(i) = self.list.selected {
                    self.remove_row(i);
                }
            }
            Command::ToggleShape => self.toggle_shape(),
        }
    }
    fn set_speed(&mut self, s: f64) {
        if self.p.set_speed(s).is_ok() {
            self.speed = s;
            self.feedback(speed_label(s));
        }
    }
    fn screenshot(&mut self) {
        let Some(file) = self.file.clone().filter(|_| self.video) else {
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&self.shots_dir) {
            self.fail(strings::screenshot_failed(&e.to_string()));
            return;
        }
        let target = screenshot_name(&self.shots_dir, &file, self.p.number("time-pos"), |p| {
            p.exists()
        });
        match self
            .p
            .command(&["screenshot-to-file", &target.to_string_lossy(), "subtitles"])
        {
            Ok(_) => self.feedback(strings::screenshot_saved()),
            Err(e) => self.fail(strings::screenshot_failed(&e)),
        }
    }
    fn save_resume_position(&mut self) {
        if self.loaded {
            let target = self.scrub.as_ref().and_then(|s| s.released.map(|_| s.target));
            self.p.save_resume_position(target);
            self.remember_tracks();
        }
    }
    /// Keeps the subtitle and audio choice beside the resume position: written when a video is
    /// left part-way, dropped once it played to the end.
    fn remember_tracks(&mut self) {
        let Some(file) = self.file.clone().filter(|_| self.video) else {
            return;
        };
        if self.p.get("eof-reached").as_deref() == Some("yes") {
            self.memo.remove(&file);
        } else if self.p.number("time-pos") > 0. {
            let tracks = self.p.tracks();
            self.memo.put(
                &file,
                Memo {
                    sub: trackmemo::capture(&tracks, "sub"),
                    audio: trackmemo::capture(&tracks, "audio"),
                    sub_visible: self.p.get("sub-visibility").as_deref() != Some("no"),
                    sub_delay: self.p.number("sub-delay"),
                    audio_delay: self.p.number("audio-delay"),
                },
            );
        } else {
            return;
        }
        self.memo.save();
    }
    /// Brings back what `remember_tracks` kept for the file just loaded.
    fn restore_tracks(&mut self) {
        let Some(memo) = self.file.as_deref().and_then(|f| self.memo.get(f)).cloned() else {
            return;
        };
        let tracks = self.p.tracks();
        for (choice, kind, id, add) in [(&memo.sub, "sub", "sid", "sub-add"), (&memo.audio, "audio", "aid", "audio-add")] {
            let _ = match trackmemo::resolve(choice, &tracks, kind, Path::is_file) {
                Restore::Select(n) => self.p.set(id, &n),
                Restore::Add(p) => self.p.command(&[add, &p.to_string_lossy(), "select"]),
                Restore::Off => self.p.set(id, "no"),
                Restore::Keep => Ok(()),
            };
        }
        let _ = self.p.set("sub-visibility", if memo.sub_visible { "yes" } else { "no" });
        let _ = self.p.set("sub-delay", &memo.sub_delay.to_string());
        let _ = self.p.set("audio-delay", &memo.audio_delay.to_string());
    }
    fn sidecar(&mut self, path: PathBuf) {
        if !self.loaded {
            self.pending.push(path);
            return;
        }
        let sub = media::SUB.contains(&ext(&path).as_str());
        let command = if sub { "sub-add" } else { "audio-add" };
        let result = self
            .p
            .command(&[command, &path.to_string_lossy(), "select"]);
        if let Err(e) = result {
            self.fail(format!("{} · {e}", name(&path)));
        } else {
            if sub {
                let _ = self.p.set("sub-visibility", "yes");
            }
            self.feedback(name(&path));
        }
    }
    fn files(&mut self, mut paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        // audio files are sidecars only while a video is playing; otherwise they are media
        let video_playing = self.file.is_some() && self.video;
        let (mut primary, rest): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| {
            let e = ext(p);
            p.is_dir()
                || (!media::SUB.contains(&e.as_str())
                    && (!video_playing || !media::AUDIO.contains(&e.as_str())))
        });
        paths = rest;
        if primary.len() > 1 {
            self.open_many(primary);
        } else if let Some(p) = primary.pop() {
            self.open_path(p);
        }
        for p in paths {
            let e = ext(&p);
            if self.file.is_some()
                && (media::SUB.contains(&e.as_str())
                    || media::AUDIO.contains(&e.as_str()))
            {
                self.sidecar(p);
            }
        }
    }
    fn browse(&mut self, mode: u8) {
        self.browse_in(mode, None)
    }
    /// `browse` whose dialog opens in `dir` when given.
    fn browse_in(&mut self, mode: u8, dir: Option<&Path>) {
        let all = strings::all_files();
        let (title, filter) = match mode {
            1 => (
                strings::add_subtitles(),
                format!(
                    "{}\0*.srt;*.smi;*.sami;*.ass;*.ssa;*.vtt;*.sup;*.idx;*.sub;*.lrc\0{all}\0*.*\0",
                    strings::subtitle_files()
                ),
            ),
            2 => (
                strings::add_audio(),
                format!(
                    "{}\0*.m4a;*.aac;*.mp3;*.wav;*.flac;*.ogg;*.opus;*.mka;*.ac3;*.dts;*.eac3;*.wma;*.aiff;*.ape\0{all}\0*.*\0",
                    strings::audio_files()
                ),
            ),
            _ => (strings::open_media(), format!("{all}\0*.*\0")),
        };
        if let Some(p) = file_dialog_in(self.window, title, &filter, dir) {
            if mode == 0 {
                self.open_one(p)
            } else {
                self.sidecar(p)
            }
        }
    }
    fn sync(&mut self, audio: bool, dir: i32) {
        let (k, step) = if audio { ("audio-delay", 0.1) } else { ("sub-delay", 0.5) };
        let v = if dir == 0 {
            0.
        } else {
            ((self.p.number(k) + dir as f64 * step) * 10.).round() / 10.
        };
        if self.p.set(k, &v.to_string()).is_ok() {
            self.feedback(if v.abs() < 0.01 {
                strings::sync_reset(audio).to_string()
            } else {
                strings::sync_offset(audio, v)
            });
        }
    }
    fn restart_encoding(&mut self) {
        let t = self
            .p
            .tracks()
            .into_iter()
            .find(|t| t.kind == "sub" && t.selected && t.external);
        if let Some(t) = t {
            let result = self
                .p
                .set("sub-codepage", "+cp949")
                .and_then(|_| self.p.command(&["sub-reload", &t.id]));
            match result {
                Ok(_) => self.feedback(strings::reread_done()),
                Err(e) => self.fail(e),
            }
        } else {
            self.feedback(strings::pick_text_subtitle_first());
        }
    }
    fn menu_context(&self) -> MenuContext {
        MenuContext {
            audio: self.audio,
            small: self.settings.shape == Shape::Strip,
            speed: self.speed,
            has_next: self.list.next().is_some(),
            has_prev: self.list.prev().is_some(),
            muted: self.muted,
            fullscreen: self.placement.is_some(),
            language: strings::normalize(&self.settings.language),
        }
    }
    /// The language menu: saves the choice and redraws everything in the new language.
    fn choose_language(&mut self, setting: &'static str) {
        self.settings.language = setting.into();
        strings::set_language(setting);
        self.save_settings();
        let title = match &self.file {
            Some(f) => strings::window_title(&name(f)),
            None => strings::app_name().to_string(),
        };
        unsafe {
            SetWindowTextW(self.window, wide(&title).as_ptr());
            // RDW_INVALIDATE | RDW_ALLCHILDREN
            RedrawWindow(self.window, null(), 0, 0x1 | 0x80);
        }
        if self.audio {
            self.paint_card();
        }
    }
    /// Runs a popup menu. The modal loop swallows the pointer, so afterwards the bar gets a fresh
    /// activity stamp instead of hiding the instant a slow choice is made.
    fn track(&mut self, point: Point, items: &[(u32, String, bool)]) -> u32 {
        let chosen = popup(self.window, point, items);
        self.mouse_activity = Some(Instant::now());
        chosen
    }
    /// kind 0: context menu; 1: subtitles; 2: audio; 3: the bar's More menu, which is the context
    /// menu plus 자막 and 음성 for widths where those buttons are not on the bar.
    fn menu(&mut self, kind: u8, point: Point) {
        let mut items = vec![];
        let tracks = self.p.tracks();
        let mut ids = vec![];
        let mut folder: Vec<PathBuf> = vec![];
        if kind == 0 || kind == 3 {
            items.extend(menu::context_items(self.menu_context()));
            if kind == 3 {
                items.extend([
                    (0, String::new(), false),
                    (4, strings::subtitles().into(), false),
                    (5, strings::audio().into(), false),
                ]);
            }
        } else {
            let sub = kind == 1;
            if sub {
                items.push((
                    10,
                    strings::subtitles_off().into(),
                    self.p.get("sub-visibility").as_deref() == Some("no")
                        || self.p.get("sid").as_deref() == Some("no"),
                ));
            }
            for t in tracks
                .iter()
                .filter(|t| t.kind == if sub { "sub" } else { "audio" })
            {
                let id = 100 + ids.len() as u32;
                items.push((
                    id,
                    t.label(),
                    t.selected && (!sub || self.p.get("sub-visibility").as_deref() != Some("no")),
                ));
                ids.push(t.id.clone());
            }
            // files from the video's folder that are not loaded yet
            if let Some(video) = self.file.as_ref().filter(|_| self.video) {
                let loaded: Vec<String> = tracks
                    .iter()
                    .filter(|t| t.external && !t.file.is_empty())
                    .map(|t| t.file.clone())
                    .collect();
                let exts = if sub { media::SUB } else { media::EXTERNAL_AUDIO };
                let (found, more) = media::folder_sidecars(video, exts, &loaded);
                if !found.is_empty() {
                    items.push((0, String::new(), false));
                    let head = if sub { strings::folder_subtitles() } else { strings::folder_audio() };
                    items.push((DISABLED | FOLDER_HEAD, head.into(), false));
                    for (i, f) in found.iter().enumerate() {
                        items.push((FOLDER_BASE + i as u32, name(f), false));
                    }
                    if more {
                        items.push((FOLDER_MORE, strings::more().into(), false));
                    }
                    folder = found;
                }
            }
            items.push((0, String::new(), false));
            items.push((
                11,
                if sub {
                    strings::add_subtitle_file()
                } else {
                    strings::add_audio_file()
                }
                .into(),
                false,
            ));
            if sub {
                items.push((12, strings::reread_korean().into(), false));
            }
            items.push((0, String::new(), false));
            let suffix = if sub {
                [",", ".", "/"]
            } else {
                ["Alt+,", "Alt+.", "Alt+/"]
            };
            for (i, label) in [strings::sync_earlier(), strings::sync_later(), strings::sync_reset_row()]
                .iter()
                .enumerate()
            {
                items.push((20 + i as u32, format!("{label}    {}", suffix[i]), false));
            }
        }
        match self.track(point, &items) {
            menu::OPEN => self.command(Command::Open),
            menu::NEXT => self.command(Command::Next),
            menu::PREV => self.command(Command::Prev),
            menu::SHOT => self.command(Command::Screenshot),
            menu::MUTE => self.command(Command::ToggleMute),
            menu::FULLSCREEN => self.command(Command::ToggleFullscreen),
            menu::LIST => self.command(Command::ToggleList),
            menu::SHAPE => self.command(Command::ToggleShape),
            n if menu::speed_for(n).is_some() => self.set_speed(menu::speed_for(n).unwrap_or(1.)),
            n if menu::language_for(n).is_some() => self.choose_language(menu::language_for(n).unwrap_or("auto")),
            menu::DEFAULT_APP => {
                if let Err(e) = association::register(&self.exe) {
                    self.fail(strings::default_app_failed(&e.to_string()));
                } else {
                    // the installer's HKLM registration is the one Settings lists for this app
                    let page = if association::machine_registered() {
                        "ms-settings:defaultapps?registeredAppMachine=Bodle"
                    } else {
                        "ms-settings:defaultapps?registeredAppUser=Bodle"
                    };
                    unsafe {
                        ShellExecuteW(
                            self.window,
                            null(),
                            wide(page).as_ptr(),
                            null(),
                            null(),
                            1,
                        );
                    }
                }
            }
            10 => {
                let _ = self.p.set("sub-visibility", "no");
            }
            4 => self.menu(1, point),
            5 => self.menu(2, point),
            11 => self.browse(kind),
            FOLDER_MORE => {
                let dir = self.file.as_ref().and_then(|f| f.parent()).map(Path::to_path_buf);
                self.browse_in(kind, dir.as_deref());
            }
            n if (FOLDER_BASE..FOLDER_BASE + media::FOLDER_PICKS as u32).contains(&n) => {
                if let Some(f) = folder.get((n - FOLDER_BASE) as usize) {
                    self.sidecar(f.clone());
                }
            }
            12 => self.restart_encoding(),
            n @ 20..=22 => self.sync(kind == 2, [-1, 1, 0][(n - 20) as usize]),
            n if n >= 100 => {
                if let Some(id) = ids.get((n - 100) as usize) {
                    let _ = self.p.set(if kind == 1 { "sid" } else { "aid" }, id);
                    if kind == 1 {
                        let _ = self.p.set("sub-visibility", "yes");
                    }
                }
            }
            _ => {}
        }
        self.wake();
    }
    fn feed(&mut self, ps: Vec<PathBuf>) {
        if ps.is_empty() {
            return;
        }
        if self.coalescer.since.is_none() {
            if let Some((at, startup)) = self.coalescer.startup.take() {
                if at.elapsed() < COALESCE {
                    self.coalescer.paths = startup;
                }
            }
            self.coalescer.since = Some(Instant::now());
        }
        self.coalescer.paths.extend(ps);
    }
    fn flush_opens(&mut self) {
        if !self
            .coalescer
            .since
            .is_some_and(|t| t.elapsed() >= COALESCE)
        {
            return;
        }
        self.coalescer.since = None;
        let mut paths = std::mem::take(&mut self.coalescer.paths);
        match paths.len() {
            0 => {}
            1 => self.open_one(paths.remove(0)),
            _ => self.open_many(paths),
        }
        self.bring_forward();
    }
    /// Restores a minimized window and raises it; fullscreen state is left alone.
    fn bring_forward(&self) {
        unsafe {
            if IsWindowVisible(self.window) == 0 {
                return;
            }
            if IsIconic(self.window) != 0 {
                ShowWindow(self.window, 9);
            }
            SetForegroundWindow(self.window);
        }
    }
    fn tick(&mut self) {
        self.flush_opens();
        if std::mem::take(&mut self.volume_dirty) {
            self.save_settings();
        }
        loop {
            match self.p.event() {
                Update::None => break,
                Update::SeekReply(ok) => {
                    self.seek_pending = false;
                    if !ok && self.scrub.as_ref().is_some_and(|s| s.sent.is_some()) {
                        self.clear_scrub();
                    }
                }
                Update::Shutdown => {
                    self.quit = true;
                    break;
                }
                Update::Loaded => {
                    self.loaded = true;
                    self.p.pick_tracks();
                    for k in ["audio-delay", "sub-delay"] {
                        let _ = self.p.set(k, "0");
                    }
                    let _ = self.p.set("sub-visibility", "yes");
                    self.video = self
                        .p
                        .tracks()
                        .iter()
                        .any(|t| t.kind == "video" && t.selected && !t.albumart);
                    self.art = self
                        .p
                        .tracks()
                        .iter()
                        .any(|t| t.kind == "video" && t.selected && t.albumart);
                    if self.video {
                        self.restore_tracks();
                    }
                    unsafe {
                        ShowWindow(self.host, if self.video { 8 } else { 0 });
                    }
                    // switch only now that the video state is known; music to music keeps the window
                    if self.video && self.audio {
                        self.leave_audio();
                    } else if !self.video && !self.audio {
                        self.enter_audio();
                    }
                    self.layout();
                    for p in std::mem::take(&mut self.pending) {
                        self.sidecar(p);
                    }
                    let resume = self.p.number("options/start");
                    if resume.is_finite() && resume > 0. {
                        self.feedback(strings::resume_from(&timestamp(resume)));
                    }
                }
                Update::End(Some(e)) => match self.list.next() {
                    // another item can play: say so in a toast and move on
                    Some(i) => {
                        let failed = self.file.as_deref().map(name).unwrap_or_default();
                        self.play_index(i);
                        self.feedback(strings::skipped(&failed));
                    }
                    // nothing to step to: the box, with the engine's reason
                    None => {
                        self.clear_playback();
                        message(self.window, &strings::cannot_play(&e));
                    }
                },
                _ => {}
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() > NOTICE_FOR)
        {
            self.notice = None;
            self.toast.hide();
        }
        // keep-open=yes sends no END_FILE, so watch the rising edge of eof-reached.
        if self.loaded && self.p.get("eof-reached").as_deref() == Some("yes") {
            if !self.eof_seen {
                self.eof_seen = true;
                match self.list.next() {
                    Some(i) => self.step_to(i, strings::next()),
                    None => {
                        let _ = self.p.set("pause", "yes");
                    }
                }
            }
        } else {
            self.eof_seen = false;
        }
        let paused = self.p.get("pause").as_deref() == Some("yes");
        if self.paused != paused {
            self.paused = paused;
            self.paint_center();
        }
        if self.bar_visible || self.scrub.is_some() || self.fullscreen_overlays() || self.audio {
            self.advance_scrub();
            if self.scrub.is_none() {
                self.time = self.p.number("time-pos");
            }
            self.duration = self.p.number("duration");
        }
        self.wake();
        if self.bar_visible {
            self.volume = self.p.number("volume");
            self.paint_bar();
        }
        // keeps the name current when the next file starts under the pointer
        self.paint_top();
        self.paint_card();
    }
    fn pointer(&mut self, cur: Point, over_player: bool) {
        if over_player && cur != self.last_mouse {
            self.mouse_activity = Some(Instant::now());
        } else if !over_player {
            self.mouse_activity = None;
        }
        self.last_mouse = cur;
        let mut local = cur;
        unsafe {
            ScreenToClient(self.window, &mut local);
        }
        let b = self.transport().bounds;
        let show = self.drag.is_some()
            || if self.placement.is_some() {
                // fullscreen: the bar rises only while the pointer is down at the bottom
                over_player && local.y >= b.t
            } else {
                let on_bar = over_player
                    && local.x >= b.l
                    && local.x < b.r
                    && local.y >= b.t
                    && local.y < b.b;
                on_bar
                    || self.paused
                    || !self.video
                    || (over_player
                        && self.mouse_activity.is_some_and(|t| t.elapsed() < HIDE_AFTER))
            };
        // the music window has its own controls
        self.controls(self.file.is_some() && show && !self.audio);
        // fullscreen has no title bar: the top bar drops in while the pointer is at the top
        let top = self.placement.is_some()
            && self.file.is_some()
            && !self.audio
            && self.drag.is_none()
            && over_player
            && local.y < self.top_layout().bounds.b;
        self.top_bar(top);
        self.sync_overlays(over_player);
        self.update_preview();
    }
    /// The timeline thumbnail: shown while the pointer is on the seek rail of a video's bar, or
    /// while the seek is dragged.
    fn update_preview(&mut self) {
        let ready = self.bar_visible && self.video && self.loaded && !self.audio && self.duration.is_finite() && self.duration > 0.;
        let Some(file) = self.file.clone().filter(|_| ready) else {
            return self.preview.hide();
        };
        let layout = self.transport();
        let mut at = self.last_mouse;
        unsafe {
            ScreenToClient(self.bar, &mut at);
        }
        let on_rail = || unsafe { WindowFromPoint(self.last_mouse) } == self.bar && layout.hit(layout.local(at)) == Some(Action::Seek);
        let time = match self.drag {
            Some(Action::Seek) => self.scrub.as_ref().map_or(self.time, |s| s.target),
            None if on_rail() => self.duration * layout.fraction(at.x),
            _ => return self.preview.hide(),
        };
        let frame = self.thumbs.frame_at(&file, self.duration, time);
        // over the spot on the rail for that time (the pointer, unless a fine drag lags behind it);
        // the bar is a child at the panel's place, so adding the panel's left gives client x
        let x = layout.bounds.l + layout.rail_x(time / self.duration);
        // beside an open list the popup stays left of it, like the bar
        let mut client = area(self.window);
        if self.list_open {
            client.r = self.list_layout().bounds.l;
        }
        self.preview.show(client, layout.dpi, layout.bounds.t, x, time, frame);
    }
    fn paint_progress(&self) {
        if let Some(width) = self.progress_width {
            paint(self.progress, |dc, r| {
                fill(dc, r, theme::OVERLAY_RAIL);
                if width > 0 {
                    fill(dc, rect(0, 0, width, r.b), theme::ACCENT);
                }
            });
        }
    }
    fn paint_center(&self) -> bool {
        if !self.center_visible {
            return false;
        }
        paint_layered(
            self.center,
            |dc, r| {
                fill(dc, r, 0);
                let dpi = self.transport().dpi;
                let mid = r.w() as f32 * 48. / dpi as f32;
                // the window is square: mid is its centre in DIP
                if let Some(v) = vector::Canvas::new(dc, dpi) {
                    if self.paused {
                        v.play(mid + 1., mid, 1.35, 0xffffff);
                    } else {
                        for offset in [-7., 2.] {
                            v.rounded(mid + offset, mid - 8., 5., 16., 1.6, 0xffffff);
                        }
                    }
                }
            },
            |pixels, r| {
                let width = r.w() as usize;
                let center = r.w() as f32 / 2.;
                let radius = center - 0.75;
                for (i, pixel) in pixels.iter_mut().enumerate() {
                    let x = (i % width) as f32 + 0.5 - center;
                    let y = (i / width) as f32 + 0.5 - center;
                    let coverage = (radius + 0.5 - x.hypot(y)).clamp(0., 1.);
                    // the white glyph sits on an ACCENT disc at 85%
                    let icon = ((*pixel & 255) as f32 / 255.).min(coverage);
                    // UpdateLayeredWindow expects premultiplied BGRA pixels.
                    let background = coverage * theme::CENTER_ALPHA * (1. - icon);
                    let opacity = ((icon + background) * 255.).round() as u32;
                    let channel = |shift: u32| {
                        let accent = ((theme::ACCENT >> shift) & 255) as f32;
                        ((icon * 255. + background * accent).round() as u32).min(opacity)
                    };
                    // ACCENT is 0x00BBGGRR; BGRA memory wants B in the low byte
                    *pixel = (opacity << 24) | (channel(0) << 16) | (channel(8) << 8) | channel(16);
                }
            },
        )
    }
    fn paint_window(&self) {
        if self.audio {
            return self.paint_card();
        }
        if self.video {
            return;
        }
        if self.file.is_none() && self.coalescer.since.is_none() {
            return self.paint_empty();
        }
        // a file is loading (or a handoff is about to open) and its kind is not known yet: a
        // plain backdrop, no flash of the empty screen
        paint(self.window, |dc, r| fill(dc, r, theme::SHELL))
    }
    /// The screen before any file is open: tile, name, hint and the open button (layout in DIP).
    fn paint_empty(&self) {
        let dpi = self.transport().dpi;
        paint(self.window, |dc, r| {
            fill(dc, r, theme::SHELL);
            let e = empty_layout(r.w() * 96 / dpi, r.h() * 96 / dpi);
            let (cx, cy) = ((e.tile.l + e.tile.r) as f32 / 2., (e.tile.t + e.tile.b) as f32 / 2.);
            if let Some(v) = vector::Canvas::new(dc, dpi) {
                v.rounded(e.tile.l as f32, e.tile.t as f32, e.tile.w() as f32, e.tile.h() as f32, 14., theme::ACCENT);
                v.logo(cx, cy, e.tile.w() as f32 / 56., theme::WHITE);
                let b = e.button;
                v.rounded(b.l as f32, b.t as f32, b.w() as f32, b.h() as f32, theme::PRIMARY_RADIUS, theme::ACCENT);
            }
            scaled(dc, dpi, || {
                label(dc, strings::app_name(), e.title, 22, 700, theme::ACCENT, 1);
                label(dc, strings::drop_hint(), e.hint, 13, 400, theme::INK_MUTED, 1);
                label(dc, strings::open_file_button(), e.button, 13, 600, theme::WHITE, 1);
            });
        })
    }
    fn top_layout(&self) -> titlebar::Layout {
        titlebar::Layout::new(area(self.window), unsafe { GetDpiForWindow(self.window) })
    }
    /// Which top-bar button the pointer is on, if any.
    fn top_hit(&self) -> Option<TopAction> {
        let l = self.top_layout();
        let mut at = self.last_mouse;
        unsafe {
            ScreenToClient(self.top, &mut at);
        }
        l.hit(l.local(at))
    }
    fn top_bar(&mut self, show: bool) {
        let hover = if show { self.top_hit() } else { None };
        if self.top_visible != show {
            self.top_visible = show;
            self.top_hover = hover;
            // a layered window shows nothing until its first UpdateLayeredWindow
            self.paint_top();
            unsafe {
                ShowWindow(self.top, if show { 8 } else { 0 });
            }
        } else if self.top_hover != hover {
            self.top_hover = hover;
            self.paint_top();
        }
    }
    fn paint_top(&self) -> bool {
        if !self.top_visible {
            return false;
        }
        let name = self
            .file
            .as_deref()
            .and_then(|f| f.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (layout, hover) = (self.top_layout(), self.top_hover);
        paint_matte(self.top, |dc, _| layout.draw(dc, &name, hover))
    }
    fn top_action(&mut self, pt: Point) {
        let l = self.top_layout();
        match l.hit(l.local(pt)) {
            Some(TopAction::Minimize) => unsafe {
                ShowWindow(self.window, 6);
            },
            Some(TopAction::Restore) => self.fullscreen(),
            // the normal close path, which saves the place and settings
            Some(TopAction::Close) => unsafe {
                PostMessageW(self.window, 0x10, 0, 0);
            },
            None => {}
        }
    }
    fn paint_bar(&self) -> bool {
        if !self.bar_visible {
            return false;
        }
        let layout = self.transport();
        let mut point = self.last_mouse;
        unsafe {
            ScreenToClient(self.bar, &mut point);
        }
        let display = transport::Display {
            time: self.time,
            duration: self.duration,
            volume: self.volume,
            paused: self.paused,
            hover: self.drag.or_else(|| layout.hit(layout.local(point))),
        };
        paint_matte(self.bar, |dc, _| layout.draw(dc, &display))
    }
    fn bar_action(&mut self, pt: Point, fine: bool) {
        let layout = self.transport();
        let action = layout.hit(layout.local(pt));
        let mut menu_point = pt;
        unsafe {
            ClientToScreen(self.bar, &mut menu_point);
        }
        match action {
            Some(a @ (Action::Seek | Action::Volume)) => {
                self.drag = Some(a);
                if a == Action::Seek && self.duration > 0. {
                    self.scrub = Some(Scrub {
                        target: self.time,
                        fine_anchor: fine.then(|| layout.fraction(pt.x)),
                        sent: None,
                        released: None,
                    });
                    unsafe {
                        SetTimer(self.window, 1, 40, 0);
                    }
                }
                unsafe {
                    SetCapture(self.bar);
                }
                self.drag_to(pt.x);
            }
            Some(Action::Play) => {
                self.toggle_play();
            }
            Some(Action::Prev) => self.command(Command::Prev),
            Some(Action::Next) => self.command(Command::Next),
            Some(Action::Mute) => self.command(Command::ToggleMute),
            Some(Action::List) => self.command(Command::ToggleList),
            Some(Action::Fullscreen) => self.command(Command::ToggleFullscreen),
            Some(Action::Speed) => self.speed_menu(menu_point),
            Some(Action::Subs) => self.menu(1, menu_point),
            Some(Action::Audio) => self.menu(2, menu_point),
            // the context menu; at narrow widths it also carries Subs and Audio
            Some(Action::More) => self.menu(if layout.subs_on_bar() { 0 } else { 3 }, menu_point),
            None => {}
        }
        self.wake();
    }
    /// Play or pause. At the end (the engine waits on the last frame) play starts over from the
    /// beginning. True when the engine took the command.
    fn toggle_play(&mut self) -> bool {
        let at_end = self.loaded && self.p.get("eof-reached").as_deref() == Some("yes");
        let ok = if at_end {
            self.p.command(&["seek", "0", "absolute+exact"]).is_ok() && self.p.set("pause", "no").is_ok()
        } else {
            self.p.command(&["cycle", "pause"]).is_ok()
        };
        self.paused = self.p.get("pause").as_deref() == Some("yes");
        ok
    }
    fn speed_menu(&mut self, point: Point) {
        let chosen = self.track(point, &menu::speed_items(self.speed));
        if let Some(s) = menu::speed_for(chosen) {
            self.set_speed(s);
        }
    }
    fn set_volume(&mut self, value: f64) {
        let value = value.clamp(0., 100.);
        if self.p.set("volume", &value.to_string()).is_ok() {
            self.volume = value;
            self.settings.volume = value;
            self.volume_dirty = true;
            self.paint_bar();
        }
    }
    fn drag_to(&mut self, x: i32) {
        let layout = self.transport();
        if self.drag == Some(Action::Volume) {
            self.set_volume(layout.volume_at(layout.local(Point { x, y: 0 }).x) as f64);
        } else if let Some(scrub) = self
            .scrub
            .as_mut()
            .filter(|_| self.drag == Some(Action::Seek))
        {
            let position = layout.fraction(x);
            let fraction = scrub
                .fine_anchor
                .map_or(position, |start| start + (position - start) * 0.1);
            scrub.target = self.duration * fraction;
            self.time = scrub.target;
            self.paint_bar();
        }
    }
    fn clear_scrub(&mut self) {
        if self.scrub.take().is_some() {
            unsafe {
                SetTimer(self.window, 1, 125, 0);
            }
        }
    }
    fn finish_drag(&mut self) {
        if self.drag.take() == Some(Action::Seek) {
            if let Some(s) = self.scrub.as_mut() {
                s.released = Some(Instant::now());
                self.advance_scrub();
            }
        }
    }
    fn advance_scrub(&mut self) {
        let Some(s) = self.scrub.as_mut() else {
            return;
        };
        if self.seek_pending {
            return;
        }
        // Only preview the latest pointer location once the previous frame is ready.
        // On release the final exact seek takes priority over preview decoding.
        let engine_busy = self.p.get("seeking").as_deref() == Some("yes");
        if s.sent != Some(s.target) {
            if engine_busy && s.released.is_none() {
                return;
            }
            if self.p.seek_async(s.target).is_ok() {
                s.sent = Some(s.target);
                self.seek_pending = true;
            } else {
                self.clear_scrub();
            }
        } else if let Some(released) = s.released {
            let at_target = !engine_busy && (self.p.number("time-pos") - s.target).abs() < 0.55;
            if at_target || released.elapsed() >= Duration::from_secs(4) {
                self.clear_scrub();
            }
        }
    }
    fn input(&mut self, e: Input) {
        let pt = pos(e.l);
        match e.msg {
            0x10 => self.quit = true,
            0x05 if e.window == self.window => self.layout(),
            0x113 => self.tick(),
            thumbs::READY => {
                if self.thumbs.collect() && self.preview.visible() {
                    self.update_preview();
                }
            }
            0x232 => {
                self.capture_window();
                self.save_settings();
            }
            0x4a => {
                let ps = crate::single::HANDOFF.with(|h| std::mem::take(&mut *h.borrow_mut()));
                // raise now, while the sender's foreground grant is fresh; again after the flush
                self.bring_forward();
                self.feed(ps);
            }
            0xf if e.window == self.top => {
                self.paint_top();
            }
            0xf if e.window == self.bar => {
                self.paint_bar();
            }
            0xf if e.window == self.progress => self.paint_progress(),
            0xf if e.window == self.window => self.paint_window(),
            0x200 => {
                if self.drag.is_some() && e.window == self.bar {
                    self.drag_to(pt.x);
                }
                if e.window == self.panel {
                    self.panel_move(pt);
                }
                if self.audio && e.window == self.window {
                    self.audio_drag_to(pt.x);
                    self.wake();
                    // hover
                    return self.paint_card();
                }
                self.wake();
            }
            0x201 | 0x203 if e.window == self.window && self.audio => {
                self.audio_press(pt, e.msg == 0x203, e.w & 4 != 0);
            }
            0x202 if e.window == self.window && self.audio && self.drag.is_some() => {
                self.audio_drag_to(pt.x);
                self.finish_drag();
                unsafe {
                    ReleaseCapture();
                }
                self.paint_card();
            }
            0x215 if e.window == self.window && self.drag.is_some() => {
                self.finish_drag();
                self.paint_card();
            }
            // the art and empty space are a caption: a double-click there toggles the shape and a
            // right-click opens the menu (both arrive in screen coordinates)
            0xa3 if self.audio => {
                let mut at = pt;
                unsafe {
                    ScreenToClient(self.window, &mut at);
                }
                let p = self.card_point(at);
                if self.audio_layout().art().contains(p.x, p.y) {
                    self.command(Command::ToggleShape);
                }
            }
            0xa5 if self.audio => self.menu(0, pt),
            0x201 | 0x203 if e.window == self.panel => self.panel_press(pt, e.msg == 0x203),
            0x202 if e.window == self.panel => self.panel_release(pt),
            // capture lost mid-drag (alt-tab, a dialog): drop the reorder
            0x215 if e.window == self.panel => {
                self.list_drag = None;
                self.add_down = false;
                self.paint_list();
            }
            0x233 if e.window == self.panel => {
                let ps = dropped(e.w as H);
                self.append(ps);
            }
            0x215 if e.window == self.bar && self.drag.is_some() => {
                self.finish_drag();
                self.wake();
            }
            0x201 if e.window == self.bar => self.bar_action(pt, e.w & 4 != 0),
            0x201 if e.window == self.top => self.top_action(pt),
            0x201 if e.window == self.center && self.center_visible => {
                if self.toggle_play() {
                    self.paint_center();
                    self.wake();
                }
            }
            0x202 if e.window == self.bar && self.drag.is_some() => {
                self.drag_to(pt.x);
                self.finish_drag();
                unsafe {
                    ReleaseCapture();
                }
                self.wake();
            }
            0x202 if e.window == self.window && self.file.is_none() => {
                let (r, dpi) = (area(self.window), self.transport().dpi);
                let e = empty_layout(r.w() * 96 / dpi, r.h() * 96 / dpi);
                if e.button.contains(pt.x * 96 / dpi, pt.y * 96 / dpi) {
                    self.browse(0);
                }
            }
            0x203 if e.window == self.window => self.fullscreen(),
            0x205 => {
                let mut p = pt;
                unsafe {
                    ClientToScreen(e.window, &mut p);
                }
                self.menu(0, p);
            }
            0x20a | 0x20e => {
                let delta = (e.w >> 16) as i16;
                // the wheel arrives in screen coordinates; over the panel it scrolls the list
                let mut at = pt;
                unsafe {
                    ScreenToClient(self.window, &mut at);
                }
                let b = self.list_layout().bounds;
                let on_rows = matches!(self.audio_layout().hit(self.card_point(at)), Some(AudioAction::Row(_)));
                if e.msg == 0x20a && self.audio && on_rows {
                    self.wheel -= i32::from(delta);
                    let notches = self.wheel / 120;
                    self.wheel -= notches * 120;
                    self.scroll_card(notches as isize);
                    return;
                }
                if e.msg == 0x20a && self.list_open && !self.audio && b.contains(at.x, at.y) {
                    self.wheel -= i32::from(delta);
                    let notches = self.wheel / 120;
                    self.wheel -= notches * 120;
                    self.scroll_list(notches as isize);
                    return;
                }
                self.set_volume(self.p.number("volume") + f64::from(delta) * VOLUME_STEP / 120.);
                if self.audio {
                    // the card shows no level, so say it
                    self.feedback(strings::volume(self.volume));
                    self.paint_card();
                }
                self.wake();
            }
            // on the open card list a drop appends, like the side panel; elsewhere it opens
            0x233 if e.window == self.window && self.drop_on_card_list(e.w as H) => {
                self.append(dropped(e.w as H))
            }
            0x233 => self.files(dropped(e.w as H)),
            0x11 => self.shutdown(),
            0x16 if e.w != 0 => {
                self.shutdown();
                self.quit = true;
            }
            0x100 | 0x104 => {
                let alt = e.msg == 0x104 || (unsafe { GetKeyState(18) } < 0);
                let ctrl = unsafe { GetKeyState(17) } < 0;
                let repeat = (e.l as usize >> 30) & 1 == 1;
                let cx = KeyContext {
                    fullscreen: self.placement.is_some(),
                    audio: self.audio,
                    list_open: if self.audio { self.card_list } else { self.list_open },
                };
                if let Some(c) = key_command(e.w, alt, ctrl, repeat, cx) {
                    self.command(c);
                }
            }
            _ => {}
        }
    }
    /// Remember the normal window rect, never while fullscreen (the frame is the screen then); in
    /// the music window remember its bottom-right corner instead.
    fn capture_window(&mut self) {
        if self.audio {
            if unsafe { IsIconic(self.window) } == 0 {
                let r = window_rect(self.window);
                self.settings.audio_corner = Some(Point { x: r.r, y: r.b });
            }
        } else if self.placement.is_none() {
            self.settings.video_rect = Some(normal_rect(self.window));
        }
    }
    fn save_settings(&self) {
        if let Some(path) = &self.settings_path {
            let _ = self.settings.save(path);
        }
    }
    /// The save on the way out (a close, or Windows ending the session): settings, the list and
    /// the resume point.
    fn shutdown(&mut self) {
        self.capture_window();
        self.save_settings();
        self.save_list();
        self.save_resume_position();
    }
    /// Opens the startup paths at once (no coalescing wait), or starts on the empty screen, then
    /// shows the window. A music file switches to the card first, so the big window never
    /// flashes. A handoff within `COALESCE` of this joins the startup set (see `feed`).
    pub(crate) fn start(&mut self, initial: Vec<PathBuf>) {
        match initial.len() {
            // no path: a fresh start on the empty screen; the last list is not brought back
            0 => {}
            1 => self.open_path(initial[0].clone()),
            _ => self.open_many(initial.clone()),
        }
        if !initial.is_empty() {
            self.coalescer.startup = Some((Instant::now(), initial));
        }
        let music = self.file.as_deref().is_some_and(|f| media::kind(f) == media::Kind::Audio);
        if music && !self.audio {
            self.enter_audio();
        }
        unsafe {
            ShowWindow(self.window, 5);
        }
    }
    pub(crate) fn run(mut self, initial: Vec<PathBuf>) {
        self.start(initial);
        unsafe {
            let mut msg: Msg = std::mem::zeroed();
            while !self.quit {
                // only the system holds the thread inside GetMessage and DispatchMessage, so the
                // session-end save may use the App there (and nowhere else)
                let me: *mut App = &mut self;
                SESSION.with(|s| s.set(me));
                let got = GetMessageW(&mut msg, 0, 0, 0);
                if got > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                SESSION.with(|s| s.set(std::ptr::null_mut()));
                if got <= 0 {
                    break;
                }
                loop {
                    let e = INPUT.with(|q| q.borrow_mut().pop_front());
                    if let Some(e) = e {
                        self.input(e);
                        if self.quit {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.shutdown();
            KillTimer(self.window, 1);
            let h = self.window;
            drop(self);
            DestroyWindow(h);
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        // the hit-test layout belongs to this window; a later window starts without it
        DRAG_HIT.with(|d| *d.borrow_mut() = None);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_screen_layout_is_centred_with_a_116_by_34_button() {
        for (w, h) in [(960, 540), (640, 360), (402, 300)] {
            let e = empty_layout(w, h);
            assert_eq!((e.tile.w(), e.tile.h()), (56, 56));
            assert_eq!((e.button.w(), e.button.h()), (116, 34));
            for r in [e.tile, e.button] {
                assert_eq!(r.l, w - r.r, "centred at {w}");
            }
            // stacked top to bottom without overlap, and the whole stack is vertically centred
            let order = [e.tile, e.title, e.hint, e.button];
            for pair in order.windows(2) {
                assert!(pair[0].b <= pair[1].t);
            }
            assert_eq!(e.tile.t, h - e.button.b);
            assert!(e.button.contains(w / 2, e.button.t + 17));
            assert!(!e.button.contains(w / 2, e.button.t - 1));
            assert!(!e.button.contains(e.button.l - 1, e.button.t + 17));
        }
    }
    #[test]
    fn minimum_size_only_for_the_framed_window() {
        assert_eq!(min_track(FRAME | CLIPS, 96), Some(Point { x: 360, y: 240 }));
        assert_eq!(min_track(FRAME | CLIPS, 144), Some(Point { x: 540, y: 360 }));
        assert_eq!(min_track(MUSIC, 96), None, "the music window keeps its fixed size");
        assert_eq!(min_track((FRAME & !0x00040000) | 0x80000000, 96), None, "fullscreen");
        assert_eq!(min_track(CHILD | FRAME, 96), None);
    }
    fn pump(a: &mut App, check: impl Fn(&App) -> bool) {
        let until = Instant::now() + Duration::from_secs(12);
        while !check(a) {
            assert!(Instant::now() < until, "재생 창 응답 시간 초과");
            unsafe {
                let mut m: Msg = std::mem::zeroed();
                GetMessageW(&mut m, 0, 0, 0);
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            while let Some(e) = INPUT.with(|q| q.borrow_mut().pop_front()) {
                a.input(e);
            }
        }
    }
    #[test]
    fn resumed_video_brings_back_its_subtitle_audio_and_sync() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let data_dir = exe.with_file_name(format!("bodle-memo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data_dir);
        let mut a = App::create(exe, Some(&data_dir)).unwrap();
        let _ = a.p.set("mute", "yes");
        let multi = dir.join("multi.mkv");
        let playing = |file: &Path| {
            let file = file.to_path_buf();
            move |a: &App| a.loaded && a.video && a.file.as_deref() == Some(&*file) && a.p.number("time-pos") > 0.3
        };
        let sub_tracks = |a: &App| a.p.tracks().into_iter().filter(|t| t.kind == "sub").collect::<Vec<_>>();
        let selected_sub = |a: &App| sub_tracks(a).into_iter().find(|t| t.selected);
        a.open(multi.clone());
        pump(&mut a, playing(&multi));
        // pick the embedded subtitle the automatic choice did not, and shift both syncs
        let auto = selected_sub(&a).map(|t| t.id);
        let other = sub_tracks(&a).into_iter().find(|t| Some(&t.id) != auto.as_ref() && !t.external).unwrap();
        a.p.set("sid", &other.id).unwrap();
        a.p.set("sub-delay", "1.5").unwrap();
        a.p.set("audio-delay", "-0.3").unwrap();
        a.p.set("sub-visibility", "no").unwrap();
        let silent = dir.join("silent.mp4");
        a.open(silent.clone());
        pump(&mut a, playing(&silent));
        let saved = std::fs::read_to_string(data_dir.join("tracks.txt")).unwrap();
        assert!(saved.contains("multi.mkv"), "{saved}");
        a.open(multi.clone());
        pump(&mut a, playing(&multi));
        assert_eq!(selected_sub(&a).map(|t| t.id), Some(other.id.clone()), "the embedded pick came back");
        assert_eq!(a.p.number("sub-delay"), 1.5);
        assert_eq!(a.p.number("audio-delay"), -0.3);
        assert_eq!(a.p.get("sub-visibility").as_deref(), Some("no"));
        // a subtitle file from elsewhere is loaded again and selected
        let srt = dir.join("영상.srt");
        a.sidecar(srt.clone());
        a.open(silent.clone());
        pump(&mut a, playing(&silent));
        // a video without a record keeps the automatic choice and no shifts
        assert_eq!(a.p.number("sub-delay"), 0.);
        a.open(multi.clone());
        pump(&mut a, playing(&multi));
        let back = selected_sub(&a).unwrap();
        assert!(back.external && Path::new(&back.file).ends_with("영상.srt"), "{}", back.file);
        drop(a);
        let _ = std::fs::remove_dir_all(&data_dir);
    }
    #[test]
    fn fullscreen_top_bar_shows_at_the_top_and_its_buttons_work() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        // a child only counts as visible while its parent is shown
        unsafe {
            ShowWindow(a.window, 5);
        }
        a.open(dir.join("영상.mp4"));
        pump(&mut a, |a| a.loaded && a.video && a.p.number("time-pos") > 0.2);
        let at = |a: &App, x: i32, y: i32| {
            let mut p = Point { x, y };
            unsafe {
                ClientToScreen(a.window, &mut p);
            }
            p
        };
        // windowed: Windows' own title bar is there, so never
        let top = at(&a, 200, 4);
        a.pointer(top, true);
        assert!(!a.top_visible);
        a.fullscreen();
        let l = a.top_layout();
        let top = at(&a, 200, l.bounds.t + 4);
        a.pointer(top, true);
        assert!(a.top_visible && unsafe { IsWindowVisible(a.top) } != 0);
        let origin = at(&a, l.bounds.l, l.bounds.t);
        assert_eq!(window_rect(a.top), rect(origin.x, origin.y, origin.x + l.bounds.w(), origin.y + l.bounds.h()));
        let middle = at(&a, 200, 300);
        a.pointer(middle, true);
        assert!(!a.top_visible && unsafe { IsWindowVisible(a.top) } == 0);
        let press = |a: &mut App, action: TopAction| {
            let l = a.top_layout();
            let r = l.buttons().into_iter().find(|(b, _)| *b == action).unwrap().1;
            let px = |dip: i32| (dip * l.dpi + 48) / 96;
            let (x, y) = (px((r.l + r.r) / 2), px((r.t + r.b) / 2));
            a.input(Input { window: a.top, msg: 0x201, w: 0, l: (x as u16 as isize) | ((y as u16 as isize) << 16) });
        };
        // Minimize keeps fullscreen for when the window comes back
        a.pointer(top, true);
        press(&mut a, TopAction::Minimize);
        assert!(unsafe { IsIconic(a.window) } != 0 && a.placement.is_some());
        unsafe {
            ShowWindow(a.window, 9);
        }
        // Restore leaves fullscreen and the bar with it
        a.pointer(top, true);
        assert!(a.top_visible);
        press(&mut a, TopAction::Restore);
        assert!(a.placement.is_none() && !a.top_visible);
    }
    #[test]
    fn seek_drag_shows_a_thumbnail_above_the_bar() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        let file = dir.join("영상.mp4");
        a.open(file.clone());
        pump(&mut a, |a| a.loaded && a.video && a.duration > 0. && a.p.number("time-pos") > 0.2);
        let _ = a.p.set("pause", "yes");
        a.paused = true;
        a.wake();
        assert!(a.bar_visible && !a.preview.visible());
        let l = a.transport();
        let px = |dip: i32| (dip * l.dpi + 48) / 96;
        let x = l.bounds.w() * 3 / 4;
        let press = |a: &mut App, msg, x: i32| {
            a.input(Input { window: a.bar, msg, w: 0, l: (x as u16 as isize) | ((px(14) as u16 as isize) << 16) })
        };
        press(&mut a, 0x201, x);
        assert_eq!(a.drag, Some(Action::Seek));
        assert!(a.preview.visible(), "the time shows at once while dragging");
        // the frame arrives from the worker and fills the popup
        pump(&mut a, |a| a.preview.image_size().is_some());
        assert_eq!(a.preview.image_size(), Some((320, 180)));
        let popup = window_rect(a.preview.window);
        let bar = window_rect(a.bar);
        assert!(popup.b <= bar.t, "the popup sits above the bar");
        let mut centre = Point { x: (popup.l + popup.r) / 2, y: 0 };
        let mut pointer = Point { x, y: 0 };
        unsafe {
            ScreenToClient(a.window, &mut centre);
            ClientToScreen(a.bar, &mut pointer);
            ScreenToClient(a.window, &mut pointer);
        }
        assert!((centre.x - pointer.x).abs() <= 1, "centred on the pointer: {} vs {}", centre.x, pointer.x);
        press(&mut a, 0x202, x);
        // the pointer then rests away from the rail
        a.pointer(Point { x: -30000, y: -30000 }, false);
        assert!(!a.preview.visible(), "gone once the drag ends off the rail");
        // another file forgets the old picture
        a.open(dir.join("silent.mp4"));
        assert!(a.preview.image_size().is_none());
    }
    #[test]
    fn play_at_the_end_starts_over() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        a.open(dir.join("silent.mp4"));
        pump(&mut a, |a| a.loaded && a.video && a.duration > 0.);
        let near_end = (a.duration - 0.3).to_string();
        a.p.command(&["seek", &near_end, "absolute+exact"]).unwrap();
        // the last item ends: the engine waits, paused, on the last frame
        pump(&mut a, |a| a.eof_seen && a.paused);
        a.command(Command::TogglePause);
        pump(&mut a, |a| !a.paused && a.p.number("time-pos") > 0.05 && a.p.number("time-pos") < 2.);
        assert_ne!(a.p.get("eof-reached").as_deref(), Some("yes"));
        // away from the end the same press is a plain pause
        a.command(Command::TogglePause);
        assert!(a.paused);
        assert!(a.p.number("time-pos") < 2.);
    }
    #[test]
    fn native_player_controls_and_tracks() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let data_dir = exe.with_file_name(format!("bodle-test-{}", std::process::id()));
        let resume_dir = data_dir.join("watch-later");
        assert!(!data_dir.exists());
        let mut a = App::create(exe, Some(&data_dir)).unwrap();
        let _ = a.p.set("mute", "yes");
        a.open(dir.join("영상.mp4"));
        pump(&mut a, |a| a.video && a.p.number("time-pos") > 0.2);
        println!(
            "video output: {:?}, hardware decoder: {:?}",
            a.p.get("current-vo"),
            a.p.get("hwdec-current")
        );
        assert!(a.p.get("current-vo").is_some());
        let check_floating = |a: &mut App| {
            assert_eq!(area(a.host), area(a.window));
            let b = a.transport().bounds;
            let client = area(a.window);
            assert_eq!(window_rect(a.bar).w(), b.w());
            assert!(b.l > 0 && b.r < client.r && b.b < client.b, "the bar floats with margins");
            let was_paused = a.p.get("pause").as_deref() == Some("yes");
            let mut inside = Point { x: 100, y: 100 };
            unsafe {
                ClientToScreen(a.window, &mut inside);
            }
            for paused in [false, true] {
                a.p.set("pause", if paused { "yes" } else { "no" }).unwrap();
                a.paused = paused;
                inside.x += 1;
                a.pointer(inside, true);
                assert!(a.bar_visible, "a mouse move shows the bar");
                assert!(a.p.number("sub-margin-y") > 22., "subtitles sit above the bar");
                a.mouse_activity = Some(Instant::now() - HIDE_AFTER);
                a.pointer(inside, true);
                assert_eq!(a.bar_visible, paused, "hidden after HIDE_AFTER only while playing");
                if !paused {
                    assert_eq!(a.p.number("sub-margin-y"), 22.);
                }
            }
            a.p.set("pause", if was_paused { "yes" } else { "no" }).unwrap();
            a.paused = was_paused;
            inside.x += 1;
            a.pointer(inside, true);
            assert!(a.bar_visible);
            assert!(a.paint_bar(), "Windows accepted the per-pixel bar");
        };
        check_floating(&mut a);
        let l = a.transport();
        let (left, right) = l.volume_rail();
        let row = l.row_y();
        let px = |dip: i32| (dip * l.dpi + 48) / 96;
        let mouse = |a: &mut App, msg, x: i32, y: i32| {
            a.input(Input {
                window: a.bar,
                msg,
                w: 0,
                l: (x as u16 as isize) | ((y as u16 as isize) << 16),
            })
        };
        mouse(&mut a, 0x201, px(left), px(row));
        assert_eq!(a.drag, Some(Action::Volume));
        assert_eq!(a.p.number("volume"), 0.);
        mouse(&mut a, 0x200, px(left + (right - left) * 43 / 100), px(row));
        assert!((a.p.number("volume") - 43.).abs() <= 1.);
        mouse(&mut a, 0x202, px(right + 20), px(row));
        assert_eq!(a.drag, None);
        assert_eq!(a.p.number("volume"), 100.);
        for (delta, expected) in [(-120i16, 95.), (-12, 94.5), (120, 99.5), (120, 100.)] {
            a.input(Input {
                window: a.window,
                msg: 0x20e,
                w: (delta as u16 as usize) << 16,
                l: 0,
            });
            assert!((a.p.number("volume") - expected).abs() < 0.01);
        }
        // below 420 DIP the rail is hidden (speaker icon only)
        for width in [420, 559, 560, 639, 640, 960] {
            let l = Layout::new(rect(0, 0, width * 3 / 2, 900), 144, &a.bar_options());
            let (x1, x2) = l.volume_rail();
            for (x, expected) in [(x1, 0), (x2, 100)] {
                assert_eq!(l.hit(Point { x, y: l.row_y() }), Some(Action::Volume));
                assert_eq!(l.volume_at(x), expected);
            }
        }
        let key = |a: &mut App, k: usize, alt: bool| {
            a.input(Input {
                window: a.window,
                msg: if alt { 0x104 } else { 0x100 },
                w: k,
                l: 0,
            })
        };
        for (start, vk, expected) in [(98., 38, 100.), (100., 40, 95.), (2., 40, 0.), (0., 38, 5.)]
        {
            a.set_volume(start);
            key(&mut a, vk, false);
            assert_eq!(a.p.number("volume"), expected);
            assert_eq!(a.volume, expected);
        }
        key(&mut a, 0xbc, false);
        assert_eq!(a.p.number("sub-delay"), -0.5);
        key(&mut a, 0xbe, false);
        assert_eq!(a.p.number("sub-delay"), 0.);
        key(&mut a, 0xbe, true);
        assert_eq!(a.p.number("audio-delay"), 0.1);
        key(&mut a, 0xbf, true);
        assert_eq!(a.p.number("audio-delay"), 0.);
        key(&mut a, 32, false);
        assert_eq!(a.p.get("pause").as_deref(), Some("yes"));
        // Several positions between decoder updates must each move the thumb immediately.
        let first = px(200);
        let last = px(500);
        let duration = a.p.number("duration");
        a.duration = duration;
        mouse(&mut a, 0x201, first, px(14));
        a.tick();
        for x in [first + 1, first + 2, last, last - 5] {
            mouse(&mut a, 0x200, x, px(14));
            assert!((a.time - duration * l.fraction(x)).abs() < 0.00001);
        }
        a.tick();
        assert!((a.time - duration * l.fraction(last - 5)).abs() < 0.00001);
        mouse(&mut a, 0x202, last, px(14));
        pump(&mut a, |a| a.scrub.is_none() && !a.seek_pending);
        assert!((a.p.number("time-pos") - duration * l.fraction(last)).abs() < 0.1);
        a.bar_action(Point { x: first, y: px(14) }, true);
        mouse(&mut a, 0x200, last, px(14));
        let precise = duration * (l.fraction(first) + (l.fraction(last) - l.fraction(first)) * 0.1);
        assert!((a.time - precise).abs() < 0.00001);
        mouse(&mut a, 0x202, last, px(14));
        pump(&mut a, |a| a.scrub.is_none() && !a.seek_pending);
        assert!((a.p.number("time-pos") - precise).abs() < 0.1);
        a.files(vec![dir.join("silent.m4a")]);
        assert!(a
            .p
            .tracks()
            .iter()
            .any(|t| t.kind == "audio" && t.selected && t.external));
        a.files(vec![dir.join("old.smi")]);
        a.restart_encoding();
        assert!(a
            .p
            .tracks()
            .iter()
            .any(|t| t.kind == "sub" && t.selected && t.external));
        assert_eq!(a.p.get("sub-codepage").as_deref(), Some("+cp949"));
        unsafe {
            ShowWindow(a.window, 4);
        }
        let normal = window_rect(a.window);
        for maximized in [false, true] {
            if maximized {
                unsafe {
                    ShowWindow(a.window, 3);
                }
            }
            let before = window_rect(a.window);
            a.layout();
            check_floating(&mut a);
            let client = area(a.window);
            for exit_key in [13, 27, 13] {
                key(&mut a, 13, false);
                assert!(a.placement.is_some());
                assert_eq!(area(a.host), area(a.window));
                let mut center = Point { x: 100, y: 100 };
                let mut bottom = Point {
                    x: 100,
                    y: a.transport().bounds.t + 8,
                };
                unsafe {
                    ClientToScreen(a.window, &mut center);
                    ClientToScreen(a.window, &mut bottom);
                }
                a.pointer(center, true);
                assert!(!a.bar_visible);
                assert_eq!(area(a.progress).w(), area(a.window).w());
                assert_eq!(window_rect(a.progress).b, window_rect(a.window).b);
                assert_eq!(
                    a.progress_width,
                    Some(((a.time / a.duration) * area(a.progress).w() as f64).round() as i32)
                );
                assert!(a.center_visible);
                assert!(a.paint_center(), "Windows accepted the per-pixel overlay");
                a.mouse_activity = Some(Instant::now() - CENTER_TIMEOUT);
                a.pointer(center, true);
                assert!(a.center_visible, "pause keeps the play button visible");
                let click_center = |a: &mut App| {
                    a.input(Input { window: a.center, msg: 0x201, w: 1, l: 0 });
                };
                click_center(&mut a);
                assert_eq!(a.p.get("pause").as_deref(), Some("no"));
                a.pointer(center, true);
                a.mouse_activity = Some(Instant::now() - CENTER_TIMEOUT);
                a.pointer(center, true);
                assert!(!a.center_visible);
                center.x += 1;
                a.pointer(center, true);
                assert!(a.center_visible);
                click_center(&mut a);
                assert_eq!(a.p.get("pause").as_deref(), Some("yes"));
                key(&mut a, 38, false);
                assert_eq!(a.p.number("volume"), 10.);
                key(&mut a, 40, false);
                assert_eq!(a.p.number("volume"), 5.);
                a.pointer(bottom, true);
                assert!(a.bar_visible);
                assert_eq!(a.progress_width, None);
                assert!(!a.center_visible);
                a.pointer(bottom, false);
                assert!(!a.bar_visible);
                a.drag = Some(Action::Volume);
                a.pointer(center, false);
                assert!(a.bar_visible);
                a.drag = None;
                a.pointer(center, true);
                assert!(!a.bar_visible);
                INPUT.with(|q| q.borrow_mut().clear());
                key(&mut a, exit_key, false);
                assert!(a.placement.is_none());
                assert_eq!(a.progress_width, None);
                assert!(!a.center_visible);
                check_floating(&mut a);
                assert_eq!(window_rect(a.window), before);
                assert_eq!(area(a.window), client);
                assert_eq!(
                    unsafe { GetWindowLongW(a.window, -16) } as u32 & 0x01000000 != 0,
                    maximized
                );
                INPUT.with(|q| {
                    for e in q
                        .borrow()
                        .iter()
                        .filter(|e| e.window == a.window && e.msg == 5)
                    {
                        assert_eq!(
                            (e.l as u16 as i32, ((e.l as usize >> 16) & 65535) as i32),
                            (client.w(), client.h()),
                            "intermediate restore size"
                        );
                    }
                });
            }
        }
        unsafe {
            ShowWindow(a.window, 9);
        }
        assert_eq!(
            window_rect(a.window),
            normal,
            "maximized restore must retain normal placement"
        );
        let previous = a.file.clone().unwrap();
        let saved = a.p.number("time-pos");
        assert!(saved > 0.5);
        a.open(dir.join("multi.mkv"));
        pump(&mut a, |a| a.loaded && a.p.number("time-pos") > 0.1);
        assert_eq!(a.p.get("sub-codepage").as_deref(), Some("auto"));
        assert!(a
            .p
            .tracks()
            .iter()
            .any(|t| t.kind == "sub" && t.selected && t.lang == "kor"));
        assert_eq!(a.p.number("audio-delay"), 0.);
        a.open(previous.clone());
        pump(&mut a, |a| a.loaded && a.p.number("time-pos") >= saved - 0.1);
        assert!((a.p.number("time-pos") - saved).abs() < 0.5);
        assert_eq!(
            a.notice.as_ref().map(|(s, _)| s.as_str()),
            Some(strings::resume_from(&timestamp(saved)).as_str())
        );
        a.save_resume_position();
        let near_end = (a.p.number("duration") - 0.25).to_string();
        a.p.command(&["seek", &near_end, "absolute+exact"]).unwrap();
        pump(&mut a, |a| a.p.get("eof-reached").as_deref() == Some("yes"));
        a.open(previous.clone());
        pump(&mut a, |a| a.loaded && a.p.number("time-pos") > 0.);
        assert!(a.p.number("time-pos") < 0.5);
        assert!(a.notice.is_none());
        a.p.set("pause", "yes").unwrap();
        let rail = a.transport();
        let x = rail.bounds.w() / 2;
        let y = px(14);
        let last_seek = a.duration * rail.fraction(x);
        mouse(&mut a, 0x201, x, y);
        mouse(&mut a, 0x202, x, y);
        assert!(a.scrub.is_some());
        a.save_resume_position();
        let engine = a.exe.with_file_name("libmpv-2.dll");
        let w = a.window;
        unsafe {
            KillTimer(w, 1);
        }
        drop(a);
        unsafe {
            DestroyWindow(w);
        }
        let next = Player::new(&engine).unwrap();
        next.initialize(None, Some(&resume_dir)).unwrap();
        next.command(&["loadfile", &previous.to_string_lossy(), "replace"]).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while next.number("time-pos") == 0. {
            assert!(Instant::now() < until, "resume playback did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!((next.number("time-pos") - last_seek).abs() < 0.25);
    }
    #[test]
    fn playlist_and_playback_commands() {
        use crate::input::Command;
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let data_dir = exe.with_file_name(format!("bodle-pl-{}", std::process::id()));
        let shots = exe.with_file_name(format!("bodle-shots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data_dir);
        let _ = std::fs::remove_dir_all(&shots);
        let mut a = App::create(exe, Some(&data_dir)).unwrap();
        a.shots_dir = shots.clone();
        a.p.set("volume", "0").unwrap();
        let names = |a: &App| a.list.items.iter().map(|p| name(p)).collect::<Vec<_>>();
        let current = |a: &App| a.file.as_ref().map(|p| name(p)).unwrap_or_default();
        let seek_end = |a: &mut App| {
            pump(a, |a| a.loaded && a.p.number("duration") > 0.);
            let t = (a.p.number("duration") - 0.25).to_string();
            a.p.command(&["seek", &t, "absolute+exact"]).unwrap();
        };

        // two audio files dropped with nothing playing are media, not sidecars
        a.files(vec![dir.join("영상.m4a"), dir.join("silent.m4a")]);
        assert_eq!(names(&a), ["silent.m4a", "영상.m4a"]);
        assert_eq!(a.list.current, Some(0));
        assert_eq!(current(&a), "silent.m4a");

        a.open_path(dir.join("silent.mp4"));
        assert_eq!(names(&a), ["multi.mkv", "silent.mp4", "영상.mp4"]);
        assert_eq!(a.list.current, Some(1));
        pump(&mut a, |a| a.loaded);
        a.command(Command::Speed(1));
        a.command(Command::Speed(1));
        assert_eq!(a.p.number("speed"), 1.5);
        assert_eq!(a.notice.as_ref().map(|(s, _)| s.as_str()), Some("1.5배"));
        assert!(a.toast.visible() && a.toast.text() == "1.5배", "the notice shows as a toast");
        a.command(Command::Next);
        assert_eq!(current(&a), "영상.mp4");
        assert_eq!(a.p.number("speed"), 1.5);
        seek_end(&mut a);
        pump(&mut a, |a| a.eof_seen);
        assert_eq!(a.list.current, Some(2));
        assert_eq!(a.p.get("pause").as_deref(), Some("yes"));

        a.open_path(dir.join("multi.mkv"));
        assert_eq!(a.p.number("speed"), 1.0);
        seek_end(&mut a);
        pump(&mut a, |a| a.list.current == Some(1));
        assert!(a.notice.as_ref().is_some_and(|(s, _)| s.starts_with("다음: ")));
        assert!(a.toast.visible() && a.toast.text().starts_with("다음: "));
        let t = Instant::now();
        pump(&mut a, |_| t.elapsed() > Duration::from_millis(1000));
        assert_eq!(a.list.current, Some(1), "auto-advance fired only once");
        // the toast goes with its notice after 1.5 s
        a.notice = a.notice.take().map(|(s, _)| (s, Instant::now() - NOTICE_FOR - Duration::from_millis(1)));
        a.tick();
        assert!(a.notice.is_none() && !a.toast.visible());

        a.open_path(dir.clone());
        assert_eq!(
            names(&a),
            ["multi.mkv", "silent.mp4", "영상.mp4", "silent.m4a", "영상.m4a"]
        );
        assert_eq!(a.list.current, Some(0));
        assert_eq!(current(&a), "multi.mkv");
        pump(&mut a, |a| a.loaded);

        let volume = a.p.number("volume");
        a.command(Command::ToggleMute);
        assert_eq!(a.p.get("mute").as_deref(), Some("yes"));
        a.command(Command::ToggleMute);
        assert_eq!(a.p.get("mute").as_deref(), Some("no"));
        assert_eq!(a.p.number("volume"), volume);

        a.play_index(2);
        assert_eq!(current(&a), "영상.mp4");
        pump(&mut a, |a| a.loaded && a.p.number("time-pos") > 0.2);
        a.command(Command::Screenshot);
        let shot = std::fs::read_dir(&shots)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("영상_00-00-0") && n.ends_with(".png"));
        assert!(shot.is_some(), "screenshot file in {}", shots.display());
        assert_eq!(
            a.notice.as_ref().map(|(s, _)| s.as_str()),
            Some(strings::screenshot_saved())
        );

        a.open_path(dir.join("silent.m4a"));
        pump(&mut a, |a| a.loaded);
        assert!(!a.video);
        assert_eq!(names(&a), ["silent.m4a", "영상.m4a"]);

        // unplayable targets keep the old list and playback
        let (before_list, before_file) = (a.list.clone(), a.file.clone());
        a.open_path(dir.join("없음.mp4"));
        assert_eq!(
            a.notice.as_ref().map(|(s, _)| s.as_str()),
            Some(strings::file_not_found())
        );
        assert_eq!((&a.list, &a.file), (&before_list, &before_file));
        let empty = data_dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        a.open_path(empty);
        assert_eq!(
            a.notice.as_ref().map(|(s, _)| s.as_str()),
            Some(strings::nothing_to_play())
        );
        assert_eq!((&a.list, &a.file), (&before_list, &before_file));
        let saved = Playlist::load(&data_dir.join("playlist.txt"));
        assert_eq!(saved.items, before_list.items);

        let gone = data_dir.join("gone.mp4");
        std::fs::copy(dir.join("silent.mp4"), &gone).unwrap();
        a.list.items.push(gone.clone());
        std::fs::remove_file(&gone).unwrap();
        let last = a.list.items.len() - 1;
        a.play_index(last);
        assert_eq!(
            a.notice.as_ref().map(|(s, _)| s.as_str()),
            Some(strings::file_not_found())
        );
        assert_eq!(current(&a), "silent.m4a");
        assert_eq!(a.list.items.len(), 3);
        assert!(data_dir.join("playlist.txt").is_file());

        let w = a.window;
        unsafe {
            KillTimer(w, 1);
        }
        drop(a);
        unsafe {
            DestroyWindow(w);
        }
        let _ = std::fs::remove_dir_all(&data_dir);
        let _ = std::fs::remove_dir_all(&shots);
    }

    #[test]
    fn panel_drop_appends_and_delete_removes() {
        use crate::input::Command;
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        let current = |a: &App| a.file.as_ref().map(|p| name(p)).unwrap_or_default();
        a.open_path(dir.join("silent.mp4"));
        pump(&mut a, |a| a.loaded);
        assert_eq!(a.list.items.len(), 3);
        assert!(!a.list_open);
        let full = a.transport().bounds;
        a.command(Command::ToggleList);
        assert!(a.list_open);
        assert_ne!(unsafe { GetWindowLongW(a.panel, -16) } & 0x10000000, 0, "the panel shows");
        let panel = window_rect(a.panel);
        let mut origin = Point { x: panel.l, y: panel.t };
        unsafe { ScreenToClient(a.window, &mut origin) };
        assert_eq!(origin.x + panel.w(), area(a.window).r, "docked to the right edge");
        assert!(a.transport().bounds.r < origin.x, "the bar ends at the panel's left edge");
        assert!(a.transport().bounds.r < full.r);
        // the panel does not take the keyboard from the main window
        assert_eq!(unsafe { GetWindowLongW(a.panel, -20) } & 0x08000000, 0x08000000);

        // dropping a folder on the panel appends its files after the list
        let before = a.list.items.len();
        a.append(vec![dir.clone()]);
        assert!(a.list.items.len() > before, "the count grows");
        assert_eq!(a.list.items.len(), before + 5);
        assert_eq!(a.list.current, Some(1), "appending never moves the current row");

        // Delete removes the selected row; a row above the current one keeps it playing
        a.list.selected = Some(0);
        a.command(Command::DeleteSelected);
        assert_eq!(a.list.items.len(), before + 4);
        assert_eq!(a.list.current, Some(0));
        assert_eq!(current(&a), "silent.mp4");
        assert_eq!(a.list.selected, None);
        // removing the current row plays the row that took its place and keeps the speed
        a.command(Command::Speed(1));
        a.list.selected = Some(0);
        a.command(Command::DeleteSelected);
        assert_eq!(a.list.current, Some(0));
        assert_eq!(current(&a), name(&a.list.items[0]));
        assert_ne!(current(&a), "silent.mp4");
        assert_eq!(a.speed, 1.25);
        pump(&mut a, |a| a.loaded);
        // removing the last remaining row stops playback and shows the empty screen
        a.list.items.truncate(1);
        a.list.current = Some(0);
        a.list.selected = Some(0);
        a.command(Command::DeleteSelected);
        assert!(a.list.items.is_empty() && a.list.current.is_none());
        assert!(a.file.is_none() && !a.loaded, "playback stopped");
        // with no row selected Delete does nothing
        a.command(Command::DeleteSelected);
        finish(a);
    }

    fn mouse(a: &mut App, msg: u32, x: i32, y: i32) {
        let l = ((y as isize) << 16) | (x as isize & 0xffff);
        a.input(Input { window: a.panel, msg, w: 1, l });
    }
    #[test]
    fn panel_click_double_click_drag_and_scroll() {
        use crate::input::Command;
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let ghost = |n: usize| PathBuf::from(format!("Z:/없는/{n}.mp4"));
        a.list = Playlist {
            items: (0..30).map(ghost).collect(),
            current: Some(2),
            selected: None,
            source: Source::Manual,
        };
        a.command(Command::ToggleList);
        let dpi = a.transport().dpi;
        let row_y = |row: i32| (40 + row * 30 + 15) * dpi / 96;
        let x = 60 * dpi / 96;
        // click selects
        mouse(&mut a, 0x201, x, row_y(4));
        mouse(&mut a, 0x202, x, row_y(4));
        assert_eq!(a.list.selected, Some(4));
        // double-click plays; a missing file only says so
        mouse(&mut a, 0x203, x, row_y(5));
        mouse(&mut a, 0x202, x, row_y(5));
        assert_eq!(a.notice.as_ref().map(|(s, _)| s.as_str()), Some(strings::file_not_found()));
        assert_eq!(a.list.current, Some(2));
        // dragging a row onto another reorders; the current and selected rows follow
        mouse(&mut a, 0x201, x, row_y(1));
        mouse(&mut a, 0x200, x, row_y(2));
        mouse(&mut a, 0x200, x, row_y(6));
        mouse(&mut a, 0x202, x, row_y(6));
        assert_eq!(a.list.items[6], ghost(1));
        assert_eq!(a.list.items[1], ghost(2));
        assert_eq!(a.list.current, Some(1));
        assert_eq!(a.list.selected, Some(6));
        // a plain click does not reorder
        let items = a.list.items.clone();
        mouse(&mut a, 0x201, x, row_y(3));
        mouse(&mut a, 0x202, x, row_y(3));
        assert_eq!(a.list.items, items);
        // the wheel scrolls three rows and stops at both ends
        assert_eq!(a.list_scroll, 0);
        a.scroll_list(1);
        assert_eq!(a.list_scroll, 3);
        let rows = a.list_layout().rows_visible();
        for _ in 0..40 {
            a.scroll_list(1);
        }
        assert_eq!(a.list_scroll, 30 - rows);
        for _ in 0..40 {
            a.scroll_list(-1);
        }
        assert_eq!(a.list_scroll, 0);
        // with the list scrolled, a click hits the absolute row
        a.scroll_list(1);
        mouse(&mut a, 0x201, x, row_y(0));
        mouse(&mut a, 0x202, x, row_y(0));
        assert_eq!(a.list.selected, Some(3));
        finish(a);
    }

    fn two_media() -> (PathBuf, PathBuf) {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        (dir.join("silent.m4a"), dir.join("silent.mp4"))
    }
    fn finish(a: App) {
        let w = a.window;
        unsafe {
            KillTimer(w, 1);
        }
        drop(a);
        unsafe {
            DestroyWindow(w);
        }
        INPUT.with(|q| q.borrow_mut().clear());
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> H;
        fn GlobalLock(h: H) -> *mut u8;
        fn GlobalUnlock(h: H) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowTextW(h: H, text: *mut u16, len: i32) -> i32;
    }
    fn window_text(h: H) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), 256) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
    /// A WM_DROPFILES handle for `paths` dropped at client point `at` (DragFinish frees it).
    fn fake_drop(paths: &[PathBuf], at: Point) -> H {
        use std::os::windows::ffi::OsStrExt;
        let mut text: Vec<u16> = Vec::new();
        for p in paths {
            text.extend(p.as_os_str().encode_wide());
            text.push(0);
        }
        text.push(0);
        // DROPFILES: pFiles, pt, fNC, fWide, then the double-null-terminated wide list
        let head: [i32; 5] = [20, at.x, at.y, 0, 1];
        unsafe {
            let h = GlobalAlloc(0x42, 20 + text.len() * 2);
            let m = GlobalLock(h);
            std::ptr::copy_nonoverlapping(head.as_ptr() as *const u8, m, 20);
            std::ptr::copy_nonoverlapping(text.as_ptr() as *const u8, m.add(20), text.len() * 2);
            GlobalUnlock(h);
            h
        }
    }

    #[test]
    fn startup_path_opens_without_the_coalescer() {
        let (music, video) = two_media();
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        a.start(vec![music.clone()]);
        // opened right away: no 400 ms wait and no empty screen first
        assert_eq!(a.file.as_ref(), Some(&music));
        assert_eq!(a.list.items.len(), 2, "the folder's two music files");
        assert!(a.coalescer.since.is_none(), "nothing waits in the coalescer");
        // a music file comes up as the card: the window is already the card when it first shows
        assert!(a.audio);
        assert_ne!(unsafe { IsWindowVisible(a.window) }, 0);
        let size = a.audio_size();
        let r = window_rect(a.window);
        assert_eq!((r.w(), r.h()), (size.x, size.y));
        // a handoff right after startup joins the startup set as one list
        a.feed(vec![video.clone()]);
        pump(&mut a, |a| a.list.items.contains(&video));
        assert_eq!(a.list.items, vec![music, video]);
        finish(a);
    }

    #[test]
    fn unplayable_item_steps_to_the_next() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let data = exe.with_file_name(format!("bodle-bad-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let bad = data.join("깨진.mp4");
        std::fs::write(&bad, vec![0x5au8; 4096]).unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        // a modal box would block the test: close any that shows and remember it did
        let boxed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = boxed.clone();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = stop.clone();
        let closer = std::thread::spawn(move || {
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                let w = unsafe { FindWindowW(wide("#32770").as_ptr(), wide("보들").as_ptr()) };
                if w != 0 {
                    seen.store(true, std::sync::atomic::Ordering::SeqCst);
                    unsafe {
                        PostMessageW(w, 0x10, 0, 0);
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let good = dir.join("silent.mp4");
        a.list = Playlist { items: vec![bad.clone(), good.clone()], current: Some(0), selected: None, source: Source::Manual };
        a.play_index(0);
        pump(&mut a, |a| a.file.as_ref() == Some(&good) && a.loaded);
        assert_eq!(a.list.current, Some(1));
        assert!(a.notice.as_ref().is_some_and(|(s, _)| s.starts_with("재생할 수 없어")), "{:?}", a.notice);
        assert!(!boxed.load(std::sync::atomic::Ordering::SeqCst), "no modal box while a next item exists");
        // nothing left to step to: the box stays
        a.list = Playlist { items: vec![good.clone(), bad.clone()], current: Some(1), selected: None, source: Source::Manual };
        a.play_index(1);
        pump(&mut a, |a| a.file.is_none());
        let t = Instant::now();
        while !boxed.load(std::sync::atomic::Ordering::SeqCst) && t.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(boxed.load(std::sync::atomic::Ordering::SeqCst), "the last item's error is a box");
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        closer.join().unwrap();
        finish(a);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn opened_subtitle_attaches_to_the_video() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        a.open_path(dir.join("영상.mp4"));
        pump(&mut a, |a| a.loaded && a.video);
        let (list, file) = (a.list.clone(), a.file.clone());
        let smi = |a: &App| a.p.tracks().iter().any(|t| t.kind == "sub" && t.external && t.label().contains("old"));
        assert!(!smi(&a));
        // a handoff of one subtitle (a double-click in Explorer, or Ctrl+O) attaches it
        a.feed(vec![dir.join("old.smi")]);
        pump(&mut a, |a| smi(a));
        assert_eq!((&a.list, &a.file), (&list, &file), "the list and the video stay");
        finish(a);
    }

    #[test]
    fn forward_reaches_window() {
        let (first, second) = two_media();
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        let sent = vec![first.clone(), second.clone()];
        let worker = std::thread::spawn(move || crate::single::forward(&sent));
        // the 400 ms coalescing window must elapse before the list is replaced
        pump(&mut a, |a| a.list.items.len() == 2);
        assert_eq!(a.list.items, vec![first, second]);
        assert!(worker.join().unwrap());
        finish(a);
    }

    static BOX_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    const BOX_TITLE: &str = "보들 busy-window test";
    unsafe extern "system" fn open_box(_: H, _: u32, id: usize, _: u32) {
        KillTimer(0, id);
        MessageBoxW(0, wide("test").as_ptr(), wide(BOX_TITLE).as_ptr(), 0x40);
        BOX_CLOSED.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    #[test]
    fn busy_window_does_not_hang() {
        use std::sync::atomic::Ordering;
        let (first, second) = two_media();
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        BOX_CLOSED.store(false, Ordering::SeqCst);
        // closes the modal box by itself so no run can wait for a human
        let closer = std::thread::spawn(|| {
            let until = Instant::now() + Duration::from_secs(8);
            while Instant::now() < until {
                let box_window = unsafe { FindWindowW(wide("#32770").as_ptr(), wide(BOX_TITLE).as_ptr()) };
                if box_window != 0 {
                    std::thread::sleep(Duration::from_millis(1500));
                    unsafe {
                        PostMessageW(box_window, 0x10, 0, 0);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let sent = vec![first.clone(), second.clone()];
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            let started = Instant::now();
            let ok = crate::single::forward(&sent);
            (ok, started.elapsed())
        });
        unsafe {
            SetTimer(0, 0, 50, open_box as *const () as usize);
        }
        pump(&mut a, |a| a.list.items.len() == 2);
        assert!(BOX_CLOSED.load(Ordering::SeqCst), "applied while the box was still open");
        assert_eq!(a.list.items, vec![first, second]);
        let (ok, took) = worker.join().unwrap();
        assert!(ok);
        assert!(took < Duration::from_secs(6), "forward took {took:?}");
        closer.join().unwrap();
        finish(a);
    }

    #[test]
    fn settings_survive_restart() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let data = exe.with_file_name(format!("bodle-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let want = rect(100, 100, 900, 600);
        let media = dir.join("영상.mp4");
        {
            let mut a = App::create(exe.clone(), Some(&data)).unwrap();
            let _ = a.p.set("mute", "yes");
            a.set_volume(30.);
            unsafe {
                SetWindowPos(a.window, 0, want.l, want.t, want.w(), want.h(), 0x14);
            }
            // a list with a current file, played far enough that the resume point is real
            a.list = Playlist {
                items: vec![media.clone()],
                current: Some(0),
                selected: None,
                source: Source::Manual,
            };
            a.play_index(0);
            pump(&mut a, |a| a.video && a.p.number("time-pos") > 0.2);
            a.p.command(&["seek", "1.5", "absolute+exact"]).unwrap();
            pump(&mut a, |a| (a.p.number("time-pos") - 1.5).abs() < 0.3);
            // a row the list has not saved yet
            a.list.items.push(dir.join("silent.mp4"));
            // Windows shutting down: the session-end messages run the same save as a close
            unsafe {
                assert_eq!(procedure(a.window, 0x11, 0, 0), 1, "the shutdown may go ahead");
                procedure(a.window, 0x16, 1, 0);
            }
            while let Some(e) = INPUT.with(|q| q.borrow_mut().pop_front()) {
                a.input(e);
            }
            assert!(a.quit);
            assert_eq!(Playlist::load(&data.join("playlist.txt")).items.len(), 2, "the list is saved");
            finish(a);
        }
        {
            let mut a = App::create(exe.clone(), Some(&data)).unwrap();
            let _ = a.p.set("mute", "yes");
            assert_eq!(a.p.number("volume"), 30.);
            assert_eq!(a.volume, 30.);
            assert_eq!(window_rect(a.window), want);
            // launching with no file starts fresh: the saved list is not reopened
            a.start(vec![]);
            assert!(a.file.is_none());
            assert!(a.list.items.is_empty());
            finish(a);
        }
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn audio_mode_switch_and_anchor() {
        use crate::audioview::{AudioAction, AudioLayout, DRAG_HIT};
        use crate::input::Command;
        use settings::Shape;
        const CAPTION: u32 = 0x00c00000;
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        let dpi = unsafe { GetDpiForWindow(a.window) } as i32;
        let px = |n: i32| (n * dpi + 48) / 96;
        // the framed video window stops shrinking at 360×240 DIP
        unsafe {
            SetWindowPos(a.window, 0, 0, 0, 100, 100, 0x16);
        }
        let small = window_rect(a.window);
        assert_eq!((small.w(), small.h()), (px(360), px(240)), "the video window's minimum");
        let video = rect(100, 100, 1060, 690);
        unsafe {
            SetWindowPos(a.window, 0, video.l, video.t, video.w(), video.h(), 0x14);
        }
        let size = |shape, list_rows| {
            let s = AudioLayout { shape, dpi, list_rows }.size();
            Point { x: px(s.x), y: px(s.y) }
        };
        let extent = |a: &App| {
            let r = window_rect(a.window);
            Point { x: r.w(), y: r.h() }
        };
        let corner = |a: &App| {
            let r = window_rect(a.window);
            Point { x: r.r, y: r.b }
        };
        let style = |a: &App| unsafe { GetWindowLongW(a.window, -16) } as u32;
        // a click on the main window at a point in DIP
        let click = |a: &mut App, p: Point| {
            let l = ((px(p.y) as isize) << 16) | (px(p.x) as isize & 0xffff);
            a.input(Input { window: a.window, msg: 0x201, w: 1, l });
            a.input(Input { window: a.window, msg: 0x202, w: 0, l });
        };
        let centre_of = |shape, rows, action| {
            let l = AudioLayout { shape, dpi: 96, list_rows: rows };
            let r = l.buttons().into_iter().find(|b| b.0 == action).unwrap().1;
            Point { x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 }
        };

        a.open_path(dir.join("silent.m4a"));
        pump(&mut a, |a| a.loaded);
        assert_eq!(a.list.items.len(), 2, "the folder's two music files");
        let card = size(Shape::Card, 0);
        assert_eq!(extent(&a), card);
        let anchor = settings::clamp_corner(Point { x: video.r, y: video.b }, card, &work_areas());
        assert_eq!(corner(&a), anchor, "the card keeps the old bottom-right corner");
        assert_eq!(style(&a) & CAPTION, 0, "no title bar");
        assert_ne!(style(&a) & 0x00020000, 0, "the taskbar button still minimises");
        assert!(DRAG_HIT.with(|d| d.borrow().is_some()));
        // empty space and the art drag the window; buttons stay clickable
        let hit = |a: &App, p: Point| {
            let mut s = Point { x: px(p.x), y: px(p.y) };
            unsafe {
                ClientToScreen(a.window, &mut s);
                procedure(a.window, 0x84, 0, ((s.y as isize) << 16) | (s.x as isize & 0xffff))
            }
        };
        assert_eq!(hit(&a, Point { x: 115, y: 137 }), 2, "the art is a caption");
        assert_eq!(hit(&a, Point { x: 115, y: 316 }), 1, "Play is client");

        // the list opens inside the card and closes again
        a.command(Command::ToggleList);
        assert_eq!(extent(&a), size(Shape::Card, 2));
        assert_eq!(corner(&a), anchor);
        a.command(Command::ToggleList);
        assert_eq!(extent(&a), card);

        a.command(Command::ToggleShape);
        assert_eq!(a.settings.shape, Shape::Strip);
        assert_eq!(extent(&a), size(Shape::Strip, 0));
        assert_eq!(corner(&a), anchor, "folding keeps the bottom-right corner");
        // List on the strip drops the list below the strip, which stays where it was
        let strip_top = window_rect(a.window).t;
        click(&mut a, centre_of(Shape::Strip, 0, AudioAction::List));
        assert_eq!(a.settings.shape, Shape::Strip, "the strip keeps its shape");
        let strip_list = size(Shape::Strip, 2);
        assert_eq!(extent(&a), strip_list);
        let below = Point { x: anchor.x, y: strip_top + strip_list.y };
        assert_eq!(corner(&a), settings::clamp_corner(below, strip_list, &work_areas()));
        assert_eq!(a.settings.audio_corner, Some(corner(&a)), "the corner is saved");
        assert_eq!(
            hit(&a, centre_of(Shape::Strip, 2, AudioAction::Add)),
            1,
            "the add row under the strip list is client"
        );
        // a drop on the strip's list appends
        let drop_at = |a: &mut App, p: Point, paths: Vec<PathBuf>| {
            let h = fake_drop(&paths, Point { x: px(p.x), y: px(p.y) });
            a.input(Input { window: a.window, msg: 0x233, w: h as usize, l: 0 });
        };
        drop_at(&mut a, Point { x: 100, y: 80 }, vec![dir.join("영상.m4a")]);
        assert_eq!(a.list.items.len(), 3);
        assert_eq!(a.settings.shape, Shape::Strip);
        assert_eq!(extent(&a), size(Shape::Strip, 3));
        assert_eq!(window_rect(a.window).t, strip_top, "a longer list keeps the strip in place");
        a.list.selected = Some(2);
        a.command(Command::DeleteSelected);
        assert_eq!(extent(&a), strip_list);
        // List again closes it, leaving the strip
        click(&mut a, centre_of(Shape::Strip, 2, AudioAction::List));
        assert_eq!(a.settings.shape, Shape::Strip);
        assert_eq!(extent(&a), size(Shape::Strip, 0));
        assert_eq!(window_rect(a.window).t, strip_top);
        // unfold from strip and list goes to the card with the list open
        click(&mut a, centre_of(Shape::Strip, 0, AudioAction::List));
        click(&mut a, centre_of(Shape::Strip, 2, AudioAction::Fold));
        assert_eq!(a.settings.shape, Shape::Card);
        assert_eq!(extent(&a), size(Shape::Card, 2));
        // the card grew from the strip and list's bottom-right corner; it anchors there from now on
        let anchor = corner(&a);
        // Pin keeps the window on top
        click(&mut a, centre_of(Shape::Card, 2, AudioAction::Pin));
        assert!(a.settings.pinned);
        assert_ne!(unsafe { GetWindowLongW(a.window, -20) } & 0x8, 0, "topmost");
        click(&mut a, centre_of(Shape::Card, 2, AudioAction::Pin));
        assert!(!a.settings.pinned);
        assert_eq!(unsafe { GetWindowLongW(a.window, -20) } & 0x8, 0);
        // Fold shrinks back to the strip
        click(&mut a, centre_of(Shape::Card, 2, AudioAction::Fold));
        assert_eq!(a.settings.shape, Shape::Strip);
        assert_eq!(extent(&a), size(Shape::Strip, 0));

        // a double-click on a button acts once: down, up, double-click, up
        let double_click = |a: &mut App, p: Point| {
            let l = ((px(p.y) as isize) << 16) | (px(p.x) as isize & 0xffff);
            for msg in [0x201, 0x202, 0x203, 0x202] {
                a.input(Input { window: a.window, msg, w: 1, l });
            }
        };
        double_click(&mut a, centre_of(Shape::Strip, 0, AudioAction::Fold));
        assert_eq!(a.settings.shape, Shape::Card, "unfolded exactly once");
        assert_eq!(extent(&a), card);
        let paused = |a: &App| a.p.get("pause").as_deref() == Some("yes");
        let before = paused(&a);
        double_click(&mut a, centre_of(Shape::Card, 0, AudioAction::Play));
        assert_eq!(paused(&a), !before, "pause toggled exactly once");
        // with the card list open, a drop on the list appends and the window grows to the new row
        // count
        a.command(Command::ToggleList);
        assert_eq!(extent(&a), size(Shape::Card, 2));
        drop_at(&mut a, Point { x: 100, y: 350 }, vec![dir.join("영상.m4a")]);
        assert_eq!(a.list.items.len(), 3);
        assert_eq!(a.file.as_deref(), Some(dir.join("silent.m4a").as_path()), "appending keeps playing");
        assert_eq!(extent(&a), size(Shape::Card, 3));
        assert_eq!(corner(&a), anchor);
        assert_eq!(DRAG_HIT.with(|d| d.borrow().map(|l| l.list_rows)), Some(3));
        a.list.selected = Some(2);
        a.command(Command::DeleteSelected);
        assert_eq!(extent(&a), size(Shape::Card, 2));
        assert_eq!(DRAG_HIT.with(|d| d.borrow().map(|l| l.list_rows)), Some(2));
        // a drop elsewhere on the card opens the file: the folder list, playing the dropped file
        drop_at(&mut a, Point { x: 115, y: 137 }, vec![dir.join("영상.m4a")]);
        assert_eq!(a.file.as_deref(), Some(dir.join("영상.m4a").as_path()));
        assert_eq!(a.list.items.len(), 2);
        assert_eq!(a.list.current, Some(1));
        pump(&mut a, |a| a.loaded);
        a.command(Command::ToggleShape);
        assert_eq!(a.settings.shape, Shape::Strip);

        a.open_path(dir.join("영상.mp4"));
        pump(&mut a, |a| a.loaded && a.video);
        assert_eq!(style(&a) & CAPTION, CAPTION, "the title bar is back");
        assert_eq!(window_text(a.window), "영상.mp4 · 보들");
        assert_eq!(window_rect(a.window), video, "the saved video rect");
        assert!(DRAG_HIT.with(|d| d.borrow().is_none()));
        assert_eq!(hit(&a, Point { x: 115, y: 137 }), 1, "video mode is plain client");

        // a switch while minimized stays minimized and restores to the right rect
        a.open_path(dir.join("silent.m4a"));
        pump(&mut a, |a| a.loaded && a.audio);
        unsafe {
            ShowWindow(a.window, 7);
        }
        a.open_path(dir.join("영상.mp4"));
        pump(&mut a, |a| a.loaded && a.video);
        assert_ne!(unsafe { IsIconic(a.window) }, 0, "still minimized");
        assert_eq!(style(&a) & CAPTION, CAPTION);
        unsafe {
            ShowWindow(a.window, 9);
        }
        assert_eq!(window_rect(a.window), video);
        finish(a);
    }

    #[repr(C)]
    struct Clsid(u32, u16, u16, [u8; 8]);
    extern "system" {
        fn GdipCreateBitmapFromHBITMAP(bitmap: H, palette: H, image: *mut H) -> i32;
        fn GdipSaveImageToFile(image: H, file: *const u16, encoder: *const Clsid, params: *const u8) -> i32;
        fn GdipDisposeImage(image: H) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(h: H, dc: H, flags: u32) -> i32;
    }
    fn save_bitmap(bitmap: H, name: &str) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("shots");
        std::fs::create_dir_all(&dir).unwrap();
        let png = Clsid(0x557cf406, 0x1a04, 0x11d3, [0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e]);
        unsafe {
            let mut image = 0;
            assert_eq!(GdipCreateBitmapFromHBITMAP(bitmap, 0, &mut image), 0);
            let path = wide(&dir.join(name).to_string_lossy());
            assert_eq!(GdipSaveImageToFile(image, path.as_ptr(), &png, null()), 0);
            GdipDisposeImage(image);
        }
    }
    /// Captures the composed window (video, layered bar, overlays) to target/shots/<name>.
    fn shot(a: &App, name: &str) {
        unsafe {
            DwmFlush();
            DwmFlush();
            let r = window_rect(a.window);
            let screen = GetDC(0);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, r.w(), r.h());
            let old = SelectObject(dc, bitmap);
            assert_ne!(PrintWindow(a.window, dc, 2), 0, "PrintWindow");
            SelectObject(dc, old);
            save_bitmap(bitmap, name);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(0, screen);
        }
    }
    /// Copies a screen rectangle (menus are separate top-level windows PrintWindow cannot see).
    fn screen_shot(r: Rect, name: &str) {
        unsafe {
            let screen = GetDC(0);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, r.w(), r.h());
            let old = SelectObject(dc, bitmap);
            // SRCCOPY | CAPTUREBLT so layered windows and menu shadows come along
            BitBlt(dc, 0, 0, r.w(), r.h(), screen, r.l, r.t, 0x40cc0020);
            SelectObject(dc, old);
            save_bitmap(bitmap, name);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(0, screen);
        }
    }
    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    }
    /// Opens the context menu at `point`, optionally walks `keys`, saves the window's screen area
    /// while it is open, then cancels it. The capture runs on a helper thread because the menu's
    /// modal loop owns this one.
    fn menu_shot(a: &mut App, point: Point, keys: &'static [u8], name: &'static str) {
        let (owner, bar, area) = (a.window, a.bar, window_rect(a.window));
        unsafe {
            SetForegroundWindow(owner);
        }
        let worker = std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(4);
            while Instant::now() < until {
                if unsafe { FindWindowW(wide("#32768").as_ptr(), null()) } != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(Duration::from_millis(400));
            for &k in keys {
                unsafe {
                    keybd_event(k, 0, 0, 0);
                    keybd_event(k, 0, 2, 0);
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            std::thread::sleep(Duration::from_millis(400));
            screen_shot(area, name);
            let bar_up = unsafe { IsWindowVisible(bar) } != 0;
            let mut result = 0;
            unsafe {
                SendMessageTimeoutW(owner, 0x1f, 0, 0, 2, 1000, &mut result);
            }
            bar_up
        });
        a.menu(0, point);
        assert!(worker.join().unwrap(), "the bar stays up while the popup menu is open");
    }
    /// Renders the bar states for a visual check against a-detail.html. Run with
    /// `powershell -File bodle/test.ps1 shots --ignored` (test.ps1 already supplies the `--`).
    #[test]
    #[ignore]
    fn shots() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        // BODLE_SHOTS_LANG=en renders the English screens
        let _keep = strings::Keep::new();
        strings::set_language(&std::env::var("BODLE_SHOTS_LANG").unwrap_or_else(|_| "ko".into()));
        let exe = std::env::current_exe().unwrap();
        let mut a = App::create(exe, None).unwrap();
        let _ = a.p.set("mute", "yes");
        unsafe {
            SetWindowPos(a.window, 0, 80, 60, 960, 590, 0x14);
            ShowWindow(a.window, 5);
        }
        // the empty screen, before anything is opened
        let settle = |a: &mut App, ms: u64| {
            let t = Instant::now();
            pump(a, |_| t.elapsed() > Duration::from_millis(ms));
        };
        settle(&mut a, 300);
        a.paint_window();
        shot(&a, "empty.png");
        a.open_path(dir.join("영상.mp4"));
        pump(&mut a, |a| a.video && a.p.number("time-pos") > 0.6);
        a.p.command(&["seek", "1.5", "absolute+exact"]).unwrap();
        let wait = |a: &mut App, ms: u64| {
            let t = Instant::now();
            pump(a, |_| t.elapsed() > Duration::from_millis(ms));
        };
        wait(&mut a, 400);
        let show = |a: &mut App| {
            let mut inside = Point { x: 200, y: 120 };
            unsafe {
                ClientToScreen(a.window, &mut inside);
            }
            // a held drag keeps the bar up while mpv redraws with the lifted subtitles
            a.drag = Some(Action::Volume);
            a.pointer(inside, true);
            let t = Instant::now();
            pump(a, |_| t.elapsed() > Duration::from_millis(300));
            a.drag = None;
            a.time = a.p.number("time-pos");
            a.duration = a.p.number("duration");
            a.volume = a.p.number("volume");
            a.mouse_activity = Some(Instant::now());
            a.last_mouse = inside;
            a.pointer(inside, true);
            assert!(a.bar_visible);
            assert!(a.paint_bar());
        };
        // ① windowed, playing, speed chip, prev/next (the folder has three videos)
        a.p.set_speed(1.5).unwrap();
        a.speed = 1.5;
        a.set_volume(70.);
        show(&mut a);
        shot(&a, "windowed-playing.png");
        // toast pill (short, then long) and the dark context menu with its speed submenu
        a.feedback("1.5배");
        settle(&mut a, 200);
        shot(&a, "toast.png");
        a.feedback("다음: 여행 브이로그 4화.mp4");
        settle(&mut a, 200);
        shot(&a, "toast-long.png");
        a.toast.hide();
        show(&mut a);
        let mut at = Point { x: 330, y: 50 };
        unsafe {
            ClientToScreen(a.window, &mut at);
        }
        menu_shot(&mut a, at, &[], "menu.png");
        show(&mut a);
        menu_shot(&mut a, at, &[0x28, 0x28, 0x28, 0x28, 0x27], "menu-speed.png");

        // the playlist panel over the video: a folder list with a long and a missing item
        a.open_path(dir.clone());
        pump(&mut a, |a| a.video || a.loaded);
        a.play_index(2);
        pump(&mut a, |a| a.video && a.p.number("time-pos") > 0.3);
        for n in ["여행 브이로그 4화.mp4", "아주아주 긴 이름의 영상 파일이 잘려서 보이는지 확인하는 용도.mp4", "없는 파일 6화.mp4"] {
            a.list.items.push(dir.join(n));
        }
        a.list.source = Source::Folder(dir.clone());
        a.list.selected = Some(3);
        a.command(crate::input::Command::ToggleList);
        wait(&mut a, 400);
        show(&mut a);
        shot(&a, "list-video.png");
        a.command(crate::input::Command::ToggleList);
        wait(&mut a, 300);
        a.p.set_speed(1.5).unwrap();
        a.speed = 1.5;
        show(&mut a);

        // paused + muted: 음소거 replaces the rail
        a.p.set("pause", "yes").unwrap();
        a.paused = true;
        a.muted = true;
        show(&mut a);
        shot(&a, "windowed-paused-muted.png");
        a.muted = false;
        // 420–639 DIP: Subs and Audio move into More
        let dpi = a.transport().dpi;
        let px = |n: i32| n * dpi / 96;
        unsafe {
            SetWindowPos(a.window, 0, 0, 0, px(560), px(380), 0x16);
        }
        a.layout();
        wait(&mut a, 300);
        show(&mut a);
        shot(&a, "windowed-narrow.png");
        // below 420 DIP: speaker icon only
        unsafe {
            SetWindowPos(a.window, 0, 0, 0, px(400), px(320), 0x16);
        }
        a.layout();
        wait(&mut a, 300);
        show(&mut a);
        shot(&a, "windowed-tiny.png");
        unsafe {
            SetWindowPos(a.window, 0, 0, 0, 960, 590, 0x16);
        }
        a.layout();
        // ② fullscreen: thin rail and the centre button
        a.p.set_speed(1.).unwrap();
        a.speed = 1.;
        a.fullscreen();
        wait(&mut a, 500);
        let mut center = Point { x: 300, y: 300 };
        unsafe {
            ClientToScreen(a.window, &mut center);
        }
        a.time = a.p.number("time-pos");
        a.duration = a.p.number("duration");
        a.pointer(center, true);
        assert!(!a.bar_visible && a.center_visible);
        a.paint_progress();
        shot(&a, "fullscreen.png");
        let mut bottom = Point { x: 300, y: a.transport().bounds.t + 10 };
        unsafe {
            ClientToScreen(a.window, &mut bottom);
        }
        a.pointer(bottom, true);
        assert!(a.bar_visible);
        assert!(a.paint_bar());
        shot(&a, "fullscreen-bar.png");
        // the top bar: name and window buttons, then with the pointer on Close
        let t = a.top_layout();
        let mut name_point = Point { x: t.bounds.l + 200, y: t.bounds.t + 8 };
        let close = t.buttons()[2].1;
        let px = |dip: i32| (dip * t.dpi + 48) / 96;
        let mut close_point = Point { x: t.bounds.l + px((close.l + close.r) / 2), y: t.bounds.t + px(20) };
        unsafe {
            ClientToScreen(a.window, &mut name_point);
            ClientToScreen(a.window, &mut close_point);
        }
        a.pointer(name_point, true);
        assert!(a.top_visible);
        assert!(a.paint_top());
        shot(&a, "fullscreen-top.png");
        a.pointer(close_point, true);
        assert_eq!(a.top_hover, Some(TopAction::Close));
        assert!(a.paint_top());
        shot(&a, "fullscreen-top-close.png");
        a.fullscreen();

        // the music card, the card with its list open, and the strip (no album art: placeholder)
        a.open_path(dir.join("silent.m4a"));
        pump(&mut a, |a| a.audio && a.loaded && a.p.number("time-pos") > 0.3);
        a.p.command(&["seek", "0.8", "absolute+exact"]).unwrap();
        a.set_volume(70.);
        wait(&mut a, 400);
        shot(&a, "audio-card.png");
        for n in ["새벽 버스.m4a", "비 오는 창가 (없는 파일).m4a"] {
            a.list.items.push(dir.join(n));
        }
        a.list.selected = Some(1);
        a.command(crate::input::Command::ToggleList);
        wait(&mut a, 400);
        shot(&a, "audio-card-list.png");
        a.command(crate::input::Command::ToggleShape);
        wait(&mut a, 400);
        shot(&a, "audio-strip.png");
        a.command(crate::input::Command::ToggleList);
        wait(&mut a, 400);
        shot(&a, "audio-strip-list.png");
        finish(a);
    }
}
