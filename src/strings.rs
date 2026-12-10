//! Every on-screen text, in Korean (해요체) and English. Call sites never hold Hangul.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lang {
    Ko,
    En,
}
static LANG: AtomicU8 = AtomicU8::new(0);

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}
fn windows_is_korean() -> bool {
    // LANG_KOREAN is the primary language id 0x12
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x12 }
}
/// The stored setting as one of `"auto"`, `"ko"`, `"en"`; anything else is `"auto"`.
pub fn normalize(setting: &str) -> &'static str {
    match setting {
        "ko" => "ko",
        "en" => "en",
        _ => "auto",
    }
}
/// `"ko"`, `"en"`, or anything else for the Windows display language (Korean iff Windows is).
pub fn set_language(setting: &str) {
    let en = match normalize(setting) {
        "ko" => false,
        "en" => true,
        _ => !windows_is_korean(),
    };
    LANG.store(en as u8, Ordering::Relaxed);
}
pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Ko
    }
}
pub fn tr(ko: &'static str, en: &'static str) -> &'static str {
    match lang() {
        Lang::Ko => ko,
        Lang::En => en,
    }
}
fn en() -> bool {
    lang() == Lang::En
}

// --- the app ---
pub fn app_name() -> &'static str {
    tr("보들", "Bodle")
}
pub fn app_description() -> &'static str {
    tr("동영상과 음악을 보고 듣는 플레이어", "A player for videos and music")
}
pub fn video_type() -> &'static str {
    tr("보들 동영상", "Bodle video")
}
pub fn audio_type() -> &'static str {
    tr("보들 오디오", "Bodle audio")
}
pub fn window_title(file: &str) -> String {
    format!("{file} · {}", app_name())
}

// --- the empty screen ---
pub fn drop_hint() -> &'static str {
    tr("동영상이나 음악 파일을 끌어다 놓아 주세요", "Drop a video or music file here")
}
pub fn open_file_button() -> &'static str {
    tr("파일 열기", "Open file")
}

// --- feedback toasts ---
pub fn cannot_open(path: &str) -> String {
    if en() {
        format!("Can't open the file. {path}")
    } else {
        format!("파일을 열 수 없어요. {path}")
    }
}
pub fn nothing_to_play() -> &'static str {
    tr("재생할 파일이 없어요", "Nothing to play")
}
pub fn file_not_found() -> &'static str {
    tr("파일을 찾을 수 없어요", "File not found")
}
pub fn added(n: usize) -> String {
    match (en(), n) {
        (true, 1) => "Added 1 file".into(),
        (true, n) => format!("Added {n} files"),
        (false, n) => format!("{n}개를 추가했어요"),
    }
}
pub fn volume(percent: f64) -> String {
    format!("{} {percent:.0}%", tr("음량", "Volume"))
}
pub fn muted() -> &'static str {
    tr("음소거", "Muted")
}
pub fn unmuted() -> &'static str {
    tr("음소거 해제", "Sound on")
}
pub fn next() -> &'static str {
    tr("다음", "Next")
}
pub fn previous() -> &'static str {
    tr("이전", "Previous")
}
pub fn screenshot_saved() -> &'static str {
    tr("스크린샷을 저장했어요", "Screenshot saved")
}
pub fn screenshot_failed(e: &str) -> String {
    format!("{} · {e}", tr("스크린샷을 저장하지 못했어요", "Couldn't save the screenshot"))
}
pub fn sync_reset(audio: bool) -> &'static str {
    match audio {
        true => tr("음성 싱크를 초기화했어요", "Audio sync reset"),
        false => tr("자막 싱크를 초기화했어요", "Subtitle sync reset"),
    }
}
/// `seconds` is signed: below zero shows earlier.
pub fn sync_offset(audio: bool, seconds: f64) -> String {
    let s = seconds.abs();
    let earlier = seconds < 0.;
    if en() {
        let what = if audio { "Audio" } else { "Subtitles" };
        format!("{what} {s:.1}s {}", if earlier { "earlier" } else { "later" })
    } else {
        let what = if audio { "음성" } else { "자막" };
        format!("{what} {s:.1}초 {}", if earlier { "빠르게" } else { "느리게" })
    }
}
pub fn reread_done() -> &'static str {
    tr("한국어(CP949)로 다시 읽었어요", "Reloaded as Korean (CP949)")
}
pub fn pick_text_subtitle_first() -> &'static str {
    tr("외부 텍스트 자막을 먼저 선택해 주세요", "Choose an external text subtitle first")
}
pub fn default_app_failed(e: &str) -> String {
    format!("{} · {e}", tr("기본 앱으로 등록하지 못했어요", "Couldn't register as a default app"))
}
pub fn resume_from(time: &str) -> String {
    if en() {
        format!("Resuming from {time}")
    } else {
        format!("{time}부터 이어서 재생해요")
    }
}
pub fn skipped(file: &str) -> String {
    format!("{} · {file}", tr("재생할 수 없어서 건너뛰었어요", "Skipped a file that can't be played"))
}
pub fn cannot_play(e: &str) -> String {
    format!("{}\n{e}", tr("이 파일은 재생할 수 없어요.", "This file can't be played."))
}

// --- file dialogs (filters are `name\0patterns\0` pairs) ---
pub fn add_to_playlist() -> &'static str {
    tr("재생목록에 파일 추가", "Add files to the playlist")
}
pub fn media_files() -> &'static str {
    tr("동영상·음악 파일", "Video and music files")
}
pub fn all_files() -> &'static str {
    tr("모든 파일", "All files")
}
pub fn add_subtitles() -> &'static str {
    tr("자막 추가", "Add subtitles")
}
pub fn subtitle_files() -> &'static str {
    tr("자막 파일", "Subtitle files")
}
pub fn add_audio() -> &'static str {
    tr("외부 음성 추가", "Add an audio track")
}
pub fn audio_files() -> &'static str {
    tr("오디오 파일", "Audio files")
}
pub fn open_media() -> &'static str {
    tr("동영상 또는 음악 열기", "Open a video or music file")
}

// --- menus ---
pub fn menu_open() -> &'static str {
    tr("파일 열기…    Ctrl+O", "Open file…    Ctrl+O")
}
pub fn menu_next() -> &'static str {
    tr("다음 파일    PgDn", "Next file    PgDn")
}
pub fn menu_prev() -> &'static str {
    tr("이전 파일    PgUp", "Previous file    PgUp")
}
pub fn menu_speed() -> &'static str {
    tr("재생 속도", "Playback speed")
}
pub fn menu_screenshot() -> &'static str {
    tr("스크린샷 저장    F12", "Save screenshot    F12")
}
pub fn menu_mute() -> &'static str {
    tr("음소거    M", "Mute    M")
}
pub fn menu_larger() -> &'static str {
    tr("크게 보기", "Larger view")
}
pub fn menu_smaller() -> &'static str {
    tr("작게 보기", "Compact view")
}
pub fn menu_fullscreen() -> &'static str {
    tr("전체화면    Enter", "Full screen    Enter")
}
pub fn menu_playlist() -> &'static str {
    tr("재생목록    L", "Playlist    L")
}
pub fn menu_default_app() -> &'static str {
    tr("기본 앱 설정…", "Default app settings…")
}
pub fn menu_language() -> &'static str {
    tr("언어 (Language)", "Language")
}
pub fn lang_auto() -> &'static str {
    tr("자동 (Windows 언어)", "Automatic (Windows language)")
}
pub fn lang_korean() -> &'static str {
    tr("한국어", "Korean")
}
pub fn lang_english() -> &'static str {
    "English"
}
pub fn speed(x: &str) -> String {
    if en() {
        format!("{x}×")
    } else {
        format!("{x}배")
    }
}
/// The bar's short subtitle button.
pub fn subs_button() -> &'static str {
    tr("자막", "Subs")
}
pub fn not_responding() -> &'static str {
    tr(
        "보들이 응답하지 않아서 파일을 열지 못했어요",
        "Bodle isn't responding, so the file couldn't be opened",
    )
}
pub fn subtitles() -> &'static str {
    tr("자막", "Subtitles")
}
pub fn audio() -> &'static str {
    tr("음성", "Audio")
}
pub fn subtitles_off() -> &'static str {
    tr("자막 끄기", "Subtitles off")
}
pub fn folder_subtitles() -> &'static str {
    tr("이 폴더의 자막", "Subtitles in this folder")
}
pub fn folder_audio() -> &'static str {
    tr("이 폴더의 음성", "Audio in this folder")
}
pub fn more() -> &'static str {
    tr("더 보기…", "More…")
}
pub fn add_subtitle_file() -> &'static str {
    tr("자막 파일 추가…", "Add subtitle file…")
}
pub fn add_audio_file() -> &'static str {
    tr("음성 파일 추가…", "Add audio file…")
}
pub fn reread_korean() -> &'static str {
    tr("한국어(CP949)로 다시 읽기", "Reload as Korean (CP949)")
}
pub fn sync_earlier() -> &'static str {
    tr("싱크 앞당기기", "Sync earlier")
}
pub fn sync_later() -> &'static str {
    tr("싱크 늦추기", "Sync later")
}
pub fn sync_reset_row() -> &'static str {
    tr("싱크 초기화", "Reset sync")
}

// --- track labels ---
pub fn korean() -> &'static str {
    tr("한국어", "Korean")
}
pub fn english() -> &'static str {
    tr("영어", "English")
}
pub fn japanese() -> &'static str {
    tr("일본어", "Japanese")
}
pub fn track(id: &str) -> String {
    format!("{} {id}", tr("트랙", "Track"))
}
pub fn external_file() -> &'static str {
    tr("외부 파일", "External file")
}

// --- playlist ---
pub fn list_empty() -> &'static str {
    tr("목록이 비어 있어요", "The list is empty")
}
pub fn playlist() -> &'static str {
    tr("재생목록", "Playlist")
}
/// The count after the playlist title, leading separator included.
pub fn list_count(n: usize) -> String {
    if en() {
        format!(" · {n}")
    } else {
        format!(" · {n}개")
    }
}
pub fn add_files_or_drop() -> &'static str {
    tr("＋ 파일 추가 · 여기로 끌어다 놓기", "＋ Add files · or drop them here")
}
pub fn add_files() -> &'static str {
    tr("＋ 파일 추가", "＋ Add files")
}

// --- errors ---
pub fn engine_open_failed(detail: &str, code: &str) -> String {
    format!("{} {detail} ({code})", tr("재생 엔진을 열 수 없어요.", "Can't load the playback engine."))
}
pub fn engine_missing(name: &str) -> String {
    if en() {
        format!("The playback engine has no {name}.")
    } else {
        format!("재생 엔진에 {name}이(가) 없어요.")
    }
}
pub fn engine_init_failed() -> &'static str {
    tr("재생 엔진을 시작하지 못했어요", "Couldn't start the playback engine")
}
pub fn display_failed(status: i32) -> String {
    format!("{} (GDI+ {status})", tr("화면을 준비할 수 없어요.", "Can't prepare the display."))
}

// --- install ---
pub fn install_files_missing() -> &'static str {
    tr(
        "설치 파일이 모자라요. 압축을 푼 폴더에서 실행해 주세요.",
        "Some files are missing. Run it from the unzipped folder.",
    )
}
pub fn install_failed(code: u32) -> String {
    if en() {
        format!("Installation failed. (code {code})")
    } else {
        format!("설치하지 못했어요. (코드 {code})")
    }
}
pub fn setup_title() -> &'static str {
    tr("보들 설치", "Install Bodle")
}
pub fn install_location() -> &'static str {
    tr("설치 위치", "Install location")
}
pub fn change() -> &'static str {
    tr("변경…", "Change…")
}
pub fn desktop_shortcut() -> &'static str {
    tr("바탕 화면 바로가기 만들기", "Create a desktop shortcut")
}
pub fn start_menu_shortcut() -> &'static str {
    tr("시작 메뉴에 추가", "Add to the Start menu")
}
pub fn install_button() -> &'static str {
    tr("설치", "Install")
}
pub fn cancel() -> &'static str {
    tr("취소", "Cancel")
}
pub fn choose_folder() -> &'static str {
    tr("설치할 폴더 선택", "Choose the install folder")
}
pub fn delete_user_data() -> &'static str {
    tr("설정과 재생 기록도 지울까요?", "Also delete settings and playback history?")
}
pub fn installed_without_open_with() -> &'static str {
    tr(
        "보들을 설치했어요. '연결 프로그램' 목록에는 넣지 못했어요.",
        "Bodle is installed, but it couldn't be added to the Open with list.",
    )
}

#[cfg(test)]
pub fn has_hangul(s: &str) -> bool {
    s.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c) || ('\u{3131}'..='\u{318E}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Restores the language a test changed (tests share the process; they run one at a time).
    pub struct Keep(u8);
    impl Keep {
        pub fn new() -> Keep {
            Keep(LANG.load(Ordering::Relaxed))
        }
    }
    impl Drop for Keep {
        fn drop(&mut self) {
            LANG.store(self.0, Ordering::Relaxed);
        }
    }
    /// The (first, second) literal of every `tr("..", "..")` call in this file.
    fn pairs() -> Vec<(String, String)> {
        let src = include_str!("strings.rs");
        let body = &src[..src.find("#[cfg(test)]").unwrap()];
        // a string literal at the start of `s` (after blanks and one optional comma): (text, rest)
        fn lit(s: &str) -> Option<(String, &str)> {
            let s = s.trim_start();
            let s = s.strip_prefix(',').unwrap_or(s).trim_start();
            let s = s.strip_prefix('"')?;
            let end = s.find('"')?;
            Some((s[..end].to_string(), &s[end + 1..]))
        }
        let mut out = vec![];
        let mut rest = body;
        while let Some(i) = rest.find("tr(") {
            rest = &rest[i + 3..];
            if let Some((ko, after)) = lit(rest) {
                if let Some((en, after)) = lit(after) {
                    out.push((ko, en));
                    rest = after;
                }
            }
        }
        out
    }

    #[test]
    fn english_side_has_no_hangul() {
        let p = pairs();
        assert!(p.len() > 60, "found only {} tr pairs", p.len());
        let bad: Vec<_> = p.iter().filter(|(_, en)| has_hangul(en)).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn korean_side_is_polite() {
        // bare 반말 endings; "어." alone would also hit nouns (한국어, 플레이어), so the verbs are named
        let banned = ["할게", "해줘", "했어.", "모자라.", "거야", "줘.", "없어.", "있어.", "읽음.", "됨."];
        // a trailing "." is added so a bare ending at the end of a toast ("추가했어") is caught too,
        // while the polite "했어요." never contains "했어."
        let bad: Vec<_> = pairs()
            .into_iter()
            .map(|(ko, _)| ko)
            .filter(|ko| banned.iter().any(|b| format!("{ko}.").contains(b)))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
        let _k = Keep::new();
        set_language("ko");
        assert!(file_not_found().ends_with("어요"));
        assert!(install_files_missing().ends_with("요."));
    }

    #[test]
    fn set_language_modes() {
        let _k = Keep::new();
        set_language("ko");
        assert_eq!(app_name(), "보들");
        assert_eq!(lang(), Lang::Ko);
        set_language("en");
        assert_eq!(app_name(), "Bodle");
        assert_eq!(window_title("a.mp4"), "a.mp4 · Bodle");
        assert_eq!(speed("1.5"), "1.5×");
        // auto follows Windows, so it is one of the two
        set_language("auto");
        assert!(matches!(lang(), Lang::Ko | Lang::En));
        assert_eq!(normalize("fr"), "auto");
        assert_eq!(normalize("en"), "en");
    }

    #[test]
    fn formatted_texts_follow_language() {
        let _k = Keep::new();
        set_language("en");
        assert_eq!(added(1), "Added 1 file");
        assert_eq!(added(3), "Added 3 files");
        assert_eq!(sync_offset(true, -0.5), "Audio 0.5s earlier");
        assert_eq!(install_failed(4), "Installation failed. (code 4)");
        set_language("ko");
        assert_eq!(added(3), "3개를 추가했어요");
        assert_eq!(sync_offset(false, 1.0), "자막 1.0초 느리게");
        assert_eq!(volume(50.), "음량 50%");
    }
}
#[cfg(test)]
pub use tests::Keep;
