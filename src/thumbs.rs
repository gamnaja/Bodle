//! Timeline thumbnails: a hidden second engine on its own thread decodes the frame under the
//! pointer, and a click-through popup above the bar shows it with the time.
use crate::{
    app::{native_window, rect, timestamp},
    mpv::{Frame, Player},
    theme::{BLACK, OVERLAY_BASE, OVERLAY_TEXT, PANEL_ALPHA},
    vector::Canvas,
    win::*,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Posted to the main window when the worker has a frame (WM_APP + 7).
pub const READY: u32 = 0x8007;
/// The timeline splits into this many buckets (each at least a second); one frame each.
const BUCKETS: f64 = 200.;
/// Frames kept for the current file (320x240 at most: about 12 MB).
const CACHE: usize = 150;
/// Popup sizes in DIP.
const IMAGE_W: i32 = 160;
const IMAGE_MAX_H: i32 = 120;
const RADIUS: f32 = 8.;
const GAP: i32 = 4;
const PILL_H: i32 = 22;
const PILL_PAD: i32 = 8;
/// Distance kept from the client's sides and above the bar.
const MARGIN: i32 = 12;
const LIFT: i32 = 8;
const FONT: i32 = 12;

/// The bucket for `time` and the time to decode for it: the bucket's middle, kept a little before
/// the end (a seek to the very end often yields no frame).
pub fn bucket(duration: f64, time: f64) -> (i64, f64) {
    let size = (duration / BUCKETS).max(1.);
    let last = ((duration / size).ceil() as i64 - 1).max(0);
    let key = ((time.clamp(0., duration) / size).floor() as i64).min(last);
    let middle = ((key as f64 + 0.5) * size).min((duration - 0.25).max(0.));
    (key, middle)
}

enum Request {
    Frame { file: PathBuf, key: i64, time: f64 },
    /// Let go of the file, so it can be renamed or deleted.
    Close,
}
struct Done {
    file: PathBuf,
    key: i64,
    /// false: the file itself could not be opened
    opened: bool,
    frame: Option<Frame>,
}

/// Waits for event `id`; a load that ended (END_FILE after START_FILE) or a shutdown gives up.
fn wait_for(p: &Player, id: i32, timeout: Duration) -> Option<()> {
    let deadline = Instant::now() + timeout;
    let mut started = false;
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        match p.wait_id(left.as_secs_f64()) {
            e if e == id => return Some(()),
            1 => return None,
            6 => started = true,
            7 if started => return None,
            _ => {}
        }
    }
}
/// Drops events left from a step that timed out, so a late one is not taken for the next step's.
fn drain(p: &Player) {
    while p.wait_id(0.) != 0 {}
}

fn run(dll: PathBuf, notify: isize, requests: Receiver<Request>, done: Sender<Done>) {
    let Ok(p) = Player::new(&dll) else {
        return;
    };
    if p.initialize_thumbs().is_err() {
        return;
    }
    let mut open: Option<PathBuf> = None;
    while let Ok(mut r) = requests.recv() {
        // latest wins: positions passed over while busy are not worth decoding
        while let Ok(newer) = requests.try_recv() {
            r = newer;
        }
        let Request::Frame { file, key, time } = r else {
            if open.take().is_some() {
                let _ = p.command(&["stop"]);
            }
            continue;
        };
        let mut opened = true;
        let frame = (|| {
            if open.as_ref() != Some(&file) {
                open = None;
                drain(&p);
                opened = false;
                p.command(&["loadfile", &file.to_string_lossy()]).ok()?;
                // FILE_LOADED, then the first PLAYBACK_RESTART of the opening frame
                wait_for(&p, 8, Duration::from_secs(10))?;
                wait_for(&p, 21, Duration::from_secs(5))?;
                opened = true;
                open = Some(file.clone());
            }
            drain(&p);
            p.command(&["seek", &time.to_string(), "absolute+exact"]).ok()?;
            wait_for(&p, 21, Duration::from_secs(5))?;
            // only a picture from where we asked
            if (p.number("time-pos") - time).abs() > 1.5 {
                return None;
            }
            (0..20).find_map(|_| {
                p.frame().or_else(|| {
                    std::thread::sleep(Duration::from_millis(10));
                    None
                })
            })
        })();
        if done.send(Done { file, key, opened, frame }).is_err() {
            break;
        }
        unsafe {
            PostMessageW(notify, READY, 0, 0);
        }
    }
}

pub struct Thumbs {
    dll: PathBuf,
    notify: H,
    worker: Option<(Sender<Request>, Receiver<Done>)>,
    file: Option<PathBuf>,
    cache: VecDeque<(i64, Arc<Frame>)>,
    sent: Option<i64>,
    /// buckets that gave no frame, and whether the file itself would not open: never asked again
    failed: Vec<i64>,
    broken: bool,
}

impl Thumbs {
    pub fn new(dll: PathBuf, notify: H) -> Self {
        Self { dll, notify, worker: None, file: None, cache: VecDeque::new(), sent: None, failed: Vec::new(), broken: false }
    }
    fn forget(&mut self) {
        self.file = None;
        self.cache.clear();
        self.sent = None;
        self.failed.clear();
        self.broken = false;
    }
    /// The playing file changed or stopped: drop the cache and let the hidden engine close its file.
    pub fn close(&mut self) {
        self.forget();
        if let Some((tx, _)) = &self.worker {
            let _ = tx.send(Request::Close);
        }
    }
    /// The frame for `time` when it is cached; otherwise asks the worker for it and returns None.
    pub fn frame_at(&mut self, file: &Path, duration: f64, time: f64) -> Option<Arc<Frame>> {
        if self.file.as_deref() != Some(file) {
            self.forget();
            self.file = Some(file.to_path_buf());
        }
        let (key, middle) = bucket(duration, time);
        if let Some((_, f)) = self.cache.iter().find(|(k, _)| *k == key) {
            return Some(f.clone());
        }
        if self.sent != Some(key) && !self.broken && !self.failed.contains(&key) {
            let (dll, notify) = (self.dll.clone(), self.notify);
            let (tx, _) = self.worker.get_or_insert_with(|| {
                let (tx, requests) = channel();
                let (done, rx) = channel();
                std::thread::spawn(move || run(dll, notify, requests, done));
                (tx, rx)
            });
            if tx.send(Request::Frame { file: file.to_path_buf(), key, time: middle }).is_ok() {
                self.sent = Some(key);
            }
        }
        None
    }
    /// Takes in what the worker finished; true when a frame for the current file arrived.
    pub fn collect(&mut self) -> bool {
        let Some((_, rx)) = &self.worker else {
            return false;
        };
        let mut fresh = false;
        while let Ok(d) = rx.try_recv() {
            if self.file.as_deref() != Some(&*d.file) {
                continue;
            }
            if self.sent == Some(d.key) {
                self.sent = None;
            }
            let Some(frame) = d.frame else {
                if d.opened {
                    self.failed.push(d.key);
                } else {
                    self.broken = true;
                }
                continue;
            };
            self.cache.retain(|(k, _)| *k != d.key);
            self.cache.push_back((d.key, Arc::new(frame)));
            if self.cache.len() > CACHE {
                self.cache.pop_front();
            }
            fresh = true;
        }
        fresh
    }
}

/// Where the popup goes and what sits where inside it.
#[derive(Debug, PartialEq)]
pub struct Geometry {
    /// popup rectangle in client pixels
    pub window: Rect,
    /// image rectangle in popup DIP
    pub image: Rect,
    /// time pill in popup DIP
    pub pill: Rect,
}

/// The image keeps the frame's aspect inside 160 wide by 120 high (DIP); without a frame it is
/// 16:9. The time pill sits under it, and the whole popup sits `LIFT` above the bar, centred on
/// the pointer and `MARGIN` inside the client.
pub fn geometry(client: Rect, dpi: i32, bar_top: i32, x: i32, size: Option<(usize, usize)>, text_w: i32) -> Geometry {
    let dpi = dpi.max(96);
    let px = |n: i32| (n * dpi + 48) / 96;
    let (iw, ih) = match size {
        Some((w, h)) if w > 0 && h > 0 => {
            let h_at_w = (IMAGE_W as usize * h / w) as i32;
            if h_at_w > IMAGE_MAX_H {
                (((IMAGE_MAX_H as usize * w) / h).max(1) as i32, IMAGE_MAX_H)
            } else {
                (IMAGE_W, h_at_w.max(1))
            }
        }
        _ => (IMAGE_W, IMAGE_W * 9 / 16),
    };
    let pw = (text_w + 2 * PILL_PAD).max(PILL_H * 2);
    let bw = iw.max(pw);
    let bh = ih + GAP + PILL_H;
    let (w, h) = (px(bw), px(bh));
    let left = (x - w / 2).min(client.w() - px(MARGIN) - w).max(px(MARGIN));
    let bottom = bar_top - px(LIFT);
    let image = rect((bw - iw) / 2, 0, (bw - iw) / 2 + iw, ih);
    let pill = rect((bw - pw) / 2, ih + GAP, (bw - pw) / 2 + pw, bh);
    Geometry { window: rect(left, bottom - h, left + w, bottom), image, pill }
}

pub struct Preview {
    pub window: H,
    visible: bool,
    shown: Option<Arc<Frame>>,
    /// what the last paint showed: popup rectangle, time label and picture
    painted: Option<(Rect, String, usize)>,
}

impl Preview {
    pub fn new(parent: H) -> Result<Self, String> {
        // same as the toast: layered, click-through, never takes focus
        let window = native_window("STATIC", "", 0x40000000 | 0x06000000, parent, 0, 0, 0, 0)?;
        unsafe {
            let style = GetWindowLongW(window, -20);
            SetWindowLongW(window, -20, style | 0x80000 | 0x20 | 0x08000000);
        }
        Ok(Self { window, visible: false, shown: None, painted: None })
    }
    pub fn visible(&self) -> bool {
        self.visible
    }
    /// Shows `time` at pointer `x` (client pixels) above `bar_top`. A `frame` replaces the image;
    /// without one the last image stays, so moving along the timeline does not flicker.
    pub fn show(&mut self, client: Rect, dpi: i32, bar_top: i32, x: i32, time: f64, frame: Option<Arc<Frame>>) {
        if frame.is_some() {
            self.shown = frame;
        }
        let dpi = dpi.max(96);
        let text = timestamp(time);
        let font = (FONT * dpi + 48) / 96;
        let text_w = text_width(&text, font, 600) * 96 / dpi;
        let size = self.shown.as_ref().map(|f| (f.width, f.height));
        let g = geometry(client, dpi, bar_top, x, size, text_w);
        // a resting pointer asks every tick: repaint only what changed
        let key = (g.window, text.clone(), self.shown.as_ref().map_or(0, |f| Arc::as_ptr(f) as usize));
        if self.visible && self.painted.as_ref() == Some(&key) {
            return;
        }
        self.painted = Some(key);
        unsafe {
            SetWindowPos(self.window, 0, g.window.l, g.window.t, g.window.w(), g.window.h(), 0x10);
        }
        let shown = self.shown.clone();
        let drawn = paint_matte(self.window, |dc, _| {
            if let Some(v) = Canvas::new(dc, dpi) {
                let (i, p) = (g.image, g.pill);
                let f = |n: i32| n as f32;
                match &shown {
                    Some(fr) => {
                        // a hairline of dark around the picture keeps bright frames apart from the video
                        v.fill_alpha(f(i.l), f(i.t), f(i.w()), f(i.h()), RADIUS, BLACK, 0x99);
                        v.image(f(i.l) + 1., f(i.t) + 1., f(i.w()) - 2., f(i.h()) - 2., RADIUS - 1., &fr.pixels, fr.width, fr.height);
                    }
                    None => v.fill_alpha(f(i.l), f(i.t), f(i.w()), f(i.h()), RADIUS, OVERLAY_BASE, PANEL_ALPHA),
                }
                v.fill_alpha(f(p.l), f(p.t), f(p.w()), f(p.h()), PILL_H as f32 / 2., OVERLAY_BASE, PANEL_ALPHA);
            }
            scaled(dc, dpi, || label(dc, &text, g.pill, FONT, 600, OVERLAY_TEXT, 1));
        });
        // a layered window shows nothing until its first UpdateLayeredWindow
        if drawn && !self.visible {
            self.visible = true;
            unsafe {
                ShowWindow(self.window, 8);
            }
        }
    }
    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.painted = None;
            unsafe {
                ShowWindow(self.window, 0);
            }
        }
    }
    #[cfg(test)]
    pub fn image_size(&self) -> Option<(usize, usize)> {
        self.shown.as_ref().map(|f| (f.width, f.height))
    }
    /// Forgets the last image (another file opened).
    pub fn forget(&mut self) {
        self.shown = None;
        self.hide();
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_are_a_200th_of_the_length_and_at_least_a_second() {
        assert_eq!(bucket(400., 0.), (0, 1.));
        assert_eq!(bucket(400., 3.9), (1, 3.));
        // the end belongs to the last bucket, and its picture comes from just before the end
        assert_eq!(bucket(400., 400.), (199, 399.));
        assert_eq!(bucket(0.5, 0.5), (0, 0.25));
        // short videos: one-second buckets
        assert_eq!(bucket(8., 6.2), (6, 6.5));
        assert_eq!(bucket(8., -1.), (0, 0.5));
        assert_eq!(bucket(8., 99.), (7, 7.5));
    }

    #[test]
    fn popup_keeps_aspect_and_stays_inside() {
        for dpi in [96, 144] {
            let px = |n: i32| (n * dpi + 48) / 96;
            let client = rect(0, 0, px(960), px(540));
            let bar_top = px(464);
            // 16:9 at 160 wide, centred on the pointer, 8 above the bar
            let g = geometry(client, dpi, bar_top, px(480), Some((320, 180)), 40);
            assert_eq!((g.image.w(), g.image.h()), (160, 90));
            assert_eq!(g.pill.t, 94);
            assert_eq!(g.pill.h(), 22);
            assert_eq!(g.window.b, bar_top - px(8));
            assert_eq!(g.window.w(), px(160));
            assert!((g.window.l + g.window.r) / 2 - px(480) <= 1);
            // tall frames get narrower, not taller than 120
            let g = geometry(client, dpi, bar_top, px(480), Some((180, 320)), 40);
            assert_eq!(g.image.h(), 120);
            assert_eq!(g.image.w(), 67);
            assert_eq!(g.pill.w(), 56, "the pill is wider than the image and sets the width");
            assert_eq!(g.window.w(), px(67).max(px(56)));
            // no frame yet: a 16:9 placeholder
            let g = geometry(client, dpi, bar_top, px(480), None, 40);
            assert_eq!((g.image.w(), g.image.h()), (160, 90));
            // the pointer near either edge: the popup stays 12 inside
            assert_eq!(geometry(client, dpi, bar_top, 0, None, 40).window.l, px(12));
            assert_eq!(geometry(client, dpi, bar_top, client.r, None, 40).window.r, client.r - px(12));
        }
    }

    #[test]
    fn worker_decodes_different_frames_and_caches_per_file() {
        let dir = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap());
        let dll = std::env::current_exe().unwrap().with_file_name("libmpv-2.dll");
        let file = dir.join("silent.mp4");
        let mut t = Thumbs::new(dll, 0);
        let wait = |t: &mut Thumbs, time: f64| {
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                t.collect();
                if let Some(f) = t.frame_at(&file, 8., time) {
                    return f;
                }
                assert!(Instant::now() < until, "no frame for {time}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let early = wait(&mut t, 1.2);
        assert_eq!((early.width, early.height), (320, 180), "scaled to fit 320x240");
        let late = wait(&mut t, 6.7);
        assert_ne!(early.pixels, late.pixels, "a different time gives a different picture");
        // cached: the same bucket answers at once
        assert!(Arc::ptr_eq(&t.frame_at(&file, 8., 1.9).unwrap(), &early));
        // another file empties the cache
        assert!(t.frame_at(&dir.join("영상.mp4"), 8., 1.2).is_none());
        let other = wait_other(&mut t, &dir.join("영상.mp4"));
        assert_eq!(other.width, 320);
    }
    fn wait_other(t: &mut Thumbs, file: &Path) -> Arc<Frame> {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            t.collect();
            if let Some(f) = t.frame_at(file, 8., 1.2) {
                return f;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
#[cfg(test)]
mod lifecycle {
    use super::*;
    fn dll() -> PathBuf {
        std::env::current_exe().unwrap().with_file_name("libmpv-2.dll")
    }
    fn settle(t: &mut Thumbs, file: &Path, time: f64, done: impl Fn(&mut Thumbs, Option<Arc<Frame>>) -> bool) {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            t.collect();
            let f = t.frame_at(file, 8., time);
            if done(t, f) {
                return;
            }
            assert!(Instant::now() < until, "worker did not settle");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn close_forgets_the_file_and_it_stays_renamable() {
        let src = PathBuf::from(std::env::var_os("BODLE_TEST_MEDIA").unwrap()).join("silent.mp4");
        let dir = std::env::temp_dir().join(format!("bodle-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.mp4");
        std::fs::copy(&src, &file).unwrap();
        let mut t = Thumbs::new(dll(), 0);
        settle(&mut t, &file, 2., |_, f| f.is_some());
        t.close();
        assert!(t.cache.is_empty() && t.file.is_none());
        // mpv opens with delete sharing, so renaming works even while open; the close still frees
        // the handle and memory, and the file stays renamable afterwards
        let renamed = dir.join("b.mp4");
        let until = Instant::now() + Duration::from_secs(5);
        while std::fs::rename(&file, &renamed).is_err() {
            assert!(Instant::now() < until, "the file could not be renamed");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(t);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_file_that_will_not_open_is_not_asked_again() {
        let dir = std::env::temp_dir().join(format!("bodle-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("broken.mp4");
        std::fs::write(&file, b"not a video at all").unwrap();
        let mut t = Thumbs::new(dll(), 0);
        settle(&mut t, &file, 2., |t, _| t.broken);
        assert!(t.frame_at(&file, 8., 5.).is_none());
        assert_eq!(t.sent, None, "no request goes out for a broken file");
        drop(t);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
