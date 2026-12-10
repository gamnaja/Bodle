use crate::media::{AUDIO, VIDEO};
use crate::strings;
use crate::win::{wide, H};
use std::{
    io,
    path::Path,
    ptr::{null, null_mut},
};
#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        h: H,
        sub: *const u16,
        r: u32,
        cls: *const u16,
        opt: u32,
        access: u32,
        sa: usize,
        out: *mut H,
        d: *mut u32,
    ) -> i32;
    fn RegSetValueExW(h: H, k: *const u16, r: u32, t: u32, data: *const u8, len: u32) -> i32;
    fn RegCloseKey(h: H) -> i32;
    fn RegDeleteTreeW(h: H, sub: *const u16) -> i32;
    fn RegDeleteKeyValueW(h: H, sub: *const u16, val: *const u16) -> i32;
    #[cfg(test)]
    fn RegOpenKeyExW(h: H, sub: *const u16, opt: u32, access: u32, out: *mut H) -> i32;
    fn RegGetValueW(
        h: H,
        sub: *const u16,
        val: *const u16,
        flags: u32,
        ty: *mut u32,
        data: *mut u16,
        len: *mut u32,
    ) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(event: i32, flags: u32, item1: usize, item2: usize);
}
fn hkcu() -> H {
    0x80000001u32 as i32 as H
}
fn hklm() -> H {
    0x80000002u32 as i32 as H
}
/// Where the per-user registration keeps its capabilities (relative to the root).
const USER_CAPS: &str = r"Software\Bodle\Capabilities";
/// Where the machine-wide registration keeps them, the way installed players do.
const MACHINE_CAPS: &str = r"Software\Clients\Media\Bodle\Capabilities";
/// The key `MACHINE_CAPS` lives in; uninstall removes the whole tree.
const MACHINE_CLIENT: &str = r"Software\Clients\Media\Bodle";
#[cfg(test)]
fn reg(path: &str, key: &str, value: &str) -> io::Result<()> {
    reg_in(hkcu(), path, key, value)
}
fn reg_in(root: H, path: &str, key: &str, value: &str) -> io::Result<()> {
    let v = wide(value);
    set(root, path, key, 1, v.as_ptr().cast(), (v.len() * 2) as u32)
}
fn set(root: H, path: &str, key: &str, kind: u32, data: *const u8, len: u32) -> io::Result<()> {
    unsafe {
        let mut h = 0;
        let e = RegCreateKeyExW(
            root,
            wide(path).as_ptr(),
            0,
            null(),
            0,
            2,
            0,
            &mut h,
            null_mut(),
        );
        if e != 0 {
            return Err(io::Error::from_raw_os_error(e));
        }
        let n = wide(key);
        let e = RegSetValueExW(h, n.as_ptr(), 0, kind, data, len);
        RegCloseKey(h);
        if e != 0 {
            Err(io::Error::from_raw_os_error(e))
        } else {
            Ok(())
        }
    }
}
fn done(e: i32) -> io::Result<()> {
    // 2 and 3 are "not found": already gone is fine.
    if e == 0 || e == 2 || e == 3 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(e))
    }
}
fn delete_tree(root: H, path: &str) -> io::Result<()> {
    done(unsafe { RegDeleteTreeW(root, wide(path).as_ptr()) })
}
fn delete_value(root: H, path: &str, key: &str) -> io::Result<()> {
    done(unsafe { RegDeleteKeyValueW(root, wide(path).as_ptr(), wide(key).as_ptr()) })
}
/// Where an install registers: the current user (HKCU) or the whole machine (HKLM, needs
/// elevation). Tests point either kind at a prefix under HKCU.
#[derive(Clone, Copy, Debug)]
pub struct Scope<'a> {
    pub machine: bool,
    root: H,
    prefix: &'a str,
}
impl Scope<'static> {
    pub fn user() -> Self {
        Scope { machine: false, root: hkcu(), prefix: "" }
    }
    pub fn machine() -> Self {
        Scope { machine: true, root: hklm(), prefix: "" }
    }
}
impl<'a> Scope<'a> {
    /// A scope of either kind written under `HKCU\{prefix}` (the prefix ends with `\`).
    #[cfg(test)]
    pub fn test(prefix: &'a str, machine: bool) -> Self {
        Scope { machine, root: hkcu(), prefix }
    }
    fn path(&self, path: &str) -> String {
        format!("{}{path}", self.prefix)
    }
    pub fn set_str(&self, path: &str, key: &str, value: &str) -> io::Result<()> {
        reg_in(self.root, &self.path(path), key, value)
    }
    pub fn set_dword(&self, path: &str, key: &str, value: u32) -> io::Result<()> {
        set(self.root, &self.path(path), key, 4, (&value as *const u32).cast(), 4)
    }
    pub fn get_str(&self, path: &str, key: &str) -> Option<String> {
        get_str_in(self.root, &self.path(path), key)
    }
    /// Already gone is fine.
    pub fn delete_tree(&self, path: &str) -> io::Result<()> {
        delete_tree(self.root, &self.path(path))
    }
    /// The file type registration: the machine layout lists the app in Open with and
    /// Settings > Default apps for everyone.
    pub fn register(&self, exe: &Path) -> io::Result<()> {
        write_layout(self.root, self.prefix, if self.machine { MACHINE_CAPS } else { USER_CAPS }, exe)
    }
    /// Removes what `register` wrote. The user kind also removes `Software\Bodle` as a whole.
    pub fn unregister(&self) -> io::Result<()> {
        if self.machine {
            unregister_machine_in(self.root, self.prefix)
        } else {
            unregister_set(self.root, self.prefix, "Bodle", r"Software\Bodle")
        }
    }
}
/// Read-only check: whether the installer registered 보들 machine-wide
/// (`HKLM\Software\RegisteredApplications\Bodle` exists).
pub fn machine_registered() -> bool {
    get_str_in(hklm(), r"Software\RegisteredApplications", "Bodle").is_some()
}
/// Reads a string value under HKCU.
#[cfg(test)]
fn get_str(path: &str, value: &str) -> Option<String> {
    get_str_in(hkcu(), path, value)
}
fn get_str_in(root: H, path: &str, value: &str) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // RRF_RT_REG_SZ
        let e = RegGetValueW(
            root,
            wide(path).as_ptr(),
            wide(value).as_ptr(),
            0x2,
            null_mut(),
            buf.as_mut_ptr(),
            &mut len,
        );
        if e != 0 {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}
#[cfg(test)]
fn key_exists(path: &str) -> bool {
    let path = wide(path);
    unsafe {
        let mut h = 0;
        // KEY_READ
        let e = RegOpenKeyExW(hkcu(), path.as_ptr(), 0, 0x20019, &mut h);
        if e == 0 {
            RegCloseKey(h);
        }
        e == 0
    }
}
/// Registers 보들 for this user (HKCU).
pub fn register(exe: &Path) -> io::Result<()> {
    register_under("", exe)
}
pub fn register_under(prefix: &str, exe: &Path) -> io::Result<()> {
    write_layout(hkcu(), prefix, USER_CAPS, exe)
}
/// Writes the ProgIds, OpenWithProgids, Applications entry, capabilities and the
/// RegisteredApplications value under `root\{prefix}`. `caps` is relative to the root (the
/// RegisteredApplications value names it as is).
fn write_layout(root: H, prefix: &str, caps: &str, exe: &Path) -> io::Result<()> {
    let reg = |path: &str, key: &str, value: &str| reg_in(root, path, key, value);
    let cmd = format!("\"{}\" \"%1\"", exe.display());
    let ico = format!("\"{}\",0", exe.display());
    let caps_key = format!(r"{prefix}{caps}");
    reg(&caps_key, "ApplicationName", strings::app_name())?;
    reg(&caps_key, "ApplicationDescription", strings::app_description())?;
    // unquoted, like the capabilities of installed players
    reg(&caps_key, "ApplicationIcon", &format!("{},0", exe.display()))?;
    for (group, exts, desc) in [
        ("Bodle.Video", VIDEO, strings::video_type()),
        ("Bodle.Audio", AUDIO, strings::audio_type()),
    ] {
        let base = format!(r"{prefix}Software\Classes\{group}");
        reg(&base, "", desc)?;
        reg(&base, "FriendlyTypeName", desc)?;
        reg(&format!(r"{base}\DefaultIcon"), "", &ico)?;
        reg(&format!(r"{base}\shell\open"), "MultiSelectModel", "Player")?;
        reg(&format!(r"{base}\shell\open\command"), "", &cmd)?;
        reg(&format!(r"{base}\Application"), "ApplicationName", strings::app_name())?;
        reg(&format!(r"{base}\Application"), "ApplicationIcon", &ico)?;
        for ext in exts {
            reg(
                &format!(r"{caps_key}\FileAssociations"),
                &format!(".{ext}"),
                group,
            )?;
            reg(
                &format!(r"{prefix}Software\Classes\.{ext}\OpenWithProgids"),
                group,
                "",
            )?;
        }
    }
    let app = format!(r"{prefix}Software\Classes\Applications\Bodle.exe");
    reg(&app, "FriendlyAppName", strings::app_name())?;
    reg(&format!(r"{app}\shell\open"), "MultiSelectModel", "Player")?;
    reg(&format!(r"{app}\shell\open\command"), "", &cmd)?;
    for e in VIDEO.iter().chain(AUDIO) {
        reg(&format!(r"{app}\SupportedTypes"), &format!(".{e}"), "")?;
    }
    reg(&format!(r"{prefix}Software\RegisteredApplications"), "Bodle", caps)?;
    unsafe {
        SHChangeNotify(0x08000000, 0, 0, 0);
    }
    Ok(())
}
/// Deletes the `{name}.Video`/`{name}.Audio` classes and OpenWithProgids values, the
/// `Applications\{name}.exe` entry, the `owner` tree and the RegisteredApplications value under
/// `root\{prefix}`. `owner` is relative to the prefix.
fn unregister_set(root: H, prefix: &str, name: &str, owner: &str) -> io::Result<()> {
    // keep going after a failed delete so cleanup removes as much as it can; report the first error
    let mut first = Ok(());
    let mut note = |r: io::Result<()>| {
        if first.is_ok() {
            first = r;
        }
    };
    for group in [format!("{name}.Video"), format!("{name}.Audio")] {
        note(delete_tree(root, &format!(r"{prefix}Software\Classes\{group}")));
        for e in VIDEO.iter().chain(AUDIO) {
            note(delete_value(
                root,
                &format!(r"{prefix}Software\Classes\.{e}\OpenWithProgids"),
                &group,
            ));
        }
    }
    note(delete_tree(root, &format!(r"{prefix}Software\Classes\Applications\{name}.exe")));
    note(delete_tree(root, &format!(r"{prefix}{owner}")));
    note(delete_value(root, &format!(r"{prefix}Software\RegisteredApplications"), name));
    unsafe {
        SHChangeNotify(0x08000000, 0, 0, 0);
    }
    first
}
/// Removes the per-user keys this build registers.
#[cfg(test)]
fn unregister_under(prefix: &str) -> io::Result<()> {
    unregister_set(hkcu(), prefix, "Bodle", r"Software\Bodle")
}
fn unregister_machine_in(root: H, prefix: &str) -> io::Result<()> {
    unregister_set(root, prefix, "Bodle", MACHINE_CLIENT)
}
#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = r"Software\BodleTest";
    struct Cleanup;
    impl Drop for Cleanup {
        fn drop(&mut self) {
            unsafe {
                RegDeleteTreeW(hkcu(), wide(ROOT).as_ptr());
            }
        }
    }
    fn get(path: &str, value: &str) -> Option<String> {
        get_str(&format!(r"{ROOT}\{path}"), value)
    }
    fn prefix() -> String {
        format!(r"{ROOT}\")
    }


    #[test]
    fn user_capabilities_use_unquoted_icon() {
        let _c = Cleanup;
        register_under(&prefix(), Path::new(r"C:\Apps\Bodle\Bodle.exe")).unwrap();
        let caps = r"Software\Bodle\Capabilities";
        assert_eq!(get(caps, "ApplicationIcon").unwrap(), r"C:\Apps\Bodle\Bodle.exe,0");
        assert_eq!(get(r"Software\RegisteredApplications", "Bodle").unwrap(), caps);
        assert_eq!(get(&format!(r"{caps}\FileAssociations"), ".mp4").unwrap(), "Bodle.Video");
    }

    #[test]
    fn machine_layout_uses_clients_media() {
        let _c = Cleanup;
        // the HKLM layout, written under the HKCU test prefix
        let exe = Path::new(r"C:\Program Files\Bodle\Bodle.exe");
        write_layout(hkcu(), &prefix(), MACHINE_CAPS, exe).unwrap();
        let caps = r"Software\Clients\Media\Bodle\Capabilities";
        assert_eq!(get(r"Software\RegisteredApplications", "Bodle").unwrap(), caps);
        assert_eq!(get(caps, "ApplicationName").unwrap(), "보들");
        assert_eq!(
            get(caps, "ApplicationDescription").unwrap(),
            "동영상과 음악을 보고 듣는 플레이어"
        );
        assert_eq!(get(caps, "ApplicationIcon").unwrap(), r"C:\Program Files\Bodle\Bodle.exe,0");
        let assoc = format!(r"{caps}\FileAssociations");
        for e in VIDEO {
            assert_eq!(get(&assoc, &format!(".{e}")).unwrap(), "Bodle.Video", ".{e}");
            let p = format!(r"Software\Classes\.{e}\OpenWithProgids");
            assert_eq!(get(&p, "Bodle.Video").as_deref(), Some(""), ".{e}");
        }
        for e in AUDIO {
            assert_eq!(get(&assoc, &format!(".{e}")).unwrap(), "Bodle.Audio", ".{e}");
            let p = format!(r"Software\Classes\.{e}\OpenWithProgids");
            assert_eq!(get(&p, "Bodle.Audio").as_deref(), Some(""), ".{e}");
        }
        let cmd = r#""C:\Program Files\Bodle\Bodle.exe" "%1""#;
        let ico = r#""C:\Program Files\Bodle\Bodle.exe",0"#;
        for (group, name) in [("Bodle.Video", "보들 동영상"), ("Bodle.Audio", "보들 오디오")] {
            let base = format!(r"Software\Classes\{group}");
            assert_eq!(get(&base, "").unwrap(), name);
            assert_eq!(get(&base, "FriendlyTypeName").unwrap(), name);
            assert_eq!(get(&format!(r"{base}\DefaultIcon"), "").unwrap(), ico);
            assert_eq!(get(&format!(r"{base}\shell\open"), "MultiSelectModel").unwrap(), "Player");
            assert_eq!(get(&format!(r"{base}\shell\open\command"), "").unwrap(), cmd);
            assert_eq!(get(&format!(r"{base}\Application"), "ApplicationName").unwrap(), "보들");
        }
        let app = r"Software\Classes\Applications\Bodle.exe";
        assert_eq!(get(app, "FriendlyAppName").unwrap(), "보들");
        assert_eq!(get(&format!(r"{app}\shell\open\command"), "").unwrap(), cmd);
        assert_eq!(get(&format!(r"{app}\SupportedTypes"), ".mkv").as_deref(), Some(""));
        // the machine layout has no per-user capabilities key
        assert!(!key_exists(&format!(r"{ROOT}\Software\Bodle")));
    }

    #[test]
    fn unregister_machine_removes_machine_layout() {
        let _c = Cleanup;
        let p = prefix();
        write_layout(hkcu(), &p, MACHINE_CAPS, Path::new(r"C:\x\Bodle.exe")).unwrap();
        reg(&format!(r"{p}Software\Classes\.mp4\OpenWithProgids"), "Keep.Me", "").unwrap();
        reg(&format!(r"{p}Software\RegisteredApplications"), "Other", "keep").unwrap();
        let other = r"Software\Clients\Media\Other\Capabilities";
        reg(&format!("{p}{other}"), "ApplicationName", "keep").unwrap();
        unregister_machine_in(hkcu(), &p).unwrap();
        for k in [
            r"Software\Classes\Bodle.Video",
            r"Software\Classes\Bodle.Audio",
            r"Software\Classes\Applications\Bodle.exe",
            r"Software\Clients\Media\Bodle",
        ] {
            assert!(!key_exists(&format!(r"{ROOT}\{k}")), "{k}");
        }
        assert!(get(r"Software\RegisteredApplications", "Bodle").is_none());
        assert!(get(r"Software\Classes\.mp4\OpenWithProgids", "Bodle.Video").is_none());
        assert!(get(r"Software\Classes\.mp3\OpenWithProgids", "Bodle.Audio").is_none());
        assert!(get(r"Software\Classes\.mp4\OpenWithProgids", "Keep.Me").is_some());
        assert_eq!(get(r"Software\RegisteredApplications", "Other").unwrap(), "keep");
        assert!(get(other, "ApplicationName").is_some());
    }

    #[test]
    fn register_writes_open_with_progids() {
        let _c = Cleanup;
        register_under(&prefix(), Path::new(r"C:\x\Bodle.exe")).unwrap();
        for e in VIDEO {
            let p = format!(r"Software\Classes\.{e}\OpenWithProgids");
            assert_eq!(get(&p, "Bodle.Video").as_deref(), Some(""), ".{e}");
        }
        for e in AUDIO {
            let p = format!(r"Software\Classes\.{e}\OpenWithProgids");
            assert_eq!(get(&p, "Bodle.Audio").as_deref(), Some(""), ".{e}");
        }
    }

    #[test]
    fn register_keys() {
        let _c = Cleanup;
        let exe = Path::new(r"C:\Apps\Bodle\bodle.exe");
        register_under(&prefix(), exe).unwrap();
        assert_eq!(
            get(r"Software\Classes\Bodle.Video\shell\open\command", "").unwrap(),
            r#""C:\Apps\Bodle\bodle.exe" "%1""#
        );
        assert_eq!(
            get(r"Software\Classes\Bodle.Video\shell\open", "MultiSelectModel").unwrap(),
            "Player"
        );
        assert_eq!(
            get(r"Software\Classes\Bodle.Audio\shell\open", "MultiSelectModel").unwrap(),
            "Player"
        );
        assert!(get(r"Software\RegisteredApplications", "Bodle").is_some());
        assert_eq!(
            get(r"Software\Bodle\Capabilities", "ApplicationName").unwrap(),
            "보들"
        );
        assert_eq!(
            get(r"Software\Classes\Applications\Bodle.exe", "FriendlyAppName").unwrap(),
            "보들"
        );
    }

    #[test]
    fn unregister_removes_registered_keys() {
        let _c = Cleanup;
        register_under(&prefix(), Path::new(r"C:\x\bodle.exe")).unwrap();
        unregister_under(&prefix()).unwrap();
        assert!(get(r"Software\Classes\Bodle.Video", "").is_none());
        assert!(get(r"Software\Bodle\Capabilities", "ApplicationName").is_none());
        assert!(get(r"Software\RegisteredApplications", "Bodle").is_none());
    }
}
