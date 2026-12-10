//! The video playlist side panel: layout, hit testing and painting. The window itself and the
//! mouse handling live in `app.rs`.
use crate::{
    app::{name, rect},
    playlist::{Playlist, Source},
    theme::{
        ACCENT, BAR_TRACK, BLACK, BORDER_ALPHA, DETAIL, HOVER, INK, INK_MUTED, PANEL_WHITE_ALPHA, PLACEHOLDER, WHITE,
    },
    vector::Canvas,
    win::*,
};
use std::path::Path;

/// Header, row and footer heights, and the footer button's height and side/bottom margin (DIP).
pub const HEADER: i32 = 40;
pub const ROW: i32 = 30;
pub const FOOTER: i32 = 52;
const BUTTON: i32 = 36;
const MARGIN: i32 = 10;
/// Text inset inside the panel.
const PAD: i32 = 12;
/// The dashed `＋ 파일 추가` outline: the progress track colour.
const DASH: u32 = BAR_TRACK;
/// GDI+ cannot build an arc of zero size, so "square" corners use a half-pixel radius.
const SQUARE: f32 = 0.5;


/// The row painter shared by the side panel and the music card's list: rows `first..last` of a
/// list drawn `ROW` apart from `top`. The tint spans `left..right`; the index column starts at
/// `text` (all DIP).
pub struct Rows {
    pub left: i32,
    pub right: i32,
    pub text: i32,
    pub top: i32,
    pub first: usize,
    pub last: usize,
}

impl Rows {
    fn y(&self, i: usize) -> i32 {
        self.top + ((i - self.first) as i32) * ROW
    }
    /// The playing row's tint and marker bar, and the selected row's tint.
    pub fn fill(&self, v: &Canvas, list: &Playlist) {
        let (l, w) = (self.left as f32, (self.right - self.left) as f32);
        for i in self.first..self.last {
            let y = self.y(i) as f32;
            if list.current == Some(i) {
                v.rounded(l, y, w, ROW as f32, SQUARE, HOVER);
                v.rounded(l, y, 3., ROW as f32, SQUARE, ACCENT);
            } else if list.selected == Some(i) {
                v.rounded(l, y, w, ROW as f32, SQUARE, HOVER);
            }
        }
    }
    /// Each row's index (▶ on the playing row) and file name; call inside `scaled`.
    pub fn text(&self, dc: H, list: &Playlist, missing: &dyn Fn(&Path) -> bool) {
        let x = self.text;
        for i in self.first..self.last {
            let y = self.y(i);
            let gone = missing(&list.items[i]);
            let ink = |c: u32| if gone { PLACEHOLDER } else { c };
            let playing = list.current == Some(i);
            let (index, color) = if playing { ("▶".to_string(), ACCENT) } else { ((i + 1).to_string(), DETAIL) };
            label(dc, &index, rect(x, y, x + 14, y + ROW), 11, 400, ink(color), 2);
            label(dc, &name(&list.items[i]), rect(x + 22, y, self.right - PAD, y + ROW), 12, 400, ink(INK), 0);
        }
    }
}

pub struct ListLayout {
    /// panel rectangle in client pixels
    pub bounds: Rect,
    pub dpi: i32,
    /// index of the first visible row
    pub scroll: usize,
    /// a reorder in progress as (from, to): a line marks where the row would land
    pub moving: Option<(usize, usize)>,
}

/// The `＋ 파일 추가` buttons' label colour (the side panel footer and the card list row).
pub fn hint_ink() -> u32 {
    INK_MUTED
}
/// The `＋ 파일 추가` buttons' dashed outline (DIP): the straight stretches between the corner arcs.
pub fn dashed(v: &Canvas, r: Rect) {
    let (l, t, r, b) = (r.l as f32, r.t as f32, r.r as f32, r.b as f32);
    let mut x = l + 8.;
    while x < r - 8. {
        let len = 4f32.min(r - 8. - x);
        v.rounded(x, t, len, 1., SQUARE, DASH);
        v.rounded(x, b - 1., len, 1., SQUARE, DASH);
        x += 7.;
    }
    let mut y = t + 8.;
    while y < b - 8. {
        let len = 4f32.min(b - 8. - y);
        v.rounded(l, y, 1., len, SQUARE, DASH);
        v.rounded(r - 1., y, 1., len, SQUARE, DASH);
        y += 7.;
    }
}

impl ListLayout {
    /// The panel docked to the right edge: 36% of the client, between 240 and 420 DIP (never
    /// wider than the client itself), full height.
    pub fn side(client: Rect, dpi: u32) -> Self {
        let dpi = (dpi as i32).max(96);
        let client_dip = (client.w() * 96 + dpi / 2) / dpi;
        let dip = (client_dip * 36 / 100).clamp(240, 420).min(client_dip);
        let width = ((dip * dpi + 48) / 96).min(client.w());
        Self {
            bounds: rect(client.r - width, client.t, client.r, client.b),
            dpi,
            scroll: 0,
            moving: None,
        }
    }
    fn width(&self) -> i32 {
        (self.bounds.w() * 96 + self.dpi / 2) / self.dpi
    }
    fn height(&self) -> i32 {
        (self.bounds.h() * 96 + self.dpi / 2) / self.dpi
    }
    /// Converts panel-window pixels to panel DIP.
    pub fn local(&self, p: Point) -> Point {
        Point { x: p.x * 96 / self.dpi, y: p.y * 96 / self.dpi }
    }
    pub fn rows_visible(&self) -> usize {
        ((self.height() - HEADER - FOOTER).max(0) / ROW) as usize
    }
    /// The furthest the list can scroll for `len` items.
    pub fn max_scroll(&self, len: usize) -> usize {
        len.saturating_sub(self.rows_visible())
    }
    /// The absolute index of the row under a point in panel DIP, if the point is on a row slot.
    /// The slot may be past the end of the list; the caller checks the length.
    pub fn row_at(&self, p: Point) -> Option<usize> {
        if p.x < 0 || p.x >= self.width() || p.y < HEADER {
            return None;
        }
        let slot = ((p.y - HEADER) / ROW) as usize;
        (slot < self.rows_visible()).then_some(self.scroll + slot)
    }
    /// The footer's `＋ 파일 추가` button in panel DIP.
    pub fn add_button(&self) -> Rect {
        let b = self.height() - MARGIN;
        rect(MARGIN, b - BUTTON, self.width() - MARGIN, b)
    }
    pub fn draw(&self, dc: H, list: &Playlist, missing: &dyn Fn(&Path) -> bool) {
        let (w, h) = (self.width(), self.height());
        let last = list.items.len().min(self.scroll + self.rows_visible());
        let top = |i: usize| HEADER + ((i - self.scroll) as i32) * ROW;
        let button = self.add_button();
        let rows = Rows { left: 1, right: w, text: PAD, top: HEADER, first: self.scroll, last };
        if let Some(v) = Canvas::new(dc, self.dpi) {
            v.fill_alpha(0., 0., w as f32, h as f32, SQUARE, WHITE, PANEL_WHITE_ALPHA);
            v.fill_alpha(0., 0., 1., h as f32, SQUARE, BLACK, BORDER_ALPHA);
            rows.fill(&v, list);
            if let Some((from, to)) = self.moving.filter(|(from, to)| from != to) {
                if (self.scroll..=last).contains(&to) {
                    let edge = if to < from { top(to) } else { top(to) + ROW };
                    v.rounded(1., (edge - 1) as f32, (w - 1) as f32, 2., SQUARE, ACCENT);
                }
            }
            dashed(&v, button);
        }
        scaled(dc, self.dpi, || {
            let title = crate::strings::playlist();
            let count = crate::strings::list_count(list.items.len());
            let size_px = |s: i32| (s * self.dpi + 48) / 96;
            let measure = |text: &str, weight: i32| text_width(text, size_px(12), weight) * 96 / self.dpi + 2;
            let (tw, cw) = (measure(title, 600), measure(&count, 400));
            let head = |l: i32, r: i32| rect(l, 0, r, 36);
            label(dc, title, head(PAD, PAD + tw), 12, 600, INK, 0);
            label(dc, &count, head(PAD + tw, PAD + tw + cw), 12, 400, INK_MUTED, 0);
            if let Source::Folder(dir) = &list.source {
                let folder = format!("📁 {}", name(dir));
                label(dc, &folder, head(PAD + tw + cw + 8, w - PAD), 12, 400, INK_MUTED, 2);
            }
            if list.items.is_empty() {
                label(dc, crate::strings::list_empty(), rect(0, HEADER, w, h - FOOTER), 12, 400, PLACEHOLDER, 1);
            }
            rows.text(dc, list, missing);
            label(dc, crate::strings::add_files_or_drop(), button, 11, 400, hint_ink(), 1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn client(w: i32, h: i32, dpi: i32) -> Rect {
        rect(0, 0, w * dpi / 96, h * dpi / 96)
    }
    #[test]
    fn side_width_clamped() {
        for dpi in [96, 144, 192] {
            let width = |w: i32| ListLayout::side(client(w, 540, dpi), dpi as u32).bounds.w() * 96 / dpi;
            assert_eq!(width(960), 345, "36% of 960 at {dpi}");
            assert_eq!(width(500), 240, "never below 240 at {dpi}");
            assert_eq!(width(1920), 420, "never above 420 at {dpi}");
            let l = ListLayout::side(client(960, 540, dpi), dpi as u32);
            let c = client(960, 540, dpi);
            assert_eq!((l.bounds.r, l.bounds.t, l.bounds.b), (c.r, 0, c.b), "right edge, full height");
        }
        // a window narrower than the minimum is covered, never overflowed
        let l = ListLayout::side(client(200, 300, 96), 96);
        assert_eq!((l.bounds.l, l.bounds.r), (0, 200));
    }
    #[test]
    fn row_hit_with_scroll() {
        let mut l = ListLayout::side(client(960, 540, 96), 96);
        // 540 - 40 header - 52 footer = 448 DIP = 14 rows of 30
        assert_eq!(l.rows_visible(), 14);
        let at = |l: &ListLayout, y: i32| l.row_at(Point { x: 50, y });
        assert_eq!(at(&l, 39), None, "the header is not a row");
        assert_eq!(at(&l, 40), Some(0));
        assert_eq!(at(&l, 69), Some(0));
        assert_eq!(at(&l, 70), Some(1));
        assert_eq!(at(&l, 40 + 14 * 30 - 1), Some(13));
        assert_eq!(at(&l, 40 + 14 * 30), None, "the footer is not a row");
        l.scroll = 5;
        assert_eq!(at(&l, 40), Some(5), "scroll gives absolute indices");
        assert_eq!(at(&l, 70), Some(6));
        assert_eq!(l.row_at(Point { x: -1, y: 50 }), None);
        assert_eq!(l.row_at(Point { x: 345, y: 50 }), None);
        // rows_visible does not depend on DPI
        let hi = ListLayout::side(client(960, 540, 192), 192);
        assert_eq!(hi.rows_visible(), 14);
    }
}
