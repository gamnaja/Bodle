use crate::media::{expand, folder_items, kind, natural_cmp};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Clone)]
pub enum Source {
    Folder(PathBuf),
    Manual,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Playlist {
    pub items: Vec<PathBuf>,
    pub current: Option<usize>,
    pub selected: Option<usize>,
    pub source: Source,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Removed {
    Before,
    Current,
    After,
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Playlist {
    pub fn empty() -> Self {
        Playlist {
            items: Vec::new(),
            current: None,
            selected: None,
            source: Source::Manual,
        }
    }

    pub fn from_open(file: &Path) -> Self {
        let dir = match file.parent() {
            Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
            _ => return Self::from_files(vec![file.to_path_buf()]),
        };
        let mut items = folder_items(&dir, kind(file));
        let idx = match items.iter().position(|p| p == file) {
            Some(i) => i,
            None => {
                items.push(file.to_path_buf());
                items.len() - 1
            }
        };
        Playlist {
            items,
            current: Some(idx),
            selected: None,
            source: Source::Folder(dir),
        }
    }

    pub fn from_files(files: Vec<PathBuf>) -> Self {
        let all_files = files.iter().all(|p| !p.is_dir());
        let mut items = expand(files);
        if all_files {
            items.sort_by(|a, b| natural_cmp(&file_name(a), &file_name(b)));
        }
        Playlist {
            current: if items.is_empty() { None } else { Some(0) },
            items,
            selected: None,
            source: Source::Manual,
        }
    }

    pub fn append(&mut self, files: Vec<PathBuf>) -> usize {
        let added = expand(files);
        let n = added.len();
        let was_empty = self.items.is_empty();
        self.items.extend(added);
        self.source = Source::Manual;
        if was_empty && n > 0 {
            self.current = Some(0);
        }
        n
    }

    pub fn remove(&mut self, i: usize) -> Removed {
        if i >= self.items.len() {
            return Removed::After;
        }
        self.items.remove(i);
        self.selected = match self.selected {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            s => s,
        };
        match self.current {
            Some(c) if i < c => {
                self.current = Some(c - 1);
                Removed::Before
            }
            Some(c) if i == c => {
                if i >= self.items.len() {
                    self.current = None;
                }
                Removed::Current
            }
            _ => Removed::After,
        }
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        let len = self.items.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let remap = |x: usize| -> usize {
            if x == from {
                to
            } else if from < to && x > from && x <= to {
                x - 1
            } else if to < from && x >= to && x < from {
                x + 1
            } else {
                x
            }
        };
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.current = self.current.map(remap);
        self.selected = self.selected.map(remap);
    }

    pub fn next_with(&self, exists: impl Fn(&Path) -> bool) -> Option<usize> {
        let c = self.current?;
        (c + 1..self.items.len()).find(|&i| exists(&self.items[i]))
    }

    pub fn prev_with(&self, exists: impl Fn(&Path) -> bool) -> Option<usize> {
        let c = self.current?;
        (0..c).rev().find(|&i| exists(&self.items[i]))
    }

    pub fn next(&self) -> Option<usize> {
        self.next_with(|p| p.is_file())
    }

    pub fn prev(&self) -> Option<usize> {
        self.prev_with(|p| p.is_file())
    }

    #[cfg(test)]
    pub fn label(&self) -> Option<String> {
        match &self.source {
            Source::Folder(d) => Some(file_name(d)),
            Source::Manual => None,
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut s = String::new();
        match self.current {
            Some(c) => s.push_str(&format!("current={}\n", c)),
            None => s.push_str("current=\n"),
        }
        match &self.source {
            Source::Folder(d) => {
                s.push_str("source=folder\n");
                s.push_str(&format!("folder={}\n", d.display()));
            }
            Source::Manual => {
                s.push_str("source=manual\n");
                s.push_str("folder=\n");
            }
        }
        s.push_str("---\n");
        for p in &self.items {
            s.push_str(&p.to_string_lossy());
            s.push('\n');
        }
        std::fs::write(path, s)
    }

    pub fn load(path: &Path) -> Self {
        Self::parse(path).unwrap_or_else(Self::empty)
    }

    #[allow(dead_code)] // used by load
    fn parse(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut lines = text.lines();
        let current = lines.next()?.strip_prefix("current=")?.trim().to_string();
        let source = lines.next()?.strip_prefix("source=")?.trim().to_string();
        let folder = lines.next()?.strip_prefix("folder=")?.to_string();
        if lines.next()? != "---" {
            return None;
        }
        let items: Vec<PathBuf> = lines
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect();
        let current = if current.is_empty() {
            None
        } else {
            let c: usize = current.parse().ok()?;
            if c >= items.len() {
                return None;
            }
            Some(c)
        };
        let source = match source.as_str() {
            "folder" if !folder.is_empty() => Source::Folder(PathBuf::from(folder)),
            "manual" => Source::Manual,
            _ => return None,
        };
        Some(Playlist {
            items,
            current,
            selected: None,
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let p = std::env::temp_dir().join(format!("bodle_pl_{}_{}", std::process::id(), name));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn touch(&self, n: &str) -> PathBuf {
            let p = self.0.join(n);
            fs::write(&p, b"x").unwrap();
            p
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn manual(items: &[&str], current: Option<usize>) -> Playlist {
        Playlist {
            items: items.iter().map(PathBuf::from).collect(),
            current,
            selected: None,
            source: Source::Manual,
        }
    }

    #[test]
    fn open_fills_folder_same_kind() {
        let t = Tmp::new("open");
        let a = t.touch("1화.mp4");
        let b = t.touch("2화.mp4");
        let c = t.touch("10화.mp4");
        t.touch("곡.mp3");
        let p = Playlist::from_open(&b);
        assert_eq!(p.items, vec![a, b, c]);
        assert_eq!(p.current, Some(1));
        assert_eq!(p.label(), Some(file_name(&t.0)));
    }

    #[test]
    fn multi_open_becomes_natural_sorted_list() {
        let t = Tmp::new("multi");
        let b = t.touch("b.mp4");
        let a = t.touch("a.mp4");
        let p = Playlist::from_files(vec![b.clone(), a.clone()]);
        assert_eq!(p.items, vec![a, b]);
        assert_eq!(p.current, Some(0));
        assert_eq!(p.source, Source::Manual);
    }

    #[test]
    fn append_mixes_and_turns_manual() {
        let t = Tmp::new("append");
        let v = t.touch("v.mp4");
        let song = t.touch("song.mp3");
        let sub = t.touch("sub.srt");
        let mut p = Playlist::from_open(&v);
        assert_eq!(p.append(vec![song.clone(), sub]), 1);
        assert_eq!(p.items.last(), Some(&song));
        assert_eq!(p.label(), None);
    }

    #[test]
    fn append_folder_drop() {
        let t = Tmp::new("dropdir");
        let d = t.0.join("d");
        fs::create_dir_all(&d).unwrap();
        let v = d.join("a.mp4");
        let m = d.join("b.mp3");
        fs::write(&v, b"x").unwrap();
        fs::write(&m, b"x").unwrap();
        let mut p = Playlist::empty();
        assert_eq!(p.append(vec![d]), 2);
        assert_eq!(p.items, vec![v, m]);
        assert_eq!(p.current, Some(0));
    }

    #[test]
    fn next_prev_skip_missing() {
        let p = Playlist {
            items: vec!["a".into(), "b".into(), "c".into()],
            current: Some(0),
            selected: None,
            source: Source::Manual,
        };
        assert_eq!(p.next_with(|f| f != Path::new("b")), Some(2));
        assert_eq!(p.prev_with(|_| true), None);
    }

    #[test]
    fn next_prev_adjacent_and_skip_backwards() {
        let p = manual(&["a", "b", "c"], Some(1));
        assert_eq!(p.next_with(|_| true), Some(2));
        assert_eq!(p.prev_with(|_| true), Some(0));
        let q = manual(&["a", "b", "c"], Some(2));
        assert_eq!(q.prev_with(|_| true), Some(1));
        assert_eq!(q.prev_with(|f| f != Path::new("b")), Some(0));
    }

    #[test]
    fn end_of_list_is_none() {
        let p = manual(&["a", "b"], Some(1));
        assert_eq!(p.next_with(|_| true), None);
    }

    #[test]
    fn remove_and_move_keep_current_file() {
        let mut p = manual(&["a", "b", "c"], Some(1));
        assert_eq!(p.remove(0), Removed::Before);
        assert_eq!(p.current, Some(0));
        p.move_item(0, 1);
        assert_eq!(p.items, vec![PathBuf::from("c"), PathBuf::from("b")]);
        assert_eq!(p.current, Some(1));
        assert_eq!(p.items[p.current.unwrap()], PathBuf::from("b"));
    }

    #[test]
    fn remove_current_last_clears() {
        let mut p = manual(&["a", "b"], Some(1));
        assert_eq!(p.remove(1), Removed::Current);
        assert_eq!(p.current, None);
        let mut q = manual(&["a", "b"], Some(0));
        assert_eq!(q.remove(0), Removed::Current);
        assert_eq!(q.current, Some(0));
    }

    #[test]
    fn save_load_roundtrip_with_korean_paths() {
        let t = Tmp::new("save");
        let f = t.0.join("list.txt");
        let p = Playlist {
            items: vec![
                PathBuf::from("D:/영상/드라마 1화.mkv"),
                PathBuf::from("D:/영상/드라마 2화.mkv"),
            ],
            current: Some(1),
            selected: None,
            source: Source::Folder(PathBuf::from("D:/영상")),
        };
        p.save(&f).unwrap();
        assert_eq!(Playlist::load(&f), p);
        let m = manual(&["x.mp4"], None);
        m.save(&f).unwrap();
        assert_eq!(Playlist::load(&f), m);
    }

    #[test]
    fn load_garbage_is_empty() {
        let t = Tmp::new("garbage");
        let f = t.0.join("g.txt");
        fs::write(&f, "nonsense").unwrap();
        let p = Playlist::load(&f);
        assert!(p.items.is_empty());
        assert_eq!(p.current, None);
        assert!(Playlist::load(&t.0.join("missing.txt")).items.is_empty());
    }
}
