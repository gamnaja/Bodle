use crate::win::*;
use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::null,
    time::{Duration, Instant},
};

/// `dwData` of the WM_COPYDATA that carries a path handoff.
pub const TAG: usize = 0xB0DE;
const MUTEX: &str = r"Local\Bodle.Instance";
const WINDOW_CLASS: &str = "Bodle.Window";

thread_local! {
    /// Paths decoded by the window procedure, drained by the app on its `0x4a` input.
    pub static HANDOFF: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

#[repr(C)]
pub struct CopyData {
    pub tag: usize,
    pub size: u32,
    pub data: *const u16,
}

/// UTF-16 paths joined by '\0'.
pub fn encode(paths: &[PathBuf]) -> Vec<u16> {
    let mut out = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        if i > 0 {
            out.push(0);
        }
        out.extend(p.as_os_str().encode_wide());
    }
    out
}

pub fn decode(data: &[u16]) -> Vec<PathBuf> {
    data.split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(|s| PathBuf::from(OsString::from_wide(s)))
        .collect()
}

/// Holds the per-session instance mutex; closed on drop.
pub struct Guard(isize);
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub fn claim() -> Option<Guard> {
    claim_named(MUTEX)
}

pub fn claim_named(name: &str) -> Option<Guard> {
    unsafe {
        let h = CreateMutexW(null(), 0, wide(name).as_ptr());
        if h == 0 {
            // ERROR_ACCESS_DENIED: an instance running at another privilege level owns it
            if std::io::Error::last_os_error().raw_os_error() == Some(5) {
                return None;
            }
            // cannot tell: run as the first instance rather than refusing to start
            return Some(Guard(0));
        }
        if std::io::Error::last_os_error().raw_os_error() == Some(183) {
            CloseHandle(h);
            return None;
        }
        Some(Guard(h))
    }
}

/// Sends the paths (possibly none) to the running window. False when no window answered.
pub fn forward(paths: &[PathBuf]) -> bool {
    forward_to(WINDOW_CLASS, paths)
}

pub fn forward_to(class: &str, paths: &[PathBuf]) -> bool {
    let class = wide(class);
    let until = Instant::now() + Duration::from_secs(3);
    let window = loop {
        let h = unsafe { FindWindowW(class.as_ptr(), null()) };
        if h != 0 {
            break h;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let data = encode(paths);
    let cds = CopyData {
        tag: TAG,
        size: (data.len() * 2) as u32,
        data: data.as_ptr(),
    };
    let mut result = 0usize;
    unsafe {
        AllowSetForegroundWindow(u32::MAX);
        SendMessageTimeoutW(
            window,
            0x4a,
            0,
            &cds as *const CopyData as isize,
            2,
            5000,
            &mut result,
        ) != 0
            && result == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encode() {
        let paths = vec![
            PathBuf::from(r"C:\영상\새 폴더\봄 소풍 (1).mp4"),
            PathBuf::from(r"D:\a b\c.mkv"),
        ];
        assert_eq!(decode(&encode(&paths)), paths);
        assert!(decode(&encode(&[])).is_empty());
    }

    #[test]
    fn decode_odd_and_empty() {
        assert!(decode(&[]).is_empty());
        assert!(decode(&[0, 0]).is_empty());
        let mut data = encode(&[PathBuf::from("a"), PathBuf::from("b")]);
        data.push(0);
        assert_eq!(decode(&data), vec![PathBuf::from("a"), PathBuf::from("b")]);
        // an unpaired trailing byte is dropped by the length division in the handler
        assert_eq!(decode(&data[..1]), vec![PathBuf::from("a")]);
    }

    #[test]
    fn second_claim_fails() {
        let name = format!("Local\\Bodle.Test.{}", std::process::id());
        let first = claim_named(&name);
        assert!(first.is_some());
        assert!(claim_named(&name).is_none());
        drop(first);
        assert!(claim_named(&name).is_some());
    }
}
