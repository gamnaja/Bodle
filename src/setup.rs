//! The install window (spec 5.4): the install folder with a folder picker, the two shortcut
//! boxes, and Install / Cancel. Enter installs, Esc cancels.
use crate::install::ShortcutChoice;
use crate::strings;
use crate::win::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const IDOK: usize = 1;
const IDCANCEL: usize = 2;
const EDIT: usize = 10;
const BROWSE: usize = 11;
const DESKTOP: usize = 12;
const START: usize = 13;

#[link(name = "user32")]
extern "system" {
    fn IsDialogMessageW(h: H, m: *mut Msg) -> i32;
    fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn GetWindowTextW(h: H, s: *mut u16, n: i32) -> i32;
    fn GetWindowTextLengthW(h: H) -> i32;
    fn GetDlgItem(h: H, id: i32) -> H;
    fn GetSysColorBrush(i: i32) -> H;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SetFocus(h: H) -> H;
    fn AdjustWindowRectEx(r: *mut Rect, style: u32, menu: i32, ex: u32) -> i32;
    fn MessageBeep(kind: u32) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, ctx: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn CoTaskMemFree(p: *mut c_void);
}
#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(path: *const u16, bc: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
}
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const CLSID_FILE_OPEN_DIALOG: Guid =
    Guid(0xDC1C5A9C, 0xE88A, 0x4DDE, [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7]);
const IID_IFILE_OPEN_DIALOG: Guid =
    Guid(0xD57C7288, 0xD4AD, 0x4768, [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60]);
const IID_ISHELL_ITEM: Guid =
    Guid(0x43826D1E, 0xE718, 0x42EE, [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE]);

/// The `n`th entry of a COM object's vtable.
unsafe fn slot(obj: *mut c_void, n: usize) -> usize {
    *(*(obj as *const *const usize)).add(n)
}
unsafe fn release(obj: *mut c_void) {
    let f: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(slot(obj, 2));
    f(obj);
}
/// The Vista folder picker (IFileOpenDialog with FOS_PICKFOLDERS), opened at `start` or its
/// nearest existing parent.
fn pick_folder(owner: H, start: &Path) -> Option<PathBuf> {
    unsafe {
        // COINIT_APARTMENTTHREADED; a second call on this thread just returns S_FALSE
        CoInitializeEx(null_mut(), 0x2);
        let mut dlg: *mut c_void = null_mut();
        if CoCreateInstance(&CLSID_FILE_OPEN_DIALOG, null_mut(), 1, &IID_IFILE_OPEN_DIALOG, &mut dlg) != 0 {
            return None;
        }
        // IFileDialog: 3 Show, 9 SetOptions, 10 GetOptions, 12 SetFolder, 17 SetTitle, 20 GetResult
        let get_options: extern "system" fn(*mut c_void, *mut u32) -> i32 = std::mem::transmute(slot(dlg, 10));
        let set_options: extern "system" fn(*mut c_void, u32) -> i32 = std::mem::transmute(slot(dlg, 9));
        let mut opts = 0;
        get_options(dlg, &mut opts);
        // FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM
        set_options(dlg, opts | 0x20 | 0x40);
        let set_title: extern "system" fn(*mut c_void, *const u16) -> i32 = std::mem::transmute(slot(dlg, 17));
        set_title(dlg, wide(strings::choose_folder()).as_ptr());
        if let Some(base) = start.ancestors().find(|a| a.is_dir()) {
            let mut item: *mut c_void = null_mut();
            let path = wide(&base.to_string_lossy());
            if SHCreateItemFromParsingName(path.as_ptr(), null_mut(), &IID_ISHELL_ITEM, &mut item) == 0 {
                let set_folder: extern "system" fn(*mut c_void, *mut c_void) -> i32 = std::mem::transmute(slot(dlg, 12));
                set_folder(dlg, item);
                release(item);
            }
        }
        let show: extern "system" fn(*mut c_void, H) -> i32 = std::mem::transmute(slot(dlg, 3));
        let mut picked = None;
        if show(dlg, owner) == 0 {
            let get_result: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 = std::mem::transmute(slot(dlg, 20));
            let mut item: *mut c_void = null_mut();
            if get_result(dlg, &mut item) == 0 {
                // IShellItem::GetDisplayName(SIGDN_FILESYSPATH)
                let name: extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32 = std::mem::transmute(slot(item, 5));
                let mut text: *mut u16 = null_mut();
                if name(item, 0x8005_8000, &mut text) == 0 && !text.is_null() {
                    let len = (0..).take_while(|&i| *text.add(i) != 0).count();
                    picked = Some(PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(text, len))));
                    CoTaskMemFree(text.cast());
                }
                release(item);
            }
        }
        release(dlg);
        picked
    }
}

struct State {
    result: Option<(PathBuf, ShortcutChoice)>,
}
thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { result: None }) };
}
fn text_of(h: H) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h);
        let mut buf = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}
fn checked(h: H) -> bool {
    // BM_GETCHECK
    unsafe { SendMessageW(h, 0xF0, 0, 0) == 1 }
}
unsafe extern "system" fn proc(h: H, m: u32, w: usize, l: isize) -> isize {
    match m {
        // WM_COMMAND
        0x111 => {
            let item = |id: usize| GetDlgItem(h, id as i32);
            match w & 0xffff {
                IDOK => {
                    let dir = PathBuf::from(text_of(item(EDIT)).trim());
                    if !dir.is_absolute() {
                        MessageBeep(0x30);
                        SetFocus(item(EDIT));
                        return 0;
                    }
                    let choice = ShortcutChoice { desktop: checked(item(DESKTOP)), start_menu: checked(item(START)) };
                    STATE.with(|s| s.borrow_mut().result = Some((dir, choice)));
                    DestroyWindow(h);
                }
                IDCANCEL => {
                    DestroyWindow(h);
                }
                BROWSE => {
                    let current = PathBuf::from(text_of(item(EDIT)).trim());
                    if let Some(dir) = pick_folder(h, &current) {
                        SetWindowTextW(item(EDIT), wide(&dir.to_string_lossy()).as_ptr());
                    }
                }
                _ => {}
            }
            0
        }
        // WM_CLOSE
        0x10 => {
            DestroyWindow(h);
            0
        }
        // WM_DESTROY
        0x02 => {
            PostQuitMessage(0);
            0
        }
        // WM_CTLCOLORSTATIC: the label and check boxes on the window colour
        0x138 => {
            SetBkMode(w as H, 1);
            GetSysColorBrush(5)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// Shows the install window prefilled with `dir` and `choice`. None when it was cancelled.
pub fn show(dir: &Path, choice: ShortcutChoice) -> Option<(PathBuf, ShortcutChoice)> {
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        let name = wide("Bodle.Setup");
        let class = Class {
            style: 0,
            proc,
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: LoadIconW(instance, 1usize as *const u16),
            cursor: LoadCursorW(0, 32512usize as *const u16),
            // COLOR_WINDOW + 1
            brush: 6,
            menu: null(),
            name: name.as_ptr(),
        };
        RegisterClassW(&class);
        // WS_CAPTION | WS_SYSMENU; WS_EX_CONTROLPARENT so Tab walks the controls
        let (style, ex) = (0x00C0_0000 | 0x0008_0000, 0x0001_0000);
        let title = wide(strings::setup_title());
        let h = CreateWindowExW(ex, name.as_ptr(), title.as_ptr(), style, 0, 0, 100, 100, 0, 0, instance, null());
        if h == 0 {
            return None;
        }
        let dpi = (GetDpiForWindow(h) as i32).max(96);
        let s = |v: i32| v * dpi / 96;
        let mut frame = Rect { l: 0, t: 0, r: s(460), b: s(200) };
        AdjustWindowRectEx(&mut frame, style, 0, ex);
        let (fw, fh) = (frame.r - frame.l, frame.b - frame.t);
        let (sw, sh) = (GetSystemMetrics(0), GetSystemMetrics(1));
        SetWindowPos(h, 0, (sw - fw) / 2, (sh - fh) / 2, fw, fh, 0x14);
        // 9 pt Segoe UI; Korean falls back through font linking
        let font = CreateFontW(-(9 * dpi / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let child = |cls: &str, text: &str, style: u32, ex: u32, (x, y, w, hgt): (i32, i32, i32, i32), id: usize| {
            // WS_CHILD | WS_VISIBLE
            let c = CreateWindowExW(
                ex,
                wide(cls).as_ptr(),
                wide(text).as_ptr(),
                0x4000_0000 | 0x1000_0000 | style,
                s(x),
                s(y),
                s(w),
                s(hgt),
                h,
                id as H,
                instance,
                null(),
            );
            // WM_SETFONT
            SendMessageW(c, 0x30, font as usize, 1);
            c
        };
        const TAB: u32 = 0x0001_0000;
        child("STATIC", strings::install_location(), 0, 0, (20, 18, 420, 20), 0);
        // ES_AUTOHSCROLL, WS_EX_CLIENTEDGE
        child("EDIT", &dir.to_string_lossy(), TAB | 0x80, 0x200, (20, 42, 326, 26), EDIT);
        child("BUTTON", strings::change(), TAB, 0, (354, 41, 86, 28), BROWSE);
        // BS_AUTOCHECKBOX
        let desktop = child("BUTTON", strings::desktop_shortcut(), TAB | 0x3, 0, (20, 84, 420, 24), DESKTOP);
        let start = child("BUTTON", strings::start_menu_shortcut(), TAB | 0x3, 0, (20, 110, 420, 24), START);
        // BS_DEFPUSHBUTTON
        let install = child("BUTTON", strings::install_button(), TAB | 0x1, 0, (254, 152, 90, 30), IDOK);
        child("BUTTON", strings::cancel(), TAB, 0, (350, 152, 90, 30), IDCANCEL);
        // BM_SETCHECK
        SendMessageW(desktop, 0xF1, choice.desktop as usize, 0);
        SendMessageW(start, 0xF1, choice.start_menu as usize, 0);
        STATE.with(|s| s.borrow_mut().result = None);
        ShowWindow(h, 5);
        SetForegroundWindow(h);
        SetFocus(install);
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            // Tab, Enter (IDOK) and Esc (IDCANCEL) as in a dialog
            if IsDialogMessageW(h, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(font);
        STATE.with(|s| s.borrow_mut().result.take())
    }
}
