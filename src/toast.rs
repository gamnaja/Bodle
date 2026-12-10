//! The top-centre toast (a white 줍줍 message box): a per-pixel-alpha layered child that never takes focus or clicks.
use crate::{
    app::{native_window, rect},
    theme::{BLACK, BORDER_ALPHA, CARD, CARD_RADIUS, INK, SHADOW_ALPHA},
    vector::Canvas,
    win::*,
};

/// Distance from the top of the client, pill height and side padding (DIP).
pub const TOP: i32 = 14;
pub const HEIGHT: i32 = 30;
pub const PAD: i32 = 14;
/// Text size in px at 96 DPI.
const FONT: f32 = 12.5;

pub struct Toast {
    pub window: H,
    text: String,
    visible: bool,
}

fn px(n: i32, dpi: i32) -> i32 {
    (n * dpi + 48) / 96
}
fn font(dpi: i32) -> i32 {
    (FONT * dpi as f32 / 96.).round() as i32
}
/// The pill rectangle in client pixels for text of the given pixel width: centred, `TOP` from the
/// top, padded on both sides, and never wider than the client minus `TOP` on each side.
pub fn pill(client: Rect, dpi: i32, text_width: i32) -> Rect {
    let width = (text_width + 2 * px(PAD, dpi)).min((client.w() - 2 * px(TOP, dpi)).max(px(HEIGHT, dpi)));
    let left = (client.w() - width) / 2;
    let top = px(TOP, dpi);
    rect(left, top, left + width, top + px(HEIGHT, dpi))
}

impl Toast {
    pub fn new(parent: H) -> Result<Self, String> {
        // STATIC answers WM_NCHITTEST with HTTRANSPARENT; the ex-styles add layered, click-through
        // and no-activate on top of that.
        let window = native_window("STATIC", "", 0x40000000 | 0x06000000, parent, 0, 0, 0, 0)?;
        unsafe {
            const LAYERED: i32 = 0x80000;
            const TRANSPARENT: i32 = 0x20;
            const NOACTIVATE: i32 = 0x08000000;
            let style = GetWindowLongW(window, -20);
            SetWindowLongW(window, -20, style | LAYERED | TRANSPARENT | NOACTIVATE);
        }
        Ok(Self { window, text: String::new(), visible: false })
    }
    #[cfg(test)]
    pub fn visible(&self) -> bool {
        self.visible
    }
    #[cfg(test)]
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn show(&mut self, text: &str, parent_client: Rect, dpi: i32) {
        self.text = text.to_string();
        self.visible = true;
        self.place(parent_client, dpi);
    }
    /// Re-measures, moves and repaints the pill (also after the parent was resized).
    pub fn place(&self, parent_client: Rect, dpi: i32) {
        if !self.visible {
            return;
        }
        let dpi = dpi.max(96);
        let r = pill(parent_client, dpi, text_width(&self.text, font(dpi), 600));
        unsafe {
            SetWindowPos(self.window, 0, r.l, r.t, r.w(), r.h(), 0x10);
        }
        let drawn = paint_matte(self.window, |dc, r| {
            if let Some(v) = Canvas::new(dc, dpi) {
                let (w, h) = (r.w() as f32 * 96. / dpi as f32, r.h() as f32 * 96. / dpi as f32);
                // the soft shadow 1 DIP down, a hairline, then the white card
                v.fill_alpha(0., 1., w, h - 1., CARD_RADIUS, BLACK, SHADOW_ALPHA);
                v.fill_alpha(0., 0., w, h - 1., CARD_RADIUS, BLACK, BORDER_ALPHA);
                v.rounded(1., 1., w - 2., h - 3., CARD_RADIUS - 1., CARD);
            }
            let text = rect(px(PAD, dpi), 0, r.w() - px(PAD, dpi), r.h() - px(1, dpi));
            label(dc, &self.text, text, font(dpi), 600, INK, 1);
        });
        // a layered window shows nothing until its first UpdateLayeredWindow
        if drawn {
            unsafe {
                ShowWindow(self.window, 8);
            }
        }
    }
    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            unsafe {
                ShowWindow(self.window, 0);
            }
        }
    }
}
impl Drop for Toast {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "user32")]
    extern "system" {
        fn ChildWindowFromPointEx(parent: H, p: Point, flags: u32) -> H;
    }
    #[test]
    fn pill_is_centred_14_from_top_30_high() {
        for dpi in [96, 144, 192] {
            let client = rect(0, 0, 960 * dpi / 96, 540 * dpi / 96);
            let r = pill(client, dpi, 100);
            assert_eq!(r.t, 14 * dpi / 96);
            assert_eq!(r.h(), 30 * dpi / 96);
            assert_eq!(r.w(), 100 + 2 * (14 * dpi / 96));
            assert_eq!(r.l, client.w() - r.r, "centred at {dpi}");
        }
        // long text stays inside the client
        let client = rect(0, 0, 300, 200);
        let r = pill(client, 96, 5000);
        assert!(r.l >= 14 && r.r <= 286);
    }
    #[test]
    fn toast_shows_without_taking_clicks_or_focus() {
        let _runtime = crate::vector::GraphicsRuntime::start().unwrap();
        let parent = native_window("STATIC", "", 0x06000000, 0, 0, 0, 640, 360).unwrap();
        let client = area(parent);
        let mut t = Toast::new(parent).unwrap();
        t.show("다음: 여행 브이로그 4화.mp4", client, 96);
        assert!(t.visible() && t.text().starts_with("다음"));
        let style = unsafe { GetWindowLongW(t.window, -20) };
        assert_eq!(style & 0x08000020, 0x08000020, "no-activate and click-through");
        assert_ne!(unsafe { GetWindowLongW(t.window, -16) } & 0x10000000, 0, "the first paint showed it");
        let w = window_rect(t.window);
        let mut origin = Point { x: w.l, y: w.t };
        unsafe { ScreenToClient(parent, &mut origin) };
        let want = pill(client, 96, text_width(t.text(), 13, 600));
        assert_eq!((origin.x, origin.y, w.w(), w.h()), (want.l, want.t, want.w(), want.h()));
        // the system's child hit test passes over the toast, and finds it once click-through is off
        let inside = Point { x: want.l + want.w() / 2, y: want.t + 15 };
        let hit = || unsafe { ChildWindowFromPointEx(parent, inside, 0) };
        assert_ne!(hit(), t.window, "clicks fall through to what is underneath");
        unsafe { SetWindowLongW(t.window, -20, style & !0x20) };
        assert_eq!(hit(), t.window, "control: without the style it would take the click");
        unsafe { SetWindowLongW(t.window, -20, style) };
        t.hide();
        assert!(!t.visible());
        assert_eq!(unsafe { GetWindowLongW(t.window, -16) } & 0x10000000, 0);
        // showing again re-measures for the new text
        t.show("1.5배", client, 96);
        assert!(window_rect(t.window).w() < w.w());
        drop(t);
        unsafe { DestroyWindow(parent) };
    }
}
