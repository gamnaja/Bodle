//! Repository checks: no old names, no personal paths.
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &["target", "vendor", "out", "dist", ".git", "test-media"];
const TEXT_EXT: &[&str] = &["rs", "ps1", "toml", "manifest", "md", "txt", "lock"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                text_files(&path, out);
            }
        } else if name == ".gitignore"
            || path.extension().is_some_and(|e| TEXT_EXT.contains(&e.to_string_lossy().as_ref()))
        {
            out.push(path);
        }
    }
}

/// `file:line: text` for every line containing one of `words`. This file is skipped: it lists them.
pub fn find(words: &[&str]) -> Vec<String> {
    find_in(words, false)
}
fn find_in(words: &[&str], include_self: bool) -> Vec<String> {
    let mut files = Vec::new();
    text_files(&root(), &mut files);
    let mut hits = Vec::new();
    for f in files {
        if !include_self && f.file_name().is_some_and(|n| n == "hygiene.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            if words.iter().any(|w| line.contains(w)) {
                let rel = f.strip_prefix(root()).unwrap_or(&f).display().to_string();
                hits.push(format!("{rel}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    hits
}

#[test]
fn repo_has_no_old_names() {
    let hits = find(&["Bodeul", "BODEUL", "bodeul", "Boda", "boda"]);
    assert!(hits.is_empty(), "old names:\n{}", hits.join("\n"));
}

/// Non-test code of every `src/*.rs` but strings.rs holds no Hangul (comments excepted).
#[test]
fn hangul_only_in_strings_rs() {
    let mut hits = Vec::new();
    for entry in std::fs::read_dir(root().join("src")).unwrap().flatten() {
        let path = entry.path();
        let file = entry.file_name().to_string_lossy().to_string();
        if !file.ends_with(".rs") || file == "strings.rs" || file == "hygiene.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or("");
        for (i, line) in code.lines().enumerate() {
            let t = line.trim_start();
            if t.starts_with("//") {
                continue;
            }
            // drop a trailing comment
            let t = t.split(" // ").next().unwrap_or(t);
            if crate::strings::has_hangul(t) {
                hits.push(format!("{file}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(hits.is_empty(), "Hangul outside strings.rs:\n{}", hits.join("\n"));
}

/// The install file list, the license, the notice and the README download link agree.
#[test]
fn files_list_matches_dist_and_docs() {
    assert_eq!(crate::install::FILES, ["Bodle.exe", "libmpv-2.dll", "LICENSE", "NOTICE.txt"]);
    let read = |f: &str| std::fs::read_to_string(root().join(f)).unwrap_or_default();
    let license = read("LICENSE");
    assert!(license.trim_start().starts_with("GNU GENERAL PUBLIC LICENSE"), "LICENSE");
    assert!(license.contains("Version 3, 29 June 2007"), "LICENSE version");
    // the notice names the exact DLL that build.ps1 accepts
    let build = read("build.ps1");
    let at = build.find("-ne '").expect("build.ps1 checks the DLL hash") + 5;
    let hash = &build[at..at + 64];
    assert!(read("NOTICE.txt").to_uppercase().contains(hash), "NOTICE.txt lacks {hash}");
    for readme in ["README.md", "README.ko.md"] {
        assert!(
            read(readme).contains("https://github.com/gamnaja/Bodle/releases/latest/download/Bodle-win-x64.zip"),
            "{readme}"
        );
    }
}

/// Personal words come from the untracked `.hygiene-words` (one per line) so the public repo
/// never names them; without that file there is nothing to check. Unlike the old-name check,
/// this one also reads this file.
#[test]
fn personal_words_live_outside_the_repo() {
    let Ok(list) = std::fs::read_to_string(root().join(".hygiene-words")) else {
        return;
    };
    let words: Vec<&str> = list.lines().map(str::trim).filter(|w| !w.is_empty()).collect();
    let hits = find_in(&words, true);
    assert!(hits.is_empty(), "personal words:\n{}", hits.join("\n"));
}

/// The exe's fixed version block (what Explorer shows) says the Cargo version.
#[test]
fn exe_version_resource_matches_cargo() {
    let v: Vec<u32> = env!("CARGO_PKG_VERSION").split('.').map(|n| n.parse().unwrap()).collect();
    let (hi, lo) = ((v[0] << 16) | v[1], v[2] << 16);
    let script = std::fs::read_to_string(root().join("build-resources.ps1")).unwrap();
    let words = format!("@(4277077181,65536,{hi},{lo},{hi},{lo},");
    assert!(script.contains(&words), "build-resources.ps1 lacks {words}");
    let text = format!("FileVersion='{}.0'", env!("CARGO_PKG_VERSION"));
    assert!(script.contains(&text), "build-resources.ps1 lacks {text}");
}
