//! Fullscreen top bar: the file name and the window buttons, floating over the video while the
//! pointer is at the top edge (fullscreen has no title bar of its own).
use crate::{
    app::rect,
    theme::{DANGER, OVERLAY_BASE as BASE, OVERLAY_MUTED as MUTED, OVERLAY_TEXT as TEXT, PANEL_ALPHA, WHITE},
    win::*,
};

const RADIUS: f32 = 12.;
const BUTTON: i32 = 36;
const PAD: i32 = 4;

/// Panel height and its inset from the left, top and right edges of the client (DIP).
pub const HEIGHT: i32 = 40;
pub const INSET: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopAction {
    Minimize,
    Restore,
    Close,
}

#[derive(Clone, Copy)]
pub struct Layout {
    /// panel rectangle in client pixels
    pub bounds: Rect,
    pub dpi: i32,
    /// panel width in DIP
    pub width: i32,
}
impl Layout {
    pub fn new(client: Rect, dpi: u32) -> Self {
        let dpi = (dpi as i32).max(96);
        let px = |n: i32| (n * dpi + 48) / 96;
        let (l, t) = (px(INSET), px(INSET));
        let bounds = rect(l, t, (client.w() - px(INSET)).max(l), t + px(HEIGHT));
        Self { bounds, dpi, width: (bounds.w() * 96 + dpi / 2) / dpi }
    }
    /// Converts top-bar-window pixels to panel DIP.
    pub fn local(&self, p: Point) -> Point {
        Point { x: p.x * 96 / self.dpi, y: p.y * 96 / self.dpi }
    }
    /// Minimize, Restore (leave fullscreen), Close from left to right at the panel's right end.
    pub(crate) fn buttons(&self) -> Vec<(TopAction, Rect)> {
        let r = self.width - PAD;
        [TopAction::Minimize, TopAction::Restore, TopAction::Close]
            .into_iter()
            .enumerate()
            .map(|(i, a)| {
                let right = r - (2 - i as i32) * BUTTON;
                (a, rect(right - BUTTON, PAD, right, HEIGHT - PAD))
            })
            .collect()
    }
    /// The file name's box: from the left padding to just before the buttons.
    pub fn name_bounds(&self) -> Rect {
        let first = self.width - PAD - 3 * BUTTON;
        rect(14, 0, (first - 8).max(15), HEIGHT)
    }
    pub fn hit(&self, p: Point) -> Option<TopAction> {
        if p.x < 0 || p.x >= self.width || p.y < 0 || p.y >= HEIGHT {
            return None;
        }
        self.buttons()
            .into_iter()
            .find(|(_, r)| r.contains(p.x, p.y))
            .map(|(a, _)| a)
    }
    /// Paints the panel in panel DIP (see `paint_matte`).
    pub fn draw(&self, dc: H, name: &str, hover: Option<TopAction>) {
        let buttons = self.buttons();
        if let Some(v) = crate::vector::Canvas::new(dc, self.dpi) {
            v.fill_alpha(0., 0., self.width as f32, HEIGHT as f32, RADIUS, BASE, PANEL_ALPHA);
            for &(a, r) in &buttons {
                if hover == Some(a) {
                    // Close turns red like a window's own close button; the others get a soft chip
                    let (c, alpha) = if a == TopAction::Close { (DANGER, 230) } else { (WHITE, 36) };
                    v.fill_alpha(r.l as f32, r.t as f32, r.w() as f32, r.h() as f32, 8., c, alpha);
                }
            }
        }
        scaled(dc, self.dpi, || {
            label(dc, name, self.name_bounds(), 13, 600, TEXT, 0);
            for &(a, r) in &buttons {
                let glyph = match a {
                    TopAction::Minimize => '\u{E921}',
                    TopAction::Restore => '\u{E73F}',
                    TopAction::Close => '\u{E8BB}',
                };
                symbol(dc, glyph, r, 12, if hover == Some(a) { WHITE } else { MUTED });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TopAction::*;

    fn layout(width: i32, dpi: i32) -> Layout {
        Layout::new(rect(0, 0, width * dpi / 96, 600 * dpi / 96), dpi as u32)
    }
    fn centre(r: Rect) -> Point {
        Point { x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 }
    }

    #[test]
    fn panel_sits_at_the_top_inset() {
        for dpi in [96, 144, 192] {
            let l = layout(960, dpi);
            let px = |n: i32| (n * dpi + 48) / 96;
            assert_eq!(l.bounds.l, px(INSET), "{dpi}");
            assert_eq!(l.bounds.t, px(INSET));
            assert_eq!(l.bounds.h(), px(HEIGHT));
            assert_eq!(l.bounds.r, 960 * dpi / 96 - px(INSET));
            assert_eq!(l.width, 960 - 2 * INSET);
        }
    }

    #[test]
    fn buttons_are_right_aligned_and_reachable() {
        for dpi in [96, 144] {
            for width in [320, 640, 1920] {
                let l = layout(width, dpi);
                let b = l.buttons();
                assert_eq!(b.iter().map(|(a, _)| *a).collect::<Vec<_>>(), [Minimize, Restore, Close], "{width}");
                assert!(b[2].1.r <= l.width && b[2].1.r >= l.width - 8, "close at the right edge, {width}");
                for (i, (a, r)) in b.iter().enumerate() {
                    assert_eq!(l.hit(centre(*r)), Some(*a), "{a:?} at {width} DIP, {dpi} dpi");
                    assert!(r.l >= 0 && r.t >= 0 && r.b <= HEIGHT, "{a:?} on the panel");
                    for (_, s) in &b[i + 1..] {
                        assert!(r.r <= s.l, "{a:?} overlaps at {width}");
                    }
                }
                // the name takes the rest and is not a button
                let name = l.name_bounds();
                assert!(name.r <= b[0].1.l && name.l > 0 && name.w() > 0, "{width}");
                assert_eq!(l.hit(centre(name)), None);
            }
        }
    }

    #[test]
    fn hit_is_none_off_the_panel() {
        let l = layout(960, 96);
        let close = l.buttons()[2].1;
        assert_eq!(l.hit(Point { x: close.l + 2, y: -1 }), None);
        assert_eq!(l.hit(Point { x: close.l + 2, y: HEIGHT }), None);
        assert_eq!(l.hit(Point { x: l.width, y: HEIGHT / 2 }), None);
    }

    #[test]
    fn local_converts_pixels_to_dip() {
        let l = layout(960, 144);
        assert_eq!(l.local(Point { x: 150, y: 30 }), Point { x: 100, y: 20 });
    }
}
