//! The right-click / More menu: rows are plain data so the order and states can be tested.
//! Row meaning: `(id, label, checked)`. Id 0 is a separator. `win::SUBMENU` opens a submenu
//! titled by the label, `win::SUBMENU_END` closes it, and an id carrying `win::DISABLED` is greyed.
use crate::{input::speed_label, strings, win::*};

pub const OPEN: u32 = 201;
pub const NEXT: u32 = 202;
pub const PREV: u32 = 203;
pub const SHOT: u32 = 204;
pub const MUTE: u32 = 205;
pub const FULLSCREEN: u32 = 206;
pub const LIST: u32 = 207;
pub const DEFAULT_APP: u32 = 208;
pub const SHAPE: u32 = 209;
/// The six speed rows are `SPEED_BASE..SPEED_BASE + 6`.
pub const SPEED_BASE: u32 = 210;
pub const SPEEDS: [f64; 6] = [0.5, 0.75, 1., 1.25, 1.5, 2.];
pub const LANG_AUTO: u32 = 220;
pub const LANG_KO: u32 = 221;
pub const LANG_EN: u32 = 222;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuContext {
    /// music screen: the compact/larger row replaces full screen and the screenshot row goes away
    pub audio: bool,
    /// the music window is currently the small strip, so the row offers the larger view
    pub small: bool,
    pub speed: f64,
    pub has_next: bool,
    pub has_prev: bool,
    pub muted: bool,
    pub fullscreen: bool,
    /// the language setting: `"auto"`, `"ko"` or `"en"`
    pub language: &'static str,
}

/// The speed rows alone; the speed chip pops these up directly and the context menu nests them.
pub fn speed_items(current: f64) -> Vec<(u32, String, bool)> {
    SPEEDS
        .iter()
        .enumerate()
        .map(|(i, &s)| (SPEED_BASE + i as u32, speed_label(s), (current - s).abs() < 1e-9))
        .collect()
}

pub fn speed_for(id: u32) -> Option<f64> {
    id.checked_sub(SPEED_BASE).and_then(|i| SPEEDS.get(i as usize)).copied()
}

/// The language setting a language row stands for.
pub fn language_for(id: u32) -> Option<&'static str> {
    match id {
        LANG_AUTO => Some("auto"),
        LANG_KO => Some("ko"),
        LANG_EN => Some("en"),
        _ => None,
    }
}

pub fn context_items(cx: MenuContext) -> Vec<(u32, String, bool)> {
    let row = |id, label: &str, on| (id, label.to_string(), on);
    let step = |id: u32, enabled: bool| if enabled { id } else { id | DISABLED };
    let mut items = vec![
        row(OPEN, strings::menu_open(), false),
        row(step(NEXT, cx.has_next), strings::menu_next(), false),
        row(step(PREV, cx.has_prev), strings::menu_prev(), false),
        row(0, "", false),
        row(SUBMENU, strings::menu_speed(), false),
    ];
    items.extend(speed_items(cx.speed));
    items.push(row(SUBMENU_END, "", false));
    if !cx.audio {
        items.push(row(SHOT, strings::menu_screenshot(), false));
    }
    items.push(row(MUTE, strings::menu_mute(), cx.muted));
    items.push(if cx.audio {
        row(SHAPE, if cx.small { strings::menu_larger() } else { strings::menu_smaller() }, false)
    } else {
        row(FULLSCREEN, strings::menu_fullscreen(), cx.fullscreen)
    });
    items.extend([
        row(LIST, strings::menu_playlist(), false),
        row(0, "", false),
        row(DEFAULT_APP, strings::menu_default_app(), false),
        row(SUBMENU, strings::menu_language(), false),
        row(LANG_AUTO, strings::lang_auto(), cx.language == "auto"),
        row(LANG_KO, strings::lang_korean(), cx.language == "ko"),
        row(LANG_EN, strings::lang_english(), cx.language == "en"),
        row(SUBMENU_END, "", false),
    ]);
    items
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> H;
    fn GetProcAddress(module: H, name: *const std::ffi::c_char) -> *const std::ffi::c_void;
}
/// Keeps the native menus light (줍줍's look) even when Windows runs in dark mode, through the
/// undocumented uxtheme switches: ordinal 135 is SetPreferredAppMode (3 = ForceLight) and 136 is
/// FlushMenuThemes. Any failure leaves the default menus.
pub fn force_light() {
    unsafe {
        let module = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if module == 0 {
            return;
        }
        let ordinal = |n: usize| GetProcAddress(module, n as *const std::ffi::c_char);
        let (mode, flush) = (ordinal(135), ordinal(136));
        if mode.is_null() || flush.is_null() {
            return;
        }
        std::mem::transmute::<*const std::ffi::c_void, extern "system" fn(i32) -> i32>(mode)(3);
        std::mem::transmute::<*const std::ffi::c_void, extern "system" fn()>(flush)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cx() -> MenuContext {
        MenuContext {
            audio: false,
            small: false,
            speed: 1.,
            has_next: true,
            has_prev: true,
            muted: false,
            fullscreen: false,
            language: "auto",
        }
    }
    /// The Korean labels, restored to the previous language when the guard drops.
    fn ko() -> strings::Keep {
        let k = strings::Keep::new();
        strings::set_language("ko");
        k
    }
    /// One line per row: `-` separator, `>` submenu start, `<` submenu end, `+` checked, `x` disabled.
    fn rows(items: &[(u32, String, bool)]) -> Vec<String> {
        items
            .iter()
            .map(|(id, label, on)| match *id {
                0 => "-".into(),
                SUBMENU => format!("> {label}"),
                SUBMENU_END => "<".into(),
                id if id & DISABLED != 0 => format!("x {label}"),
                _ if *on => format!("+ {label}"),
                _ => label.clone(),
            })
            .collect()
    }
    #[test]
    fn menu_rows_video() {
        let _k = ko();
        assert_eq!(
            rows(&context_items(cx())),
            [
                "파일 열기…    Ctrl+O", "다음 파일    PgDn", "이전 파일    PgUp", "-",
                "> 재생 속도", "0.5배", "0.75배", "+ 1배", "1.25배", "1.5배", "2배", "<",
                "스크린샷 저장    F12", "음소거    M", "전체화면    Enter", "재생목록    L", "-",
                "기본 앱 설정…", "> 언어 (Language)", "+ 자동 (Windows 언어)", "한국어", "English", "<",
            ]
        );
    }
    #[test]
    fn menu_in_english_has_no_hangul() {
        let _k = strings::Keep::new();
        strings::set_language("en");
        for c in [cx(), MenuContext { audio: true, ..cx() }, MenuContext { audio: true, small: true, ..cx() }] {
            let r = rows(&context_items(c));
            assert!(r.iter().all(|s| !strings::has_hangul(s)), "{r:?}");
        }
        let r = rows(&context_items(MenuContext { language: "en", ..cx() }));
        assert_eq!(&r[r.len() - 5..], ["> Language", "Automatic (Windows language)", "Korean", "+ English", "<"]);
        assert_eq!(r[0], "Open file…    Ctrl+O");
        assert_eq!(r[7], "+ 1×");
    }
    #[test]
    fn language_rows_map_to_settings() {
        assert_eq!(language_for(LANG_AUTO), Some("auto"));
        assert_eq!(language_for(LANG_KO), Some("ko"));
        assert_eq!(language_for(LANG_EN), Some("en"));
        assert_eq!(language_for(OPEN), None);
        // the language ids never collide with the speed rows
        assert!(speed_for(LANG_AUTO).is_none() && speed_for(LANG_EN).is_none());
    }
    #[test]
    fn menu_rows_audio() {
        let _k = ko();
        let audio = MenuContext { audio: true, ..cx() };
        let r = rows(&context_items(audio));
        assert_eq!(r[12], "음소거    M");
        assert_eq!(r[13], "작게 보기");
        assert!(!r.iter().any(|s| s.contains("전체화면") || s.contains("스크린샷")));
        assert_eq!(r.len(), 22);
        let big = rows(&context_items(MenuContext { small: true, ..audio }));
        assert_eq!(big[13], "크게 보기");
    }
    #[test]
    fn speed_submenu_checks_current() {
        let _k = ko();
        let items = context_items(MenuContext { speed: 1.5, ..cx() });
        let start = items.iter().position(|r| r.0 == SUBMENU).unwrap();
        let end = items.iter().position(|r| r.0 == SUBMENU_END).unwrap();
        let checked: Vec<_> = items[start + 1..end].iter().filter(|r| r.2).map(|r| r.1.as_str()).collect();
        assert_eq!(checked, ["1.5배"]);
        assert_eq!(items[start + 1..end].len(), 6);
        // the chip's popup carries the same rows and maps ids back to speeds
        assert_eq!(speed_items(1.5), items[start + 1..end]);
        assert_eq!(speed_for(SPEED_BASE + 4), Some(1.5));
        assert_eq!(speed_for(OPEN), None);
        // an off-grid speed (the [ ] keys step by 0.25 up to 3) checks nothing
        assert!(speed_items(1.75).iter().all(|r| !r.2));
    }
    #[test]
    fn next_prev_disabled_without_neighbours() {
        let _k = ko();
        let items = context_items(MenuContext { has_next: false, has_prev: true, ..cx() });
        let r = rows(&items);
        assert_eq!(r[1], "x 다음 파일    PgDn");
        assert_eq!(r[2], "이전 파일    PgUp");
        // the flag rides on the id and is stripped to recover the command
        assert_eq!(items[1].0 & !DISABLED, NEXT);
        let items = context_items(MenuContext { has_next: true, has_prev: false, ..cx() });
        assert_eq!(rows(&items)[2], "x 이전 파일    PgUp");
        assert_eq!(items[2].0 & !DISABLED, PREV);
    }
    #[test]
    fn mute_and_fullscreen_are_checked_when_on() {
        let _k = ko();
        let r = rows(&context_items(MenuContext { muted: true, fullscreen: true, ..cx() }));
        assert!(r.contains(&"+ 음소거    M".to_string()));
        assert!(r.contains(&"+ 전체화면    Enter".to_string()));
    }
    #[test]
    fn popup_text_escapes_and_aligns_shortcuts() {
        assert_eq!(popup_text("파일 열기…    Ctrl+O"), "파일 열기…\tCtrl+O");
        assert_eq!(popup_text("A & B"), "A && B");
    }
}
