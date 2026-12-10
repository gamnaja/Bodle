pub const VIDEO: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "wmv", "m4v", "mpg", "mpeg", "ts", "m2ts", "mts", "flv",
    "3gp", "ogv", "vob", "asf",
];
pub const AUDIO: &[&str] = &[
    "mp3", "m4a", "flac", "wav", "aac", "ogg", "opus", "wma", "ac3", "eac3", "dts", "aif", "aiff",
    "alac", "mka", "ape",
];
pub const SUB: &[&str] = &[
    "srt", "smi", "sami", "ass", "ssa", "vtt", "sup", "idx", "sub", "lrc",
];

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Video,
    Audio,
    Sub,
    Other,
}

pub fn kind(p: &Path) -> Kind {
    let ext = match p.extension().and_then(|e| e.to_str()) {
        Some(e) => e.to_ascii_lowercase(),
        None => return Kind::Other,
    };
    let ext = ext.as_str();
    if VIDEO.contains(&ext) {
        Kind::Video
    } else if AUDIO.contains(&ext) {
        Kind::Audio
    } else if SUB.contains(&ext) {
        Kind::Sub
    } else {
        Kind::Other
    }
}

fn digit_run(it: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut s = String::new();
    while let Some(&c) = it.peek() {
        if !c.is_ascii_digit() {
            break;
        }
        s.push(c);
        it.next();
    }
    s
}

/// Natural ordering: digit runs compare by numeric value (ties by raw digit
/// string), everything else by Unicode scalar after ASCII lowercasing.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let ra = digit_run(&mut x);
                let rb = digit_run(&mut y);
                let (ta, tb) = (ra.trim_start_matches('0'), rb.trim_start_matches('0'));
                let o = ta
                    .len()
                    .cmp(&tb.len())
                    .then_with(|| ta.cmp(tb))
                    .then_with(|| ra.cmp(&rb));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_ascii_lowercase().cmp(&d.to_ascii_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn folder_items(dir: &Path, k: Kind) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file() && kind(p) == k)
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort_by(|a, b| natural_cmp(&name_of(a), &name_of(b)));
    v
}

/// Extensions the 음성 menu and its file dialog accept as external audio for a video.
pub const EXTERNAL_AUDIO: &[&str] = &[
    "m4a", "aac", "mp3", "wav", "flac", "ogg", "opus", "mka", "ac3", "dts", "eac3", "wma", "aiff",
    "ape",
];
/// The most folder files the 자막/음성 menus list before "더 보기…".
pub const FOLDER_PICKS: usize = 15;

fn same_file(a: &Path, loaded: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").to_lowercase();
    let l = Path::new(loaded);
    if l.parent().is_none_or(|p| p.as_os_str().is_empty()) {
        // a bare name: compare names only
        return norm(&name_of(a)) == norm(loaded);
    }
    norm(&a.to_string_lossy()) == norm(loaded)
}

/// Orders sidecar candidates for the 자막/음성 menus: drops `loaded` files (external track
/// filenames), puts names starting with `video`'s stem first, then natural name order, and caps
/// the list at `FOLDER_PICKS`. The bool says more were left out.
pub fn pick_sidecars(files: Vec<PathBuf>, video: &Path, loaded: &[String]) -> (Vec<PathBuf>, bool) {
    let stem = video
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut v: Vec<PathBuf> = files
        .into_iter()
        .filter(|f| f != video && !loaded.iter().any(|l| same_file(f, l)))
        .collect();
    let starts = |p: &Path| !stem.is_empty() && name_of(p).to_lowercase().starts_with(&stem);
    v.sort_by(|a, b| {
        starts(b)
            .cmp(&starts(a))
            .then_with(|| natural_cmp(&name_of(a), &name_of(b)))
    });
    let more = v.len() > FOLDER_PICKS;
    v.truncate(FOLDER_PICKS);
    (v, more)
}

/// Files in `video`'s folder with one of `exts` (lowercase), ordered by `pick_sidecars`.
pub fn folder_sidecars(video: &Path, exts: &[&str], loaded: &[String]) -> (Vec<PathBuf>, bool) {
    let Some(dir) = video.parent() else {
        return (Vec::new(), false);
    };
    let files = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| exts.contains(&e.to_ascii_lowercase().as_str()))
                    && p.is_file()
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    pick_sidecars(files, video, loaded)
}

pub fn expand(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            out.extend(folder_items(&p, Kind::Video));
            out.extend(folder_items(&p, Kind::Audio));
        } else if matches!(kind(&p), Kind::Video | Kind::Audio) {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    struct Tmp(std::path::PathBuf);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let p = std::env::temp_dir().join(format!("bodle_{}_{}", std::process::id(), name));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn natural_order_korean_and_digits() {
        let mut v = vec![
            "10화.mp4", "2화.mp4", "1화.mp4", "EP10.mkv", "ep02.mkv", "나.mp3", "가.mp3", "01.mp4",
            "1.mp4",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            ["01.mp4", "1.mp4", "1화.mp4", "2화.mp4", "10화.mp4", "ep02.mkv", "EP10.mkv", "가.mp3", "나.mp3"]
        );
    }

    #[test]
    fn kinds() {
        assert_eq!(kind(Path::new("a.MKV")), Kind::Video);
        assert_eq!(kind(Path::new("a.flac")), Kind::Audio);
        assert_eq!(kind(Path::new("a.smi")), Kind::Sub);
        assert_eq!(kind(Path::new("a.txt")), Kind::Other);
    }

    #[test]
    fn folder_items_same_kind_sorted() {
        let t = Tmp::new("folder_items");
        for n in ["10화.mp4", "2화.mp4", "노래.mp3", "2화.srt"] {
            fs::write(t.0.join(n), b"").unwrap();
        }
        fs::create_dir(t.0.join("sub.mp4")).unwrap();
        assert_eq!(
            folder_items(&t.0, Kind::Video),
            vec![t.0.join("2화.mp4"), t.0.join("10화.mp4")]
        );
    }

    #[test]
    fn sidecars_stem_first_then_natural() {
        let d = Path::new(r"C:\v");
        let files: Vec<PathBuf> = ["b.srt", "Movie.ko.srt", "a10.srt", "a2.srt", "movie.en.srt"]
            .iter()
            .map(|n| d.join(n))
            .collect();
        let (v, more) = pick_sidecars(files, &d.join("movie.mkv"), &[]);
        let names: Vec<_> = v.iter().map(|p| name_of(p)).collect();
        assert_eq!(names, ["movie.en.srt", "Movie.ko.srt", "a2.srt", "a10.srt", "b.srt"]);
        assert!(!more);
    }

    #[test]
    fn sidecars_skip_loaded() {
        let d = Path::new(r"C:\v");
        let files = vec![d.join("x.srt"), d.join("y.srt"), d.join("z.srt")];
        let loaded = vec!["c:/v/X.srt".to_string(), "z.srt".to_string()];
        let (v, _) = pick_sidecars(files, &d.join("m.mkv"), &loaded);
        assert_eq!(v, vec![d.join("y.srt")]);
    }

    #[test]
    fn sidecars_cap_at_fifteen() {
        let d = Path::new(r"C:\v");
        let files: Vec<PathBuf> = (1..=16).map(|i| d.join(format!("{i}.mp3"))).collect();
        let (v, more) = pick_sidecars(files.clone(), &d.join("m.mkv"), &[]);
        assert_eq!(v.len(), FOLDER_PICKS);
        assert!(more);
        assert_eq!(v[0], d.join("1.mp3"));
        let (v, more) = pick_sidecars(files[..15].to_vec(), &d.join("m.mkv"), &[]);
        assert_eq!(v.len(), 15);
        assert!(!more);
    }

    #[test]
    fn folder_sidecars_scan_by_extension() {
        let t = Tmp::new("sidecars");
        for n in ["ep1.mkv", "ep1.ko.SRT", "other.ass", "ep1.mp3", "note.txt"] {
            fs::write(t.0.join(n), b"").unwrap();
        }
        fs::create_dir(t.0.join("dir.srt")).unwrap();
        let video = t.0.join("ep1.mkv");
        let (v, more) = folder_sidecars(&video, SUB, &[]);
        assert_eq!(v, vec![t.0.join("ep1.ko.SRT"), t.0.join("other.ass")]);
        assert!(!more);
        let (v, _) = folder_sidecars(&video, EXTERNAL_AUDIO, &[]);
        assert_eq!(v, vec![t.0.join("ep1.mp3")]);
    }

    #[test]
    fn expand_folders_and_files() {
        let t = Tmp::new("expand");
        let d = t.0.join("D");
        fs::create_dir(&d).unwrap();
        for n in ["b.mp4", "a.mp3", "c.srt"] {
            fs::write(d.join(n), b"").unwrap();
        }
        let x = t.0.join("x.mkv");
        fs::write(&x, b"").unwrap();
        assert_eq!(
            expand(vec![d.clone(), x.clone()]),
            vec![d.join("b.mp4"), d.join("a.mp3"), x]
        );
    }
}
