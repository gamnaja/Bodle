#![allow(non_snake_case, dead_code)]
use std::ffi::c_void;
use std::ptr::{null, null_mut};
pub type H = isize;
#[repr(C)]
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits_per_pixel: u16,
    remaining: [u32; 6],
}
#[repr(C)]
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl Rect {
    pub fn w(self) -> i32 {
        self.r - self.l
    }
    pub fn h(self) -> i32 {
        self.b - self.t
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
}
#[repr(C)]
pub struct Msg {
    pub hwnd: H,
    pub msg: u32,
    pub w: usize,
    pub l: isize,
    pub time: u32,
    pub pt: Point,
    pub private: u32,
}
#[repr(C)]
pub struct Class {
    pub style: u32,
    pub proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    pub cls_extra: i32,
    pub wnd_extra: i32,
    pub instance: H,
    pub icon: H,
    pub cursor: H,
    pub brush: H,
    pub menu: *const u16,
    pub name: *const u16,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Placement {
    pub len: u32,
    pub flags: u32,
    pub show: u32,
    pub min: Point,
    pub max: Point,
    pub normal: Rect,
}
#[repr(C)]
pub struct Monitor {
    pub size: u32,
    pub screen: Rect,
    pub work: Rect,
    pub flags: u32,
}
#[repr(C)]
pub struct OpenFile {
    size: u32,
    owner: H,
    instance: H,
    filter: *const u16,
    custom: *mut u16,
    max_custom: u32,
    filter_idx: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_title: u32,
    initial: *const u16,
    title: *const u16,
    flags: u32,
    offset: u16,
    ext: u16,
    default_ext: *const u16,
    data: isize,
    hook: usize,
    template: *const u16,
    reserved: *mut c_void,
    reserved_num: u32,
    flags_ex: u32,
}
#[link(name = "user32")]
extern "system" {
    pub fn SetWindowRgn(h: H, region: H, redraw: i32) -> i32;
    pub fn SetLayeredWindowAttributes(h: H, key: u32, alpha: u8, flags: u32) -> i32;
    fn UpdateLayeredWindow(
        h: H, target: H, position: *const Point, size: *const Point, source: H,
        origin: *const Point, key: u32, blend: *const [u8; 4], flags: u32,
    ) -> i32;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn RegisterClassW(c: *const Class) -> u16;
    pub fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        instance: H,
        param: *const c_void,
    ) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn ShowWindow(h: H, n: i32) -> i32;
    pub fn DestroyWindow(h: H) -> i32;
    pub fn SetWindowTextW(h: H, s: *const u16) -> i32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, height: i32, flags: u32) -> i32;
    pub fn GetWindowLongW(h: H, n: i32) -> i32;
    pub fn SetWindowLongW(h: H, n: i32, v: i32) -> i32;
    pub fn GetWindowPlacement(h: H, p: *mut Placement) -> i32;
    pub fn SetWindowPlacement(h: H, p: *const Placement) -> i32;
    pub fn MonitorFromWindow(h: H, flags: u32) -> H;
    pub fn GetMonitorInfoW(h: H, p: *mut Monitor) -> i32;
    pub fn GetClientRect(h: H, p: *mut Rect) -> i32;
    fn GetWindowRect(h: H, p: *mut Rect) -> i32;
    pub fn ScreenToClient(h: H, p: *mut Point) -> i32;
    pub fn ClientToScreen(h: H, p: *mut Point) -> i32;
    pub fn GetCursorPos(p: *mut Point) -> i32;
    pub fn WindowFromPoint(p: Point) -> H;
    pub fn GetAncestor(h: H, flags: u32) -> H;
    pub fn GetKeyState(k: i32) -> i16;
    pub fn SetTimer(h: H, id: usize, ms: u32, cb: usize) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn GetMessageW(p: *mut Msg, h: H, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(p: *const Msg) -> i32;
    pub fn DispatchMessageW(p: *const Msg) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    pub fn LoadCursorW(inst: H, id: *const u16) -> H;
    pub fn LoadIconW(inst: H, id: *const u16) -> H;
    pub fn LoadImageW(inst: H, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> H;
    pub fn SetProcessDPIAware() -> i32;
    pub fn MessageBoxW(h: H, body: *const u16, title: *const u16, flags: u32) -> i32;
    pub fn GetDC(h: H) -> H;
    pub fn ReleaseDC(h: H, dc: H) -> i32;
    pub fn InvalidateRect(h: H, r: *const Rect, erase: i32) -> i32;
    pub fn ValidateRect(h: H, r: *const Rect) -> i32;
    pub fn FillRect(dc: H, r: *const Rect, brush: H) -> i32;
    pub fn DrawTextW(dc: H, s: *const u16, n: i32, r: *mut Rect, fmt: u32) -> i32;
    pub fn CreatePopupMenu() -> H;
    pub fn AppendMenuW(menu: H, flags: u32, id: usize, title: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: H,
        flags: u32,
        x: i32,
        y: i32,
        res: i32,
        owner: H,
        r: *const Rect,
    ) -> i32;
    pub fn DestroyMenu(menu: H) -> i32;
    pub fn SetCapture(h: H) -> H;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> H;
    pub fn IsIconic(h: H) -> i32;
    pub fn IsWindowVisible(h: H) -> i32;
    pub fn SetForegroundWindow(h: H) -> i32;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    pub fn SendMessageTimeoutW(
        h: H, m: u32, w: usize, l: isize, flags: u32, timeout: u32, result: *mut usize,
    ) -> isize;
    pub fn ChangeWindowMessageFilterEx(h: H, m: u32, action: u32, change: *mut c_void) -> i32;
    pub fn ReleaseCapture() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(n: *const u16) -> H;
    pub fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> H;
    pub fn CloseHandle(h: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn RoundRect(dc: H, l: i32, t: i32, r: i32, b: i32, ex: i32, ey: i32) -> i32;
    fn SaveDC(dc: H) -> i32;
    fn RestoreDC(dc: H, index: i32) -> i32;
    fn SetMapMode(dc: H, mode: i32) -> i32;
    fn SetWindowExtEx(dc: H, x: i32, y: i32, old: *mut Point) -> i32;
    fn SetViewportExtEx(dc: H, x: i32, y: i32, old: *mut Point) -> i32;
    pub fn CreateSolidBrush(c: u32) -> H;
    pub fn DeleteObject(obj: H) -> i32;
    pub fn SelectObject(dc: H, obj: H) -> H;
    pub fn GetStockObject(i: i32) -> H;
    pub fn SetBkMode(dc: H, i: i32) -> i32;
    pub fn SetTextColor(dc: H, c: u32) -> u32;
    pub fn Polygon(dc: H, pts: *const Point, len: i32) -> i32;
    pub fn Ellipse(dc: H, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn CreateCompatibleDC(dc: H) -> H;
    pub fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H;
    fn CreateDIBSection(
        dc: H, info: *const BitmapInfo, usage: u32, pixels: *mut *mut u32, section: H, offset: u32,
    ) -> H;
    fn GdiFlush() -> i32;
    pub fn DeleteDC(dc: H) -> i32;
    pub fn BitBlt(dc: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, op: u32) -> i32;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escape: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        under: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> H;
}
#[link(name = "shell32")]
extern "system" {
    pub fn DragAcceptFiles(h: H, yes: i32);
    pub fn DragQueryFileW(drop: H, index: u32, buf: *mut u16, n: u32) -> u32;
    pub fn DragQueryPoint(drop: H, point: *mut Point) -> i32;
    pub fn DragFinish(drop: H);
    pub fn ShellExecuteW(
        h: H,
        action: *const u16,
        path: *const u16,
        args: *const u16,
        dir: *const u16,
        show: i32,
    ) -> H;
}
#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(o: *mut OpenFile) -> i32;
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn area(h: H) -> Rect {
    unsafe {
        let mut r = Rect::default();
        GetClientRect(h, &mut r);
        r
    }
}
pub fn file_dialog(owner: H, title: &str, filter: &str) -> Option<std::path::PathBuf> {
    file_dialog_in(owner, title, filter, None)
}
/// `file_dialog` that opens in `dir` when given, else on the desktop. Windows still prefers the
/// folder last picked from, once there is one.
pub fn file_dialog_in(
    owner: H,
    title: &str,
    filter: &str,
    dir: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    unsafe {
        use std::os::windows::ffi::OsStringExt;
        let mut buf = vec![0u16; 32768];
        let f = wide(filter);
        let t = wide(title);
        // without a folder Windows starts in the working directory (the install folder)
        let d = dir.map(std::path::Path::to_path_buf).or_else(desktop_dir).map(|d| wide(&d.to_string_lossy()));
        let mut of: OpenFile = std::mem::zeroed();
        of.size = std::mem::size_of::<OpenFile>() as u32;
        of.owner = owner;
        of.initial = d.as_ref().map_or(null(), |d| d.as_ptr());
        of.title = t.as_ptr();
        of.filter = f.as_ptr();
        of.filter_idx = 1;
        of.file = buf.as_mut_ptr();
        of.max_file = buf.len() as u32;
        of.flags = 0x1000 | 0x800 | 8 | 0x80000;
        if GetOpenFileNameW(&mut of) == 0 {
            return None;
        }
        let end = buf.iter().position(|&v| v == 0)?;
        Some(std::ffi::OsString::from_wide(&buf[..end]).into())
    }
}
/// Parses an explorer-style multi-select buffer: a lone path when one file was picked, otherwise
/// the directory followed by the file names, each NUL-terminated and the list ended by a second NUL.
pub fn split_multi(buf: &[u16]) -> Vec<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut parts = buf
        .split(|&v| v == 0)
        .take_while(|s| !s.is_empty())
        .map(std::ffi::OsString::from_wide);
    let Some(first) = parts.next() else {
        return Vec::new();
    };
    let dir = std::path::PathBuf::from(first);
    let names: Vec<_> = parts.collect();
    if names.is_empty() {
        vec![dir]
    } else {
        names.into_iter().map(|n| dir.join(n)).collect()
    }
}
/// Like `file_dialog`, but the user may pick several files at once.
pub fn file_dialog_multi(owner: H, title: &str, filter: &str) -> Vec<std::path::PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 65536];
        let f = wide(filter);
        let t = wide(title);
        let d = desktop_dir().map(|d| wide(&d.to_string_lossy()));
        let mut of: OpenFile = std::mem::zeroed();
        of.size = std::mem::size_of::<OpenFile>() as u32;
        of.owner = owner;
        of.initial = d.as_ref().map_or(null(), |d| d.as_ptr());
        of.title = t.as_ptr();
        of.filter = f.as_ptr();
        of.filter_idx = 1;
        of.file = buf.as_mut_ptr();
        of.max_file = buf.len() as u32;
        // FILEMUSTEXIST | PATHMUSTEXIST | NOCHANGEDIR | ALLOWMULTISELECT | EXPLORER
        of.flags = 0x1000 | 0x800 | 8 | 0x200 | 0x80000;
        if GetOpenFileNameW(&mut of) == 0 {
            return Vec::new();
        }
        split_multi(&buf)
    }
}
pub fn dropped(h: H) -> Vec<std::path::PathBuf> {
    unsafe {
        use std::os::windows::ffi::OsStringExt;
        let mut out = Vec::new();
        for i in 0..DragQueryFileW(h, u32::MAX, null_mut(), 0) {
            let len = DragQueryFileW(h, i, null_mut(), 0);
            let mut buf = vec![0; len as usize + 1];
            DragQueryFileW(h, i, buf.as_mut_ptr(), len + 1);
            out.push(std::ffi::OsString::from_wide(&buf[..len as usize]).into());
        }
        DragFinish(h);
        out
    }
}
pub fn message(h: H, s: &str) {
    unsafe {
        MessageBoxW(h, wide(s).as_ptr(), wide(crate::strings::app_name()).as_ptr(), 0x40);
    }
}
pub fn fill(dc: H, r: Rect, c: u32) {
    unsafe {
        let b = CreateSolidBrush(c);
        FillRect(dc, &r, b);
        DeleteObject(b);
    }
}
pub fn rounded(dc: H, r: Rect, radius: i32, c: u32) {
    unsafe {
        if r.w() <= 0 || r.h() <= 0 {
            return;
        }
        let brush = CreateSolidBrush(c);
        let old = SelectObject(dc, brush);
        let pen = SelectObject(dc, GetStockObject(8));
        RoundRect(dc, r.l, r.t, r.r, r.b, radius * 2, radius * 2);
        SelectObject(dc, pen);
        SelectObject(dc, old);
        DeleteObject(brush);
    }
}
pub fn scaled(dc: H, dpi: i32, draw: impl FnOnce()) {
    unsafe {
        let state = SaveDC(dc);
        SetMapMode(dc, 8);
        SetWindowExtEx(dc, 96, 96, null_mut());
        SetViewportExtEx(dc, dpi, dpi, null_mut());
        draw();
        RestoreDC(dc, state);
    }
}
extern "system" {
    fn DwmSetWindowAttribute(h: H, attribute: u32, value: *const u32, size: u32) -> i32;
    pub fn DwmFlush() -> i32;
}
pub fn transitions(h: H, enable: bool) {
    unsafe {
        DwmSetWindowAttribute(h, 3, &u32::from(!enable), 4);
    }
}
pub fn fullscreen_frame(h: H, fullscreen: bool) {
    unsafe {
        const CORNER_PREFERENCE: u32 = 33;
        const BORDER_COLOR: u32 = 34;
        const DO_NOT_ROUND: u32 = 1;
        const ROUND: u32 = 2;
        const COLOR_NONE: u32 = 0xfffffffe;
        const COLOR_DEFAULT: u32 = 0xffffffff;
        let corners = if fullscreen { DO_NOT_ROUND } else { ROUND };
        let border = if fullscreen { COLOR_NONE } else { COLOR_DEFAULT };
        DwmSetWindowAttribute(h, CORNER_PREFERENCE, &corners, 4);
        DwmSetWindowAttribute(h, BORDER_COLOR, &border, 4);
    }
}
/// The music window keeps rounded corners and gets the light hairline border (black 12% over the
/// shell, as in 줍줍); the video window goes back to the default border.
pub fn music_frame(h: H, music: bool) {
    unsafe {
        const CORNER_PREFERENCE: u32 = 33;
        const BORDER_COLOR: u32 = 34;
        const ROUND: u32 = 2;
        const COLOR_DEFAULT: u32 = 0xffffffff;
        let border = if music { crate::theme::BORDER_ON_SHELL } else { COLOR_DEFAULT };
        DwmSetWindowAttribute(h, CORNER_PREFERENCE, &ROUND, 4);
        DwmSetWindowAttribute(h, BORDER_COLOR, &border, 4);
    }
}
pub fn window_rect(h: H) -> Rect {
    unsafe {
        let mut r = Rect::default();
        GetWindowRect(h, &mut r);
        r
    }
}
/// The light title bar: immersive dark mode off (20), round corners (33), the caption in the
/// shell colour (35) with ink text (36).
pub fn title_style(h: H) {
    unsafe {
        for (attribute, value) in [
            (20, 0u32),
            (33, 2),
            (35, crate::theme::SHELL),
            (36, crate::theme::INK),
        ] {
            DwmSetWindowAttribute(h, attribute, &value, 4);
        }
    }
}
pub fn label(dc: H, text: &str, mut r: Rect, size: i32, weight: i32, c: u32, align: u32) {
    text_in(dc, text, &mut r, size, weight, c, align, "Segoe UI");
}
pub fn symbol(dc: H, glyph: char, mut r: Rect, size: i32, c: u32) {
    text_in(
        dc,
        &glyph.to_string(),
        &mut r,
        size,
        400,
        c,
        1,
        "Segoe Fluent Icons",
    );
}
fn text_in(
    dc: H,
    text: &str,
    r: &mut Rect,
    size: i32,
    weight: i32,
    c: u32,
    align: u32,
    face: &str,
) {
    with_font(dc, size, weight, face, || unsafe {
        SetTextColor(dc, c);
        DrawTextW(
            dc,
            wide(text).as_ptr(),
            -1,
            r,
            align | 4 | 32 | 0x800 | 0x8000,
        );
    });
}
fn with_font<T>(dc: H, size: i32, weight: i32, face: &str, draw: impl FnOnce() -> T) -> T {
    unsafe {
        let f = CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide(face).as_ptr(),
        );
        let old = SelectObject(dc, f);
        SetBkMode(dc, 1);
        let result = draw();
        SelectObject(dc, old);
        DeleteObject(f);
        result
    }
}
// Measure and draw with the very same font and DPI mapping. Never ellipsize a clock.
pub fn clock_label(
    dc: H,
    elapsed: &str,
    total: &str,
    mut bounds: Rect,
    ink: u32,
    muted: u32,
) -> i32 {
    let full = wide(&format!("{elapsed} / {total}"));
    let elapsed = wide(elapsed);
    let flags = 32 | 0x800;
    for size in (8..=13).rev() {
        let used = with_font(dc, size, 500, "Segoe UI", || unsafe {
            let mut measured = Rect::default();
            DrawTextW(dc, full.as_ptr(), -1, &mut measured, flags | 0x400);
            let width = measured.w() + 2;
            if width <= bounds.w() || size == 8 {
                SetTextColor(dc, muted);
                DrawTextW(dc, full.as_ptr(), -1, &mut bounds, flags | 4);
                SetTextColor(dc, ink);
                DrawTextW(dc, elapsed.as_ptr(), -1, &mut bounds, flags | 4);
                Some(width)
            } else {
                None
            }
        });
        if let Some(width) = used {
            return width;
        }
    }
    unreachable!()
}
pub fn triangle(dc: H, pts: &[Point; 3], c: u32) {
    unsafe {
        let b = CreateSolidBrush(c);
        let old = SelectObject(dc, b);
        let pen = SelectObject(dc, GetStockObject(8));
        Polygon(dc, pts.as_ptr(), 3);
        SelectObject(dc, pen);
        SelectObject(dc, old);
        DeleteObject(b);
    }
}
pub fn paint(h: H, draw: impl FnOnce(H, Rect)) {
    unsafe {
        let r = area(h);
        if r.w() < 1 || r.h() < 1 {
            return;
        }
        let dc = GetDC(h);
        let mem = CreateCompatibleDC(dc);
        let bm = CreateCompatibleBitmap(dc, r.w(), r.h());
        let old = SelectObject(mem, bm);
        draw(mem, r);
        BitBlt(dc, 0, 0, r.w(), r.h(), mem, 0, 0, 0x00cc0020);
        SelectObject(mem, old);
        DeleteObject(bm);
        DeleteDC(mem);
        ReleaseDC(h, dc);
    }
}

pub fn paint_layered(h: H, draw_mask: impl FnOnce(H, Rect), blend: impl FnOnce(&mut [u32], Rect)) -> bool {
    let r = area(h);
    if r.w() < 1 || r.h() < 1 {
        return false;
    }
    unsafe {
        let dc = CreateCompatibleDC(0);
        if dc == 0 {
            return false;
        }
        let info = BitmapInfo {
            size: std::mem::size_of::<BitmapInfo>() as u32,
            width: r.w(),
            height: -r.h(),
            planes: 1,
            bits_per_pixel: 32,
            remaining: [0; 6],
        };
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(dc, &info, 0, &mut pixels, 0, 0);
        let mut updated = false;
        if bitmap != 0 {
            let previous = SelectObject(dc, bitmap);
            draw_mask(dc, r);
            GdiFlush();
            blend(std::slice::from_raw_parts_mut(pixels, (r.w() * r.h()) as usize), r);
            let size = Point { x: r.w(), y: r.h() };
            updated = UpdateLayeredWindow(h, 0, null(), &size, dc, &Point::default(), 0, &[0, 0, 255, 1], 2) != 0;
            SelectObject(dc, previous);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        updated
    }
}
/// Popup rows are `(id, label, checked)`. Id 0 is a separator. A `SUBMENU` row opens a submenu
/// titled by its label and every row up to the matching `SUBMENU_END` belongs to it. An id with
/// the `DISABLED` bit is greyed out; the bit is stripped, so a chosen id never carries it.
pub const SUBMENU: u32 = 0xffff_fffe;
pub const SUBMENU_END: u32 = 0xffff_fffd;
pub const DISABLED: u32 = 0x4000_0000;
/// Escapes `&` and turns the four-space gap before a shortcut into a tab so Windows right-aligns it.
pub fn popup_text(s: &str) -> String {
    s.replace('&', "&&").replace("    ", "\t")
}
pub fn popup(owner: H, p: Point, items: &[(u32, String, bool)]) -> u32 {
    unsafe {
        let root = CreatePopupMenu();
        let mut current = root;
        // (parent, title) of each submenu still being filled
        let mut open: Vec<(H, String)> = Vec::new();
        let close = |current: &mut H, open: &mut Vec<(H, String)>| {
            if let Some((parent, title)) = open.pop() {
                AppendMenuW(parent, 0x10, *current as usize, wide(&popup_text(&title)).as_ptr());
                *current = parent;
            }
        };
        for (id, s, on) in items {
            match *id {
                SUBMENU => {
                    open.push((current, s.clone()));
                    current = CreatePopupMenu();
                }
                SUBMENU_END => close(&mut current, &mut open),
                0 => {
                    AppendMenuW(current, 0x800, 0, null());
                }
                id => {
                    let flags = if id & DISABLED != 0 { 3 } else { 0 } | if *on { 8 } else { 0 };
                    AppendMenuW(current, flags, (id & !DISABLED) as usize, wide(&popup_text(s)).as_ptr());
                }
            }
        }
        while !open.is_empty() {
            close(&mut current, &mut open);
        }
        let result = TrackPopupMenu(root, 0x100 | 2, p.x, p.y, 0, owner, null());
        // destroying the root destroys the submenus attached to it
        DestroyMenu(root);
        result as u32
    }
}
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: isize, out: *mut *mut u16) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemFree(p: *mut std::ffi::c_void);
}
pub fn pictures_dir() -> Option<std::path::PathBuf> {
    // FOLDERID_Pictures
    known_folder(Guid(0x33e28130, 0x4e1e, 0x4676, [0x83, 0x5a, 0x98, 0x39, 0x5c, 0x3b, 0xc3, 0xbb]))
}
pub fn desktop_dir() -> Option<std::path::PathBuf> {
    // FOLDERID_Desktop
    known_folder(Guid(0xb4bfcc3a, 0xdb2c, 0x424c, [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41]))
}
/// The current user's Start menu Programs folder.
pub fn programs_dir() -> Option<std::path::PathBuf> {
    // FOLDERID_Programs
    known_folder(Guid(0xa77f5d77, 0x2e2b, 0x44c3, [0xa6, 0xa2, 0xab, 0xa6, 0x01, 0x05, 0x4a, 0x51]))
}
/// Native (64-bit) Program Files.
pub fn program_files_dir() -> Option<std::path::PathBuf> {
    // FOLDERID_ProgramFiles
    known_folder(Guid(0x905e63b6, 0xc1bf, 0x494e, [0xb2, 0x9c, 0x65, 0xb7, 0x32, 0xd3, 0xd2, 0x1a]))
}
fn known_folder(id: Guid) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let mut out: *mut u16 = null_mut();
        let hr = SHGetKnownFolderPath(&id, 0, 0, &mut out);
        if hr < 0 || out.is_null() {
            CoTaskMemFree(out.cast());
            return None;
        }
        let mut len = 0;
        while *out.add(len) != 0 {
            len += 1;
        }
        let path = std::ffi::OsString::from_wide(std::slice::from_raw_parts(out, len)).into();
        CoTaskMemFree(out.cast());
        Some(path)
    }
}
/// Paints any GDI/GDI+ drawing into a per-pixel-alpha layered window. The scene is drawn twice,
/// over white and over black; the difference gives each pixel's coverage, and the render over
/// black is already the premultiplied colour UpdateLayeredWindow expects.
pub fn paint_matte(h: H, draw: impl Fn(H, Rect)) -> bool {
    let white = std::cell::RefCell::new(Vec::new());
    paint_layered(
        h,
        |dc, r| {
            *white.borrow_mut() = render_pixels(r, |mem| {
                fill(mem, r, 0xffffff);
                draw(mem, r);
            });
            fill(dc, r, 0);
            draw(dc, r);
        },
        |pixels, _| {
            let white = white.borrow();
            if white.len() != pixels.len() {
                return;
            }
            for (p, w) in pixels.iter_mut().zip(white.iter()) {
                let channel = |v: u32, s: u32| (v >> s) & 255;
                let gap: u32 = [0, 8, 16]
                    .iter()
                    .map(|&s| channel(*w, s).saturating_sub(channel(*p, s)))
                    .sum();
                let alpha = 255 - (gap + 1) / 3;
                let c = |s: u32| channel(*p, s).min(alpha) << s;
                *p = alpha << 24 | c(16) | c(8) | c(0);
            }
        },
    )
}
/// Draws into a top-down 32-bit DIB of the given size and returns its pixels.
pub fn render_pixels(r: Rect, draw: impl FnOnce(H)) -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let dc = CreateCompatibleDC(0);
        if dc == 0 {
            return out;
        }
        let info = BitmapInfo {
            size: std::mem::size_of::<BitmapInfo>() as u32,
            width: r.w(),
            height: -r.h(),
            planes: 1,
            bits_per_pixel: 32,
            remaining: [0; 6],
        };
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(dc, &info, 0, &mut pixels, 0, 0);
        if bitmap != 0 {
            let previous = SelectObject(dc, bitmap);
            draw(dc);
            GdiFlush();
            out = std::slice::from_raw_parts(pixels as *const u32, (r.w() * r.h()) as usize).to_vec();
            SelectObject(dc, previous);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
    }
    out
}
/// Width in pixels of `text` on one line in the UI face, at a pixel font height.
pub fn text_width(text: &str, size: i32, weight: i32) -> i32 {
    unsafe {
        let dc = CreateCompatibleDC(0);
        let width = with_font(dc, size, weight, "Segoe UI", || {
            let mut measured = Rect::default();
            DrawTextW(dc, wide(text).as_ptr(), -1, &mut measured, 32 | 0x800 | 0x400);
            measured.w()
        });
        DeleteDC(dc);
        width
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    fn buf(parts: &[&str]) -> Vec<u16> {
        let mut v: Vec<u16> = parts.iter().flat_map(|p| p.encode_utf16().chain(Some(0))).collect();
        v.extend([0, 0, 0]);
        v
    }
    #[test]
    fn multi_select_buffer_parses_both_shapes() {
        assert_eq!(split_multi(&buf(&[r"C:\영상\a.mp4"])), [PathBuf::from(r"C:\영상\a.mp4")]);
        assert_eq!(
            split_multi(&buf(&[r"C:\영상", "a.mp4", "b 둘.mkv"])),
            [PathBuf::from(r"C:\영상\a.mp4"), PathBuf::from(r"C:\영상\b 둘.mkv")]
        );
        assert!(split_multi(&buf(&[])).is_empty());
    }
}
