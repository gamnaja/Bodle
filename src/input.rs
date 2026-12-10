use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    TogglePause,
    Seek(f64),
    Volume(f64),
    ToggleMute,
    Speed(i32),
    SpeedReset,
    Screenshot,
    Next,
    Prev,
    ToggleList,
    ToggleFullscreen,
    ExitFullscreen,
    Open,
    SyncSub(i32),
    SyncAudio(i32),
    DeleteSelected,
    /// menu, fold buttons, art double-click only; no key
    ToggleShape,
}

#[derive(Clone, Copy, Default)]
pub struct KeyContext {
    pub fullscreen: bool,
    pub audio: bool,
    pub list_open: bool,
}

pub fn key_command(
    vk: usize,
    alt: bool,
    ctrl: bool,
    repeat: bool,
    cx: KeyContext,
) -> Option<Command> {
    use Command::*;
    match vk {
        13 if !repeat && !cx.audio => Some(ToggleFullscreen),
        27 if cx.fullscreen => Some(ExitFullscreen),
        32 => Some(TogglePause),
        37 => Some(Seek(-5.0)),
        39 => Some(Seek(5.0)),
        38 => Some(Volume(5.0)),
        40 => Some(Volume(-5.0)),
        0xBC | 0xBE | 0xBF => {
            let d = match vk {
                0xBC => -1,
                0xBE => 1,
                _ => 0,
            };
            Some(if alt { SyncAudio(d) } else { SyncSub(d) })
        }
        0x4F if ctrl => Some(Open),
        0x21 if !repeat => Some(Prev),
        0x22 if !repeat => Some(Next),
        0xDB => Some(Speed(-1)),
        0xDD => Some(Speed(1)),
        0xDC => Some(SpeedReset),
        0x4D if !repeat => Some(ToggleMute),
        0x4C => Some(ToggleList),
        0x7B if !repeat && !cx.audio => Some(Screenshot),
        0x2E if cx.list_open => Some(DeleteSelected),
        _ => None,
    }
}

pub fn step_speed(current: f64, dir: i32) -> f64 {
    let stepped = current + 0.25 * dir as f64;
    ((stepped * 4.0).round() / 4.0).clamp(0.25, 3.0)
}

pub fn speed_label(s: f64) -> String {
    crate::strings::speed(&s.to_string())
}

pub fn screenshot_name(
    dir: &Path,
    media: &Path,
    t: f64,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let stem = media
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let secs = t.max(0.0) as u64;
    let base = format!(
        "{}_{:02}-{:02}-{:02}",
        stem,
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    );
    let mut path = dir.join(format!("{base}.png"));
    let mut n = 2;
    while exists(&path) {
        path = dir.join(format!("{base} ({n}).png"));
        n += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn k(vk: usize, alt: bool, ctrl: bool, repeat: bool, cx: KeyContext) -> Option<Command> {
        key_command(vk, alt, ctrl, repeat, cx)
    }

    #[test]
    fn key_table() {
        use Command::*;
        let n = KeyContext::default();
        let fs = KeyContext { fullscreen: true, ..n };
        let au = KeyContext { audio: true, ..n };
        let lo = KeyContext { list_open: true, ..n };
        assert_eq!(k(13, false, false, false, n), Some(ToggleFullscreen));
        assert_eq!(k(13, false, false, true, n), None);
        assert_eq!(k(13, false, false, false, au), None);
        assert_eq!(k(27, false, false, false, fs), Some(ExitFullscreen));
        assert_eq!(k(27, false, false, false, n), None);
        assert_eq!(k(32, false, false, false, n), Some(TogglePause));
        assert_eq!(k(37, false, false, false, n), Some(Seek(-5.0)));
        assert_eq!(k(39, false, false, false, n), Some(Seek(5.0)));
        assert_eq!(k(38, false, false, false, n), Some(Volume(5.0)));
        assert_eq!(k(40, false, false, false, n), Some(Volume(-5.0)));
        assert_eq!(k(0xBC, false, false, false, n), Some(SyncSub(-1)));
        assert_eq!(k(0xBE, false, false, false, n), Some(SyncSub(1)));
        assert_eq!(k(0xBF, false, false, false, n), Some(SyncSub(0)));
        assert_eq!(k(0xBC, true, false, false, n), Some(SyncAudio(-1)));
        assert_eq!(k(0xBE, true, false, false, n), Some(SyncAudio(1)));
        assert_eq!(k(0xBF, true, false, false, n), Some(SyncAudio(0)));
        assert_eq!(k(0x4F, false, true, false, n), Some(Open));
        assert_eq!(k(0x4F, false, false, false, n), None);
        assert_eq!(k(0x21, false, false, false, n), Some(Prev));
        assert_eq!(k(0x22, false, false, false, n), Some(Next));
        assert_eq!(k(0xDB, false, false, false, n), Some(Speed(-1)));
        assert_eq!(k(0xDD, false, false, false, n), Some(Speed(1)));
        assert_eq!(k(0xDC, false, false, false, n), Some(SpeedReset));
        assert_eq!(k(0x4D, false, false, false, n), Some(ToggleMute));
        assert_eq!(k(0x4C, false, false, false, n), Some(ToggleList));
        assert_eq!(k(0x7B, false, false, false, n), Some(Screenshot));
        assert_eq!(k(0x7B, false, false, false, au), None);
        assert_eq!(k(0x2E, false, false, false, lo), Some(DeleteSelected));
        assert_eq!(k(0x2E, false, false, false, n), None);
        for vk in [0x21, 0x22, 0x4D, 0x7B] {
            assert_eq!(k(vk, false, false, true, n), None);
        }
        assert_eq!(k(0x41, false, false, false, n), None);
    }

    #[test]
    fn speed_steps() {
        assert_eq!(step_speed(1.0, 1), 1.25);
        assert_eq!(step_speed(3.0, 1), 3.0);
        assert_eq!(step_speed(0.25, -1), 0.25);
        assert_eq!(step_speed(1.1, 1), 1.25);
    }

    #[test]
    fn speed_labels() {
        assert_eq!(speed_label(1.5), "1.5배");
        assert_eq!(speed_label(1.0), "1배");
        assert_eq!(speed_label(0.25), "0.25배");
        assert_eq!(speed_label(2.0), "2배");
    }

    #[test]
    fn screenshot_names() {
        let d = Path::new("shots");
        let m = Path::new("x/영상.mp4");
        assert_eq!(
            screenshot_name(d, m, 754.4, |_| false),
            d.join("영상_00-12-34.png")
        );
        let calls = Cell::new(0);
        let p = screenshot_name(d, m, 754.4, |_| {
            calls.set(calls.get() + 1);
            calls.get() == 1
        });
        assert_eq!(p, d.join("영상_00-12-34 (2).png"));
        let calls = Cell::new(0);
        let p = screenshot_name(d, m, 3725.0, |_| {
            calls.set(calls.get() + 1);
            calls.get() <= 2
        });
        assert_eq!(p, d.join("영상_01-02-05 (3).png"));
    }
}
