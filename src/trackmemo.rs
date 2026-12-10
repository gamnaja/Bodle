//! Per-video memory of the subtitle and audio the user picked, so a resumed video comes back as it
//! was left. Kept beside mpv's resume position and written and dropped at the same moments.
use crate::mpv::Track;
use std::path::{Path, PathBuf};

/// Lines kept in `tracks.txt`; the oldest goes first.
pub const MAX_ENTRIES: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// The video had no track of this kind: leave the automatic pick alone (a subtitle file put
    /// beside it later still shows).
    Auto,
    Off,
    External(PathBuf),
    Embedded { id: String, lang: String, title: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Memo {
    pub sub: Choice,
    pub audio: Choice,
    pub sub_visible: bool,
    pub sub_delay: f64,
    pub audio_delay: f64,
}

/// What to do on load to bring a remembered choice back.
#[derive(Debug, PartialEq)]
pub enum Restore {
    Select(String),
    Add(PathBuf),
    Off,
    /// Nothing matches: keep the automatic pick.
    Keep,
}

/// The choice the player shows now for `kind` ("sub" or "audio").
pub fn capture(tracks: &[Track], kind: &str) -> Choice {
    match tracks.iter().find(|t| t.kind == kind && t.selected) {
        None if tracks.iter().any(|t| t.kind == kind) => Choice::Off,
        None => Choice::Auto,
        Some(t) if t.external && !t.file.is_empty() => Choice::External(PathBuf::from(&t.file)),
        Some(t) => Choice::Embedded { id: t.id.clone(), lang: t.lang.clone(), title: t.title.clone() },
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// How to reselect `choice` among the tracks of the file just loaded.
pub fn resolve(choice: &Choice, tracks: &[Track], kind: &str, exists: impl Fn(&Path) -> bool) -> Restore {
    let of_kind = || tracks.iter().filter(|t| t.kind == kind);
    match choice {
        Choice::Auto => Restore::Keep,
        Choice::Off => Restore::Off,
        Choice::External(path) => {
            if let Some(t) = of_kind().find(|t| t.external && same_file(Path::new(&t.file), path)) {
                Restore::Select(t.id.clone())
            } else if exists(path) {
                Restore::Add(path.clone())
            } else {
                Restore::Keep
            }
        }
        Choice::Embedded { id, lang, title } => {
            let embedded = || of_kind().filter(|t| !t.external);
            embedded()
                .find(|t| &t.id == id && &t.lang == lang && &t.title == title)
                .or_else(|| embedded().find(|t| &t.lang == lang && &t.title == title))
                .map_or(Restore::Keep, |t| Restore::Select(t.id.clone()))
        }
    }
}

fn encode(c: &Choice) -> String {
    match c {
        Choice::Auto => "auto".into(),
        Choice::Off => "off".into(),
        Choice::External(p) => format!("ext:{}", p.display()),
        // the title goes last: it may hold ':'
        Choice::Embedded { id, lang, title } => format!("emb:{id}:{lang}:{title}"),
    }
}
fn decode(s: &str) -> Option<Choice> {
    match s {
        "auto" => return Some(Choice::Auto),
        "off" => return Some(Choice::Off),
        _ => {}
    }
    if let Some(p) = s.strip_prefix("ext:") {
        return (!p.is_empty()).then(|| Choice::External(PathBuf::from(p)));
    }
    let mut parts = s.strip_prefix("emb:")?.splitn(3, ':');
    let (id, lang, title) = (parts.next()?, parts.next()?, parts.next()?);
    Some(Choice::Embedded { id: id.into(), lang: lang.into(), title: title.into() })
}

#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    /// oldest first
    entries: Vec<(PathBuf, Memo)>,
}

impl Store {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut s = Store { path, entries: Vec::new() };
        let Some(text) = s.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return s;
        };
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let [file, sub, audio, visible, sub_delay, audio_delay] = f[..] else {
                continue;
            };
            let number = |v: &str| v.parse::<f64>().ok().filter(|x| x.is_finite());
            let (Some(sub), Some(audio), Some(sub_delay), Some(audio_delay)) =
                (decode(sub), decode(audio), number(sub_delay), number(audio_delay))
            else {
                continue;
            };
            if file.is_empty() {
                continue;
            }
            let memo = Memo { sub, audio, sub_visible: visible != "0", sub_delay, audio_delay };
            s.put(Path::new(file), memo);
        }
        s
    }
    pub fn get(&self, file: &Path) -> Option<&Memo> {
        self.entries.iter().find(|(p, _)| same_file(p, file)).map(|(_, m)| m)
    }
    /// Records `memo` for `file` as the newest entry.
    pub fn put(&mut self, file: &Path, memo: Memo) {
        self.remove(file);
        self.entries.push((file.to_path_buf(), memo));
        if self.entries.len() > MAX_ENTRIES {
            self.entries.drain(..self.entries.len() - MAX_ENTRIES);
        }
    }
    pub fn remove(&mut self, file: &Path) {
        self.entries.retain(|(p, _)| !same_file(p, file));
    }
    pub fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let mut text = String::new();
        for (file, m) in &self.entries {
            let line = [
                file.display().to_string(),
                encode(&m.sub),
                encode(&m.audio),
                if m.sub_visible { "1" } else { "0" }.into(),
                m.sub_delay.to_string(),
                m.audio_delay.to_string(),
            ];
            // a tab or newline in any field would break the line apart
            if line.iter().any(|f| f.contains(['\t', '\n', '\r'])) {
                continue;
            }
            text.push_str(&line.join("\t"));
            text.push('\n');
        }
        let _ = std::fs::write(path, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(id: &str, kind: &str, lang: &str, title: &str, file: &str, selected: bool) -> Track {
        Track {
            id: id.into(),
            kind: kind.into(),
            lang: lang.into(),
            title: title.into(),
            file: file.into(),
            external: !file.is_empty(),
            selected,
            default: false,
            albumart: false,
        }
    }
    fn emb(id: &str, lang: &str, title: &str) -> Choice {
        Choice::Embedded { id: id.into(), lang: lang.into(), title: title.into() }
    }

    #[test]
    fn capture_reads_the_selected_track() {
        let ts = [
            track("1", "sub", "kor", "", "", false),
            track("2", "sub", "", "", r"C:\v\a.srt", true),
            track("1", "audio", "jpn", "원어", "", true),
        ];
        assert_eq!(capture(&ts, "sub"), Choice::External(r"C:\v\a.srt".into()));
        assert_eq!(capture(&ts, "audio"), emb("1", "jpn", "원어"));
        assert_eq!(capture(&ts[..1], "sub"), Choice::Off, "subtitles there, none picked");
        assert_eq!(capture(&ts[2..], "sub"), Choice::Auto, "no subtitles at all");
        assert_eq!(resolve(&Choice::Auto, &ts, "sub", |_| true), Restore::Keep);
    }

    #[test]
    fn resolve_matches_external_then_embedded_then_keeps() {
        let ts = [
            track("1", "sub", "kor", "자막", "", false),
            track("2", "sub", "eng", "Full", "", false),
            track("3", "sub", "", "", r"C:\V\A.SRT", false),
        ];
        let never = |_: &Path| false;
        // an external file already loaded is reselected, case aside
        assert_eq!(resolve(&Choice::External(r"c:\v\a.srt".into()), &ts, "sub", never), Restore::Select("3".into()));
        // one not loaded is added back while it still exists, else left alone
        let b = PathBuf::from(r"C:\v\b.srt");
        assert_eq!(resolve(&Choice::External(b.clone()), &ts, "sub", |p| p == b), Restore::Add(b.clone()));
        assert_eq!(resolve(&Choice::External(b), &ts, "sub", never), Restore::Keep);
        // embedded: id+lang+title, then lang+title when ids moved
        assert_eq!(resolve(&emb("2", "eng", "Full"), &ts, "sub", never), Restore::Select("2".into()));
        assert_eq!(resolve(&emb("7", "kor", "자막"), &ts, "sub", never), Restore::Select("1".into()));
        assert_eq!(resolve(&emb("1", "jpn", "x"), &ts, "sub", never), Restore::Keep);
        // never across kinds
        assert_eq!(resolve(&emb("1", "kor", "자막"), &ts, "audio", never), Restore::Keep);
        assert_eq!(resolve(&Choice::Off, &ts, "sub", never), Restore::Off);
    }

    #[test]
    fn store_round_trips_caps_and_forgets() {
        let dir = std::env::temp_dir().join(format!("bodle-memo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tracks.txt");
        let memo = Memo {
            sub: emb("2", "kor", "제목: 부제"),
            audio: Choice::External(r"C:\영상\음성 1.m4a".into()),
            sub_visible: false,
            sub_delay: -1.5,
            audio_delay: 0.3,
        };
        let mut s = Store::load(Some(path.clone()));
        s.put(Path::new(r"C:\영상\1화.mkv"), memo.clone());
        s.put(Path::new(r"C:\영상\2화.mkv"), Memo { sub: Choice::Off, audio: Choice::Auto, ..memo.clone() });
        s.save();
        let back = Store::load(Some(path.clone()));
        assert_eq!(back.get(Path::new(r"c:\영상\1화.MKV")), Some(&memo));
        let second = back.get(Path::new(r"C:\영상\2화.mkv")).unwrap();
        assert_eq!((&second.sub, &second.audio), (&Choice::Off, &Choice::Auto));
        // broken lines are skipped
        std::fs::write(&path, "junk\nC:\\x.mp4\toff\toff\t1\tnan\t0\n").unwrap();
        assert!(Store::load(Some(path.clone())).entries.is_empty());
        // the newest MAX_ENTRIES stay; a re-put moves to the end
        let mut s = Store::load(None);
        for i in 0..MAX_ENTRIES + 3 {
            s.put(Path::new(&format!(r"C:\{i}.mp4")), memo.clone());
        }
        assert_eq!(s.entries.len(), MAX_ENTRIES);
        assert!(s.get(Path::new(r"C:\0.mp4")).is_none() && s.get(Path::new(r"C:\3.mp4")).is_some());
        s.remove(Path::new(r"C:\3.mp4"));
        assert!(s.get(Path::new(r"C:\3.mp4")).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
