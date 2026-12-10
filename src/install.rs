//! Install and uninstall (spec 5.4, 5.5). The downloaded exe shows the install window; the chosen
//! folder gets the files, the file types and the Apps entry (the uninstall key, written last). A
//! folder this user can write installs for this user (HKCU); any other installs machine-wide
//! through UAC (`--install "<dir>"`), and the elevated copy only writes files and HKLM. Shortcuts,
//! their record and user data always belong to the unelevated, logged-in user.
use crate::association::Scope;
use crate::win::{desktop_dir, message, program_files_dir, programs_dir, wide, CloseHandle, MessageBoxW, PostMessageW, H};
use crate::{setup, strings};
use std::{
    ffi::OsString,
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::null,
};

pub const INSTALL_DIR_NAME: &str = "Bodle";
pub const FILES: &[&str] = &["Bodle.exe", "libmpv-2.dll", "LICENSE", "NOTICE.txt"];
const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Bodle";
/// Per-user record of the shortcuts the install made (`DesktopLink`, `StartMenuLink`: path or empty).
const LINKS_KEY: &str = r"Software\Bodle";
const SHORTCUT: &str = "Bodle.lnk";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
struct ShellExecuteInfo {
    size: u32,
    mask: u32,
    window: H,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: H,
    id_list: *mut std::ffi::c_void,
    class: *const u16,
    class_key: H,
    hot_key: u32,
    icon: H,
    process: H,
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
    fn IsUserAnAdmin() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(h: H, ms: u32) -> u32;
    fn GetExitCodeProcess(h: H, code: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn QueryFullProcessImageNameW(h: H, flags: u32, name: *mut u16, len: *mut u32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn FindWindowExW(parent: H, after: H, class: *const u16, title: *const u16) -> H;
    fn GetWindowThreadProcessId(h: H, pid: *mut u32) -> u32;
}

/// Where Bodle is installed, read from the uninstall key.
#[derive(Clone, Debug, PartialEq)]
pub struct InstallRecord {
    pub dir: PathBuf,
    pub machine: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShortcutChoice {
    pub desktop: bool,
    pub start_menu: bool,
}

/// `%ProgramFiles%\Bodle` (FOLDERID_ProgramFiles; the env var only if that lookup fails).
pub fn install_dir() -> PathBuf {
    program_files_dir()
        .or_else(|| std::env::var_os("ProgramFiles").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
        .join(INSTALL_DIR_NAME)
}
fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.trim_end_matches('\\').to_lowercase()
}
fn record_in(scope: Scope) -> Option<PathBuf> {
    scope.get_str(UNINSTALL_KEY, "InstallLocation").filter(|s| !s.is_empty()).map(PathBuf::from)
}
/// The machine record wins when both scopes have one.
fn recorded_in(machine: Scope, user: Scope) -> Option<InstallRecord> {
    record_in(machine)
        .map(|dir| InstallRecord { dir, machine: true })
        .or_else(|| record_in(user).map(|dir| InstallRecord { dir, machine: false }))
}
pub fn recorded_install() -> Option<InstallRecord> {
    recorded_in(Scope::machine(), Scope::user())
}
/// The record (machine first) whose exe is `exe`. Both scopes count: a per-user copy whose
/// machine-wide predecessor could not be removed is still an install, not a download.
fn installed_record(exe: &Path, machine: Scope, user: Scope) -> Option<InstallRecord> {
    let is = |dir: &Path| norm(exe) == norm(&dir.join(FILES[0]));
    record_in(machine)
        .filter(|d| is(d))
        .map(|dir| InstallRecord { dir, machine: true })
        .or_else(|| record_in(user).filter(|d| is(d)).map(|dir| InstallRecord { dir, machine: false }))
}
/// Whether `exe` is an installed copy (Windows paths compare case-insensitively).
pub fn running_installed(exe: &Path) -> bool {
    installed_record(exe, Scope::machine(), Scope::user()).is_some()
}
/// Machine-wide when the folder needs elevation, or when it is the previous install's own
/// folder (an elevated install leaves it writable; switching scope there would leave two
/// Apps entries for one folder).
fn install_machine_wide(previous: Option<&InstallRecord>, target: &Path, writable: bool) -> bool {
    match previous {
        Some(p) if norm(&p.dir) == norm(target) => p.machine,
        _ => !writable,
    }
}
/// The folder to install into: the chosen one when it is new, empty or already a Bodle install;
/// otherwise a `Bodle` folder inside it, so uninstalling never touches the user's own files.
pub fn resolve_target(chosen: &Path) -> PathBuf {
    let fresh = match fs::read_dir(chosen) {
        Err(_) => !chosen.exists(),
        Ok(mut entries) => entries.next().is_none() || chosen.join(FILES[0]).is_file(),
    };
    if fresh {
        chosen.to_path_buf()
    } else {
        chosen.join(INSTALL_DIR_NAME)
    }
}
/// Whether this process can create `dir`, probed with a file in its nearest existing ancestor.
pub fn can_write(dir: &Path) -> bool {
    let Some(base) = dir.ancestors().find(|a| a.is_dir()) else {
        return false;
    };
    let probe = base.join(format!(".bodle-write-test-{}", std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}
/// Deletes only the files Bodle installs, then `dir` if that left it empty. A missing file is
/// fine; the first other failure is returned after trying the rest.
pub fn remove_install_files(dir: &Path) -> io::Result<()> {
    let mut first = Ok(());
    for f in FILES {
        match fs::remove_file(dir.join(f)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound && first.is_ok() => first = Err(e),
            _ => {}
        }
    }
    // remove_dir only removes an empty folder
    let _ = fs::remove_dir(dir);
    first
}
/// `remove_install_files`, deferred to a detached cmd when this exe runs from `dir` (a running
/// exe cannot delete itself). The wait leaves time for this process (and its parent) to exit.
fn remove_install_files_after_exit(dir: &Path) {
    let inside = std::env::current_exe().is_ok_and(|e| e.parent().is_some_and(|p| norm(p) == norm(dir)));
    if !inside {
        let _ = remove_install_files(dir);
        return;
    }
    let files: Vec<String> = FILES.iter().map(|f| format!("\"{}\"", dir.join(f).display())).collect();
    let _ = Command::new(system32("cmd.exe"))
        .raw_arg(format!(
            "/c ping -n 6 127.0.0.1 >nul & del /f /q {} & rd \"{}\"",
            files.join(" "),
            dir.display()
        ))
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
/// Quotes a path for a command line the way `CommandLineToArgvW` reads it back: backslashes
/// before the closing quote are doubled (paths cannot hold `"`).
fn quote_arg(p: &Path) -> String {
    let s = p.to_string_lossy();
    let trailing = s.len() - s.trim_end_matches('\\').len();
    format!("\"{s}{}\"", "\\".repeat(trailing))
}

/// Copies the files from `from` into `dir`, registers the file types and writes the uninstall
/// key last, so a failure never leaves a record pointing at missing files. An earlier install of
/// the same scope in another folder loses its files once the new record is written.
/// Ok(false): installed, but the file type registration failed. Err: the exit code.
fn install_to(from: &Path, dir: &Path, scope: Scope) -> Result<bool, u32> {
    if FILES.iter().any(|f| !from.join(f).is_file()) {
        return Err(2);
    }
    let previous = record_in(scope);
    if norm(from) != norm(dir) {
        close_running();
        if fs::create_dir_all(dir).is_err() {
            return Err(3);
        }
        for f in FILES {
            let (src, dst) = (from.join(f), dir.join(f));
            // the closing window may still hold the exe for a moment
            if fs::copy(&src, &dst).is_err() {
                std::thread::sleep(std::time::Duration::from_secs(1));
                if fs::copy(&src, &dst).is_err() {
                    return Err(4);
                }
            }
            // the download's Mark of the Web travels with the copy; the installed app is trusted
            let _ = fs::remove_file(format!("{}:Zone.Identifier", dst.display()));
        }
    }
    let exe = dir.join(FILES[0]);
    let registered = scope.register(&exe).is_ok();
    let exe_text = exe.display().to_string();
    let written = [
        scope.set_str(UNINSTALL_KEY, "DisplayName", strings::app_name()),
        scope.set_str(UNINSTALL_KEY, "DisplayVersion", env!("CARGO_PKG_VERSION")),
        scope.set_str(UNINSTALL_KEY, "Publisher", "gamnaja"),
        scope.set_str(UNINSTALL_KEY, "DisplayIcon", &format!("{exe_text},0")),
        scope.set_str(UNINSTALL_KEY, "UninstallString", &format!("\"{exe_text}\" --uninstall")),
        scope.set_dword(UNINSTALL_KEY, "NoModify", 1),
        scope.set_dword(UNINSTALL_KEY, "NoRepair", 1),
        // the value that makes this a record: last
        scope.set_str(UNINSTALL_KEY, "InstallLocation", &dir.display().to_string()),
    ];
    if written.iter().any(|r| r.is_err()) {
        let _ = scope.delete_tree(UNINSTALL_KEY);
        return Err(5);
    }
    if let Some(old) = previous.filter(|old| norm(old) != norm(dir)) {
        let _ = remove_install_files(&old);
    }
    Ok(registered)
}
/// Removes an install's registration and record, then its files.
fn uninstall_scope(dir: &Path, scope: Scope) {
    let _ = scope.unregister();
    let _ = scope.delete_tree(UNINSTALL_KEY);
    remove_install_files_after_exit(dir);
}

fn link_records() -> (Option<PathBuf>, Option<PathBuf>) {
    let read = |k: &str| {
        Scope::user().get_str(LINKS_KEY, k).filter(|s| !s.is_empty()).map(PathBuf::from)
    };
    (read("DesktopLink"), read("StartMenuLink"))
}
/// Replaces the recorded shortcuts with the chosen ones and records them (always this user's).
fn apply_shortcuts(choice: ShortcutChoice, old: (Option<PathBuf>, Option<PathBuf>), exe: &Path) {
    for lnk in [old.0, old.1].into_iter().flatten() {
        let _ = fs::remove_file(lnk);
    }
    let desktop = desktop_dir().filter(|_| choice.desktop).map(|d| d.join(SHORTCUT));
    let start = programs_dir().filter(|_| choice.start_menu).map(|d| d.join(SHORTCUT));
    let links: Vec<PathBuf> = [&desktop, &start].into_iter().flatten().cloned().collect();
    if !links.is_empty() {
        // shortcuts are a convenience: a failed PowerShell run does not fail the install
        let _ = Command::new(system32(r"WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command"])
            .arg(shortcut_script(&links, exe))
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let text = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    let _ = Scope::user().set_str(LINKS_KEY, "DesktopLink", &text(&desktop));
    let _ = Scope::user().set_str(LINKS_KEY, "StartMenuLink", &text(&start));
}

/// The unelevated entry: runs when the exe starts anywhere but the recorded install. Shows the
/// install window, installs, then opens the installed copy with `open` (the original arguments).
/// Cancel, or a refused UAC prompt, exits quietly with nothing written.
pub fn offer(exe: &Path, open: &[OsString]) -> i32 {
    let from = exe.parent().unwrap_or(exe);
    if FILES.iter().any(|f| !from.join(f).is_file()) {
        message(0, strings::install_files_missing());
        return 2;
    }
    let previous = recorded_install();
    let old_links = link_records();
    let (dir, choice) = match &previous {
        Some(p) => {
            let choice = ShortcutChoice { desktop: old_links.0.is_some(), start_menu: old_links.1.is_some() };
            (p.dir.clone(), choice)
        }
        None => (install_dir(), ShortcutChoice { desktop: true, start_menu: true }),
    };
    let Some((chosen, choice)) = setup::show(&dir, choice) else {
        return 0;
    };
    let target = resolve_target(&chosen);
    let machine = install_machine_wide(previous.as_ref(), &target, can_write(&target));
    let code = if machine {
        match elevate(exe, &format!("--install {}", quote_arg(&target))) {
            None => return 0,
            Some(code) => code,
        }
    } else {
        match install_to(from, &target, Scope::user()) {
            Ok(true) => 0,
            Ok(false) => 7,
            Err(code) => code,
        }
    };
    if code != 0 && code != 7 {
        message(0, &strings::install_failed(code));
        return code as i32;
    }
    // one install only: an earlier one of the other scope goes (user data stays)
    if let Some(old) = previous.filter(|p| p.machine != machine && norm(&p.dir) != norm(&target)) {
        if old.machine {
            let _ = elevate(exe, &format!("--uninstall-files {}", quote_arg(&old.dir)));
        } else {
            uninstall_scope(&old.dir, Scope::user());
        }
    }
    let installed = target.join(FILES[0]);
    apply_shortcuts(choice, old_links, &installed);
    if code == 7 {
        message(0, strings::installed_without_open_with());
    }
    let _ = Command::new(&installed).args(open).spawn();
    0
}
/// `--install "<dir>"`, elevated: files and HKLM only.
pub fn run_install(dir: &Path) -> i32 {
    if !is_admin() {
        return 1;
    }
    let Some(from) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else {
        return 1;
    };
    match install_to(&from, dir, Scope::machine()) {
        Ok(true) => 0,
        Ok(false) => 7,
        Err(code) => code as i32,
    }
}
/// `--uninstall-files "<dir>"`, elevated: the machine install's files and HKLM entries, only for
/// the folder the machine record names.
pub fn run_uninstall_files(dir: &Path) -> i32 {
    if !is_admin() {
        return 1;
    }
    match record_in(Scope::machine()) {
        Some(recorded) if norm(&recorded) == norm(dir) => {
            close_running();
            uninstall_scope(dir, Scope::machine());
            0
        }
        _ => 1,
    }
}
/// `--uninstall` (Settings > Apps): this user's shortcuts and registration, the user data on
/// request, then the files (through UAC for a machine install). Screenshots are never touched.
pub fn run_uninstall() -> i32 {
    // Settings > Apps runs the exe of the entry that was picked: uninstall that one
    let exe = std::env::current_exe().ok();
    let record = exe
        .as_deref()
        .and_then(|e| installed_record(e, Scope::machine(), Scope::user()))
        .or_else(recorded_install);
    // an open player holds its files and would write its settings again on exit
    close_running();
    let (desktop, start) = link_records();
    for lnk in [desktop, start].into_iter().flatten() {
        let _ = fs::remove_file(lnk);
    }
    let _ = Scope::user().unregister();
    let question = wide(strings::delete_user_data());
    let title = wide(strings::app_name());
    // MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2: [No] is the default
    if unsafe { MessageBoxW(0, question.as_ptr(), title.as_ptr(), 0x4 | 0x20 | 0x100) } == 6 {
        if let Some(data) = crate::settings::data_dir() {
            let _ = fs::remove_dir_all(data);
        }
    }
    match record {
        Some(r) if r.machine => {
            let Some(exe) = exe else {
                return 1;
            };
            let code = elevate(&exe, &format!("--uninstall-files {}", quote_arg(&r.dir))).map_or(1, |c| c as i32);
            // a per-user record for the same folder (from older builds) would be an orphan entry
            if code == 0 && record_in(Scope::user()).is_some_and(|d| norm(&d) == norm(&r.dir)) {
                let _ = Scope::user().delete_tree(UNINSTALL_KEY);
            }
            code
        }
        Some(r) => {
            uninstall_scope(&r.dir, Scope::user());
            0
        }
        None => 0,
    }
}

fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}
fn system32(name: &str) -> PathBuf {
    windows_dir().join("System32").join(name)
}
fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}
/// Runs `exe args` through UAC and waits. None when the prompt was refused or nothing started.
fn elevate(exe: &Path, args: &str) -> Option<u32> {
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(args);
    let mut info = ShellExecuteInfo {
        size: std::mem::size_of::<ShellExecuteInfo>() as u32,
        // SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC
        mask: 0x40 | 0x100,
        window: 0,
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: params.as_ptr(),
        directory: null(),
        show: 1,
        instance: 0,
        id_list: std::ptr::null_mut(),
        class: null(),
        class_key: 0,
        hot_key: 0,
        icon: 0,
        process: 0,
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.process == 0 {
            return None;
        }
        WaitForSingleObject(info.process, u32::MAX);
        let mut code = 1;
        let ok = GetExitCodeProcess(info.process, &mut code);
        CloseHandle(info.process);
        (ok != 0).then_some(code)
    }
}
/// Escapes text for a PowerShell single-quoted string: PowerShell also treats the curly and
/// low single quotes as quote marks, and doubling any of them makes it literal.
fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out
}
/// One PowerShell command that writes every link through WScript.Shell.
fn shortcut_script(links: &[PathBuf], exe: &Path) -> String {
    let q = |p: &Path| ps_quote(&p.to_string_lossy());
    let dir = exe.parent().unwrap_or(exe);
    let mut s = String::from("$w=New-Object -ComObject WScript.Shell;");
    for lnk in links {
        s.push_str(&format!(
            "$s=$w.CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Description='{}';$s.Save();",
            q(lnk),
            q(exe),
            q(dir),
            q(exe),
            ps_quote(strings::app_description())
        ));
    }
    s
}
/// Asks a running installed copy to close so its files can be replaced; waits up to 3 s.
fn close_running() {
    let class = wide("Bodle.Window");
    let mut after = 0;
    loop {
        let h = unsafe { FindWindowExW(0, after, class.as_ptr(), null()) };
        if h == 0 {
            return;
        }
        after = h;
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            // PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE
            let p = OpenProcess(0x1000 | 0x0010_0000, 0, pid);
            if p == 0 {
                continue;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len) != 0 {
                let image = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
                if running_installed(&image) {
                    PostMessageW(h, 0x10, 0, 0);
                    WaitForSingleObject(p, 3000);
                }
            }
            CloseHandle(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Temp {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let p = std::env::temp_dir().join(format!(
                "bodle-install-{tag}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&p).unwrap();
            Temp(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    /// A registry root under HKCU for both scopes, deleted when dropped.
    const ROOT: &str = r"Software\BodleInstallTest";
    struct Reg;
    impl Drop for Reg {
        fn drop(&mut self) {
            let _ = Scope::test("", false).delete_tree(ROOT);
        }
    }
    fn prefix(kind: &str) -> String {
        format!(r"{ROOT}\{kind}\")
    }
    /// A folder holding every install file.
    fn source(t: &Temp) -> PathBuf {
        let src = t.0.join("src");
        fs::create_dir_all(&src).unwrap();
        for f in FILES {
            fs::write(src.join(f), f.as_bytes()).unwrap();
        }
        src
    }

    #[test]
    fn resolve_target_rules() {
        let t = Temp::new("target");
        let missing = t.0.join("new");
        assert_eq!(resolve_target(&missing), missing);
        let empty = t.0.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(resolve_target(&empty), empty);
        let installed = t.0.join("installed");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("Bodle.exe"), b"x").unwrap();
        assert_eq!(resolve_target(&installed), installed);
        let theirs = t.0.join("apps");
        fs::create_dir_all(&theirs).unwrap();
        fs::write(theirs.join("notes.txt"), b"mine").unwrap();
        assert_eq!(resolve_target(&theirs), theirs.join("Bodle"));
    }

    #[test]
    fn remove_keeps_foreign_files() {
        let t = Temp::new("foreign");
        let dir = t.0.join("apps");
        fs::create_dir_all(&dir).unwrap();
        for f in FILES {
            fs::write(dir.join(f), b"x").unwrap();
        }
        fs::write(dir.join("mine.txt"), b"mine").unwrap();
        remove_install_files(&dir).unwrap();
        assert!(FILES.iter().all(|f| !dir.join(f).exists()));
        assert_eq!(fs::read(dir.join("mine.txt")).unwrap(), b"mine");
    }

    #[test]
    fn remove_deletes_empty_dir() {
        let t = Temp::new("empty-after");
        let dir = t.0.join("Bodle");
        fs::create_dir_all(&dir).unwrap();
        for f in FILES {
            fs::write(dir.join(f), b"x").unwrap();
        }
        remove_install_files(&dir).unwrap();
        assert!(!dir.exists());
        // already gone is fine
        remove_install_files(&dir).unwrap();
    }

    #[test]
    fn recorded_prefers_machine() {
        let _r = Reg;
        let (m, u) = (prefix("m"), prefix("u"));
        let (machine, user) = (Scope::test(&m, true), Scope::test(&u, false));
        assert_eq!(recorded_in(machine, user), None);
        user.set_str(UNINSTALL_KEY, "InstallLocation", r"C:\Users\x\Bodle").unwrap();
        assert_eq!(
            recorded_in(machine, user),
            Some(InstallRecord { dir: PathBuf::from(r"C:\Users\x\Bodle"), machine: false })
        );
        machine.set_str(UNINSTALL_KEY, "InstallLocation", r"C:\Program Files\Bodle").unwrap();
        assert_eq!(
            recorded_in(machine, user),
            Some(InstallRecord { dir: PathBuf::from(r"C:\Program Files\Bodle"), machine: true })
        );
    }

    #[link(name = "shell32")]
    extern "system" {
        fn CommandLineToArgvW(line: *const u16, n: *mut i32) -> *mut *mut u16;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(p: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    /// How the elevated copy's `args_os` reads a command line.
    fn split(line: &str) -> Vec<String> {
        unsafe {
            let mut n = 0;
            let argv = CommandLineToArgvW(wide(line).as_ptr(), &mut n);
            let out = (0..n as usize)
                .map(|i| {
                    let p = *argv.add(i);
                    let len = (0..).take_while(|&k| *p.add(k) != 0).count();
                    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
                })
                .collect();
            LocalFree(argv.cast());
            out
        }
    }

    #[test]
    fn install_args_roundtrip() {
        for dir in [r"C:\Users\O'Neil\내 앱\Bodle", r"C:\Program Files\Bodle", r"D:\", r"E:\a b\"] {
            let line = format!("Bodle.exe --install {}", quote_arg(Path::new(dir)));
            assert_eq!(split(&line), ["Bodle.exe", "--install", dir], "{line}");
        }
    }

    #[test]
    fn ps_quote_doubles_every_single_quote_form() {
        assert_eq!(ps_quote("a'b"), "a''b");
        assert_eq!(
            ps_quote("x\u{2018}y\u{2019}z\u{201A}w\u{201B}"),
            "x\u{2018}\u{2018}y\u{2019}\u{2019}z\u{201A}\u{201A}w\u{201B}\u{201B}"
        );
        assert_eq!(ps_quote(r"C:\보들 \x"), r"C:\보들 \x");
    }

    #[test]
    fn shortcut_script_odd_paths() {
        let s = shortcut_script(
            &[
                PathBuf::from(r"C:\Users\O'Neil\Desktop\Bodle.lnk"),
                PathBuf::from(r"C:\Users\사용자\시작 메뉴\Bodle.lnk"),
            ],
            Path::new(r"D:\내 앱\Bodle\Bodle.exe"),
        );
        assert!(s.contains(r"CreateShortcut('C:\Users\O''Neil\Desktop\Bodle.lnk')"));
        assert!(s.contains(r"CreateShortcut('C:\Users\사용자\시작 메뉴\Bodle.lnk')"));
        assert!(s.contains(r"$s.WorkingDirectory='D:\내 앱\Bodle'"));
        assert!(s.contains(r"$s.IconLocation='D:\내 앱\Bodle\Bodle.exe,0'"));
        assert!(!s.contains('"'));
    }

    #[test]
    fn install_writes_record_last() {
        let _r = Reg;
        let t = Temp::new("order");
        let src = source(&t);
        let dir = t.0.join("dest");
        // a folder where a file must go makes the copy fail midway
        fs::create_dir_all(dir.join(FILES[1])).unwrap();
        let p = prefix("u");
        let scope = Scope::test(&p, false);
        assert_eq!(install_to(&src, &dir, scope), Err(4));
        assert_eq!(record_in(scope), None);
        assert!(scope.get_str(UNINSTALL_KEY, "DisplayName").is_none());
        // missing source files stop it before anything is written
        fs::remove_file(src.join(FILES[2])).unwrap();
        assert_eq!(install_to(&src, &t.0.join("other"), scope), Err(2));
        assert!(!t.0.join("other").exists());
    }

    #[test]
    fn install_records_location_and_version() {
        let _r = Reg;
        let t = Temp::new("record");
        let src = source(&t);
        let dir = t.0.join("내 앱").join("Bodle");
        let p = prefix("u");
        let scope = Scope::test(&p, false);
        assert_eq!(install_to(&src, &dir, scope), Ok(true));
        assert!(FILES.iter().all(|f| dir.join(f).is_file()));
        assert_eq!(record_in(scope), Some(dir.clone()));
        assert_eq!(scope.get_str(UNINSTALL_KEY, "DisplayVersion").as_deref(), Some(env!("CARGO_PKG_VERSION")));
        let exe = dir.join("Bodle.exe").display().to_string();
        assert_eq!(scope.get_str(UNINSTALL_KEY, "UninstallString"), Some(format!("\"{exe}\" --uninstall")));
        // the user scope registered the file types under its own prefix
        assert!(scope.get_str(r"Software\Classes\Bodle.Video\shell\open\command", "").is_some());
    }

    #[test]
    fn reinstall_elsewhere_leaves_one() {
        let _r = Reg;
        let t = Temp::new("reinstall");
        let src = source(&t);
        let data = t.0.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("settings.ini"), b"language=en\n").unwrap();
        let (a, b) = (t.0.join("a"), t.0.join("b"));
        let p = prefix("u");
        let scope = Scope::test(&p, false);
        install_to(&src, &a, scope).unwrap();
        install_to(&src, &b, scope).unwrap();
        assert!(!a.exists(), "the first install's folder is gone");
        assert!(FILES.iter().all(|f| b.join(f).is_file()));
        assert_eq!(record_in(scope), Some(b.clone()));
        assert_eq!(fs::read(data.join("settings.ini")).unwrap(), b"language=en\n");
        // the same folder again keeps its files
        install_to(&src, &b, scope).unwrap();
        assert!(FILES.iter().all(|f| b.join(f).is_file()));
    }

    #[test]
    fn uninstall_scope_removes_record_and_files() {
        let _r = Reg;
        let t = Temp::new("uninstall");
        let src = source(&t);
        let dir = t.0.join("apps");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("mine.txt"), b"mine").unwrap();
        let p = prefix("m");
        let scope = Scope::test(&p, true);
        install_to(&src, &dir, scope).unwrap();
        uninstall_scope(&dir, scope);
        assert_eq!(record_in(scope), None);
        assert!(scope.get_str(r"Software\Classes\Bodle.Video\shell\open\command", "").is_none());
        assert!(FILES.iter().all(|f| !dir.join(f).exists()));
        assert!(dir.join("mine.txt").exists());
    }

    #[test]
    fn installed_record_matches_either_scope() {
        let _r = Reg;
        let (m, u) = (prefix("m"), prefix("u"));
        let (machine, user) = (Scope::test(&m, true), Scope::test(&u, false));
        machine.set_str(UNINSTALL_KEY, "InstallLocation", r"C:\Program Files\Bodle").unwrap();
        user.set_str(UNINSTALL_KEY, "InstallLocation", r"D:\Apps\Bodle").unwrap();
        let mine = installed_record(Path::new(r"d:\apps\bodle\Bodle.exe"), machine, user);
        assert_eq!(mine, Some(InstallRecord { dir: PathBuf::from(r"D:\Apps\Bodle"), machine: false }));
        let theirs = installed_record(Path::new(r"C:\Program Files\Bodle\Bodle.exe"), machine, user);
        assert_eq!(theirs.map(|r| r.machine), Some(true));
        assert_eq!(installed_record(Path::new(r"C:\Downloads\Bodle.exe"), machine, user), None);
    }

    #[test]
    fn same_folder_keeps_previous_scope() {
        let dir = Path::new(r"C:\Bodle");
        let machine = InstallRecord { dir: dir.to_path_buf(), machine: true };
        // an elevated install made the folder writable; it stays the machine install
        assert!(install_machine_wide(Some(&machine), dir, true));
        assert!(install_machine_wide(Some(&machine), Path::new(r"c:\bodle\"), true));
        // elsewhere, writability decides
        assert!(!install_machine_wide(Some(&machine), Path::new(r"D:\Apps\Bodle"), true));
        assert!(install_machine_wide(None, dir, false));
        let user = InstallRecord { dir: dir.to_path_buf(), machine: false };
        assert!(!install_machine_wide(Some(&user), dir, true));
    }

    #[test]
    fn install_drops_download_mark() {
        let _r = Reg;
        let t = Temp::new("motw");
        let src = source(&t);
        for f in FILES {
            let stream = format!("{}:Zone.Identifier", src.join(f).display());
            fs::write(&stream, b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        }
        let dir = t.0.join("dest");
        let p = prefix("u");
        install_to(&src, &dir, Scope::test(&p, false)).unwrap();
        for f in FILES {
            assert!(fs::metadata(format!("{}:Zone.Identifier", dir.join(f).display())).is_err(), "{f}");
        }
    }

    #[test]
    fn can_write_probes_the_nearest_folder() {
        let t = Temp::new("write");
        assert!(can_write(&t.0.join("not").join("yet")));
        assert!(fs::read_dir(&t.0).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with(".bodle")));
        // the Windows folder is not writable without elevation (the tests never run elevated)
        if !is_admin() {
            assert!(!can_write(&windows_dir().join("Bodle")));
        }
    }
}
