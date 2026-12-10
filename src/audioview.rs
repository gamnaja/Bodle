//! The music window: a borderless card (default) or a thin strip. Layout, hit testing and
//! painting live here; the window style switching and the mouse handling live in `app.rs`.
use crate::{
    app::{rect, timestamp},
    listview::{self, Rows},
    playlist::Playlist,
    settings::Shape,
    theme::{
        ACCENT, ART_END, BAR_TRACK, BLACK, BORDER_ALPHA, BUTTON_INK, BUTTON_RADIUS, HOVER, INK, INK_MUTED, PLACEHOLDER,
        SHELL, WHITE,
    },
    vector::Canvas,
    win::*,
};
use std::{cell::RefCell, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioAction {
    Fold,
    Pin,
    Close,
    Prev,
    Play,
    Next,
    Volume,
    List,
    Seek,
    /// a visible row slot of the card list (0 is the top visible row)
    Row(usize),
    /// the `＋ 파일 추가` row under the card list
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioLayout {
    pub shape: Shape,
    pub dpi: i32,
    /// rows in the card list; 0 while the list is closed
    pub list_rows: usize,
}

thread_local! {
    /// The music window's layout while it shows; `procedure` reads it for WM_NCHITTEST.
    pub static DRAG_HIT: RefCell<Option<AudioLayout>> = const { RefCell::new(None) };
}

pub struct AudioDisplay<'a> {
    pub title: &'a str,
    pub time: f64,
    pub duration: f64,
    pub paused: bool,
    pub silent: bool,
    pub pinned: bool,
    pub list_open: bool,
    /// an album-art window covers the art square, so no placeholder is painted there
    pub art: bool,
    pub hover: Option<AudioAction>,
    pub list: &'a Playlist,
    pub scroll: usize,
    pub missing: &'a dyn Fn(&Path) -> bool,
}

/// Card and strip sizes (DIP).
const CARD: Point = Point { x: 230, y: 340 };
const STRIP: Point = Point { x: 360, y: 70 };
/// The list under the card or the strip: a divider at the shape's bottom edge, rows from
/// `ROWS_GAP` below it, at most `MAX_ROWS` visible, and `LIST_EXTRA` DIP (gap plus bottom
/// padding) on top of the rows.
const ROWS_GAP: i32 = 6;
pub const MAX_ROWS: usize = 8;
const LIST_EXTRA: i32 = 12;
/// The list's `＋ 파일 추가` row under the rows (DIP).
const ADD_ROW: i32 = 30;
/// GDI+ cannot build an arc of zero size, so "square" corners use a half-pixel radius.
const SQUARE: f32 = 0.5;

impl AudioLayout {
    fn card(&self) -> bool {
        self.shape == Shape::Card
    }
    /// The card or strip without its list.
    fn base(&self) -> Point {
        if self.card() {
            CARD
        } else {
            STRIP
        }
    }
    /// The divider line between the card or strip and its list.
    fn divider(&self) -> i32 {
        self.base().y
    }
    /// The first list row's top edge.
    fn rows_top(&self) -> i32 {
        self.divider() + ROWS_GAP
    }
    /// Visible rows of the list.
    pub fn rows_visible(&self) -> usize {
        self.list_rows.min(MAX_ROWS)
    }
    pub fn size(&self) -> Point {
        let base = self.base();
        if self.list_rows > 0 {
            Point { x: base.x, y: base.y + LIST_EXTRA + listview::ROW * self.rows_visible() as i32 + ADD_ROW }
        } else {
            base
        }
    }
    pub fn art(&self) -> Rect {
        if self.card() {
            rect(12, 34, 218, 240)
        } else {
            rect(10, 10, 48, 48)
        }
    }
    fn art_radius(&self) -> f32 {
        if self.card() {
            10.
        } else {
            9.
        }
    }
    /// The seek rail as (left, right, top), 3 DIP high.
    fn rail(&self) -> (i32, i32, i32) {
        if self.card() {
            (12, 218, 292)
        } else {
            (10, 350, 63)
        }
    }
    /// Seek position for a pointer at `x` DIP, clamped to the rail.
    pub fn seek_fraction(&self, x: f64) -> f64 {
        let (l, r, _) = self.rail();
        ((x - l as f64) / (r - l) as f64).clamp(0., 1.)
    }
    /// The play disc's centre and radius.
    fn disc(&self) -> (f32, f32, f32) {
        if self.card() {
            (115., 316., 16.)
        } else {
            (227., 29., 15.)
        }
    }
    pub fn buttons(&self) -> Vec<(AudioAction, Rect)> {
        use AudioAction::*;
        let (l, r, t) = self.rail();
        // the rail's hit band is wider than the 3 DIP line so it is easy to grab
        let seek = rect(l - 6, t - 6, r + 6, t + 7);
        let mut items = self.shape_buttons(seek);
        if self.rows_visible() > 0 {
            let top = self.rows_top() + listview::ROW * self.rows_visible() as i32;
            items.push((Add, rect(12, top + 2, self.base().x - 12, top + ADD_ROW - 2)));
        }
        items
    }
    fn shape_buttons(&self, seek: Rect) -> Vec<(AudioAction, Rect)> {
        use AudioAction::*;
        if self.card() {
            let top = |a, l: i32| (a, rect(l, 8, l + 22, 28));
            let control = |a, cx: i32| (a, rect(cx - 12, 304, cx + 12, 328));
            vec![
                top(Fold, 148),
                top(Pin, 172),
                top(Close, 196),
                (Seek, seek),
                control(Volume, 24),
                control(Prev, 71),
                (Play, rect(99, 300, 131, 332)),
                control(Next, 159),
                control(List, 206),
            ]
        } else {
            let small = |a, l: i32| (a, rect(l, 19, l + 20, 39));
            vec![
                (Prev, rect(188, 17, 208, 41)),
                (Play, rect(212, 14, 242, 44)),
                (Next, rect(244, 17, 264, 41)),
                small(List, 270),
                small(Fold, 290),
                small(Pin, 310),
                small(Close, 330),
                (Seek, rect(4, 56, 356, 70)),
            ]
        }
    }
    /// Where the title goes; the strip's runs from the art to Prev.
    pub fn title(&self) -> Rect {
        if self.card() {
            rect(12, 247, 218, 267)
        } else {
            rect(58, 11, 182, 29)
        }
    }
    /// The open list's area, from the divider to the bottom edge: a drop there appends.
    pub fn in_list(&self, p: Point) -> bool {
        self.rows_visible() > 0 && p.x >= 0 && p.x < self.base().x && p.y >= self.divider() && p.y < self.size().y
    }
    /// The action under a point in window DIP, or `None` for the places that drag the window
    /// (the art, the text and empty space).
    pub fn hit(&self, p: Point) -> Option<AudioAction> {
        if let Some((a, _)) = self.buttons().into_iter().find(|(_, r)| r.contains(p.x, p.y)) {
            return Some(a);
        }
        let rows = self.rows_visible() as i32;
        let (top, bottom) = (self.rows_top(), self.rows_top() + rows * listview::ROW);
        if p.x >= 0 && p.x < self.base().x && p.y >= top && p.y < bottom {
            return Some(AudioAction::Row(((p.y - top) / listview::ROW) as usize));
        }
        None
    }
    pub fn draw(&self, dc: H, s: &AudioDisplay) {
        use AudioAction::*;
        let size = self.size();
        let art = self.art();
        let hot = |a| s.hover == Some(a);
        let ink = |_| BUTTON_INK;
        let items = self.buttons();
        let (cx, cy, radius) = self.disc();
        let rows = self.rows_visible();
        let last = s.list.items.len().min(s.scroll + rows);
        let (width, rows_top) = (self.base().x, self.rows_top());
        let list = Rows { left: 0, right: width, text: 12, top: rows_top, first: s.scroll, last };
        if let Some(v) = Canvas::new(dc, self.dpi) {
            v.rounded(0., 0., size.x as f32, size.y as f32, SQUARE, SHELL);
            if !s.art {
                let (l, t) = (art.l as f32, art.t as f32);
                v.gradient(l, t, art.w() as f32, art.h() as f32, self.art_radius(), ACCENT, ART_END);
            }
            // a hovered plain (icon) button gets the 줍줍 hover tint behind its glyph
            if let Some(&(_, b)) = items.iter().find(|&&(a, _)| {
                hot(a) && matches!(a, Fold | Pin | Close | Prev | Next | List | Volume)
            }) {
                v.rounded(b.l as f32, b.t as f32, b.w() as f32, b.h() as f32, BUTTON_RADIUS, HOVER);
            }
            let (l, r, t) = self.rail();
            let fraction = if s.duration > 0. { (s.time / s.duration).clamp(0., 1.) } else { 0. };
            let tip = l as f32 + ((r - l) as f64 * fraction) as f32;
            v.rounded(l as f32, t as f32, (r - l) as f32, 3., 1.5, BAR_TRACK);
            v.rounded(l as f32, t as f32, tip - l as f32, 3., 1.5, ACCENT);
            if hot(Seek) {
                v.disc(tip, t as f32 + 1.5, 5., ACCENT);
            }
            v.disc(cx, cy, radius, ACCENT);
            // the bar's play mark, scaled from its 14 DIP disc
            let k = radius / 14.;
            if s.paused {
                v.play(cx + 0.5, cy, 0.8 * k, WHITE);
            } else {
                for offset in [-4.2, 1.2] {
                    v.rounded(cx + offset * k, cy - 5.5 * k, 3. * k, 11. * k, 1.2, WHITE);
                }
            }
            if rows > 0 {
                v.fill_alpha(0., self.divider() as f32, width as f32, 1., SQUARE, BLACK, BORDER_ALPHA);
                list.fill(&v, s.list);
            }
            if let Some(&(_, r)) = items.iter().find(|b| b.0 == Add) {
                if hot(Add) {
                    v.rounded(r.l as f32, r.t as f32, r.w() as f32, r.h() as f32, 6., HOVER);
                }
                listview::dashed(&v, r);
            }
        }
        scaled(dc, self.dpi, || {
            if !s.art {
                label(dc, "♪", art, if self.card() { 42 } else { 17 }, 400, WHITE, 1);
            }
            let clock = format!("{} / {}", timestamp(s.time), timestamp(s.duration));
            let (title, time, size) = if self.card() {
                (self.title(), rect(12, 267, 218, 283), 13)
            } else {
                (self.title(), rect(58, 29, 182, 45), 13)
            };
            label(dc, s.title, title, size, 600, INK, 0);
            label(dc, &clock, time, 11, 400, INK_MUTED, 0);
            let glyph = |g: char, r: Rect, c: u32, px: i32| symbol(dc, g, r, px, c);
            for &(action, r) in &items {
                let small = if self.card() { 12 } else { 13 };
                match action {
                    Fold => glyph(if self.card() { '\u{E73F}' } else { '\u{E740}' }, r, ink(action), small),
                    Pin => glyph('\u{E718}', r, if s.pinned { ACCENT } else { ink(action) }, small),
                    Close => glyph('\u{E8BB}', r, ink(action), small),
                    Prev => glyph('\u{E892}', r, ink(action), 14),
                    Next => glyph('\u{E893}', r, ink(action), 14),
                    List => glyph('\u{E8FD}', r, if s.list_open { ACCENT } else { ink(action) }, 14),
                    Volume => glyph(if s.silent { '\u{E74F}' } else { '\u{E767}' }, r, ink(action), 14),
                    _ => {}
                }
            }
            if rows > 0 {
                if s.list.items.is_empty() {
                    let r = rect(0, rows_top, width, rows_top + listview::ROW);
                    label(dc, crate::strings::list_empty(), r, 12, 400, PLACEHOLDER, 1);
                }
                list.text(dc, s.list, s.missing);
            }
            if let Some(&(_, r)) = items.iter().find(|b| b.0 == Add) {
                label(dc, crate::strings::add_files(), r, 11, 400, listview::hint_ink(), 1);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(rows: usize) -> AudioLayout {
        AudioLayout { shape: Shape::Card, dpi: 96, list_rows: rows }
    }
    fn strip() -> AudioLayout {
        AudioLayout { shape: Shape::Strip, dpi: 96, list_rows: 0 }
    }
    fn centre(r: Rect) -> Point {
        Point { x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 }
    }
    fn at(x: i32, y: i32) -> Point {
        Point { x, y }
    }
    /// Every button's centre maps back to it and no two buttons overlap or leave the window.
    fn check_buttons(l: &AudioLayout) {
        let size = l.size();
        let items = l.buttons();
        for (i, &(a, r)) in items.iter().enumerate() {
            assert_eq!(l.hit(centre(r)), Some(a), "{a:?} at {r:?}");
            assert!(r.l >= 0 && r.t >= 0 && r.r <= size.x && r.b <= size.y, "{a:?} off the window");
            for &(b, s) in &items[i + 1..] {
                let apart = r.r <= s.l || s.r <= r.l || r.b <= s.t || s.b <= r.t;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn card_and_strip_sizes() {
        assert_eq!(card(0).size(), at(230, 340));
        assert_eq!(card(3).size(), at(230, 472), "three rows and the add row");
        assert_eq!(card(20).size(), at(230, 622), "eight rows show, the rest scroll");
        assert_eq!(strip().size(), at(360, 70));
        assert_eq!(card(0).art(), rect(12, 34, 218, 240));
        assert_eq!(strip().art(), rect(10, 10, 48, 48));
        // the DPI does not change the DIP layout
        assert_eq!(AudioLayout { dpi: 144, ..card(3) }.size(), at(230, 472));
    }

    #[test]
    fn card_hits() {
        use AudioAction::*;
        let l = card(0);
        check_buttons(&l);
        let found: Vec<_> = l.buttons().iter().map(|b| b.0).collect();
        for a in [Fold, Pin, Close, Prev, Play, Next, Volume, List, Seek] {
            assert!(found.contains(&a), "{a:?} on the card");
        }
        assert_eq!(l.hit(at(115, 316)), Some(Play));
        assert_eq!(l.hit(at(206, 316)), Some(List));
        assert_eq!(l.hit(at(24, 316)), Some(Volume));
        assert_eq!(l.hit(at(115, 293)), Some(Seek));
        // the top row is right-aligned: Fold, Pin, Close
        let x = |a| l.buttons().into_iter().find(|b| b.0 == a).unwrap().1.l;
        assert!(x(Fold) < x(Pin) && x(Pin) < x(Close));
        // the art, the title and the empty corners drag the window
        assert_eq!(l.hit(centre(l.art())), None);
        assert_eq!(l.hit(at(60, 256)), None);
        assert_eq!(l.hit(at(20, 16)), None);
        // no rows while the list is closed
        assert_eq!(l.hit(at(100, 360)), None);
        let open = card(3);
        check_buttons(&open);
        assert_eq!(open.hit(at(100, 346)), Some(Row(0)));
        assert_eq!(open.hit(at(100, 346 + 75)), Some(Row(2)));
        assert_eq!(open.hit(at(100, 343)), None, "the divider gap is not a row");
        assert_eq!(open.hit(at(100, 346 + 90)), None, "past the last row");
        let long = card(20);
        assert_eq!(long.hit(at(100, 346 + 7 * 30 + 5)), Some(Row(7)));
        assert_eq!(long.hit(at(100, 346 + 8 * 30 + 3)), Some(Add), "the add row sits under the rows");
        // the add row: only while the list is open, right under the last visible row
        assert!(!l.buttons().iter().any(|b| b.0 == Add));
        assert_eq!(open.hit(at(115, 346 + 90 + 15)), Some(Add));
        assert_eq!(open.hit(at(115, 346 + 90 + 29)), None, "below the dashed box");
        let add = open.buttons().into_iter().find(|b| b.0 == Add).unwrap().1;
        assert_eq!(add.t, 346 + 90 + 2);
        assert_eq!(add.b + 2 + 6, open.size().y, "a 30 DIP row and the bottom padding");
    }

    #[test]
    fn list_area_takes_drops() {
        // drops append below the divider while the list is open, and nowhere else
        let open = card(3);
        assert!(open.in_list(at(100, 340)));
        assert!(open.in_list(at(100, 346 + 45)));
        assert!(open.in_list(at(5, open.size().y - 1)), "the add row and the padding count");
        assert!(!open.in_list(at(100, 339)), "the card above the divider");
        assert!(!open.in_list(at(100, open.size().y)));
        assert!(!card(0).in_list(at(100, 339)));
        assert!(!card(0).in_list(at(100, 341)), "no list while it is closed");
        assert!(!strip().in_list(at(100, 50)));
    }

    #[test]
    fn strip_list_drops_below_the_strip() {
        use AudioAction::*;
        let l = AudioLayout { list_rows: 3, ..strip() };
        assert_eq!(l.size(), at(360, 70 + 12 + 90 + 30), "same width, the list below");
        check_buttons(&l);
        // the strip's own buttons do not move
        for (a, r) in strip().buttons() {
            assert_eq!(l.hit(centre(r)), Some(a), "{a:?}");
        }
        assert_eq!(l.hit(at(100, 76)), Some(Row(0)));
        assert_eq!(l.hit(at(300, 76 + 65)), Some(Row(2)));
        assert_eq!(l.hit(at(100, 73)), None, "the divider gap is not a row");
        let add = l.buttons().into_iter().find(|b| b.0 == Add).unwrap().1;
        assert_eq!(add, rect(12, 76 + 90 + 2, 348, 76 + 90 + 28));
        assert!(l.in_list(at(100, 70)));
        assert!(l.in_list(at(355, l.size().y - 1)));
        assert!(!l.in_list(at(100, 69)), "the strip above the divider");
        assert_eq!(AudioLayout { list_rows: 20, ..strip() }.rows_visible(), MAX_ROWS);
    }

    #[test]
    fn strip_hits() {
        use AudioAction::*;
        let l = strip();
        check_buttons(&l);
        let found: Vec<_> = l.buttons().iter().map(|b| b.0).collect();
        for a in [Fold, Pin, Close, Prev, Play, Next, List, Seek] {
            assert!(found.contains(&a), "{a:?} on the strip");
        }
        assert!(!found.contains(&Volume), "the strip has no speaker");
        // Prev, Play, Next, then List, Unfold, Pin, Close at the right
        let x = |a| l.buttons().into_iter().find(|b| b.0 == a).unwrap().1.l;
        let order = [Prev, Play, Next, List, Fold, Pin, Close];
        for pair in order.windows(2) {
            assert!(x(pair[0]) < x(pair[1]), "{:?} before {:?}", pair[0], pair[1]);
        }
        assert_eq!(l.hit(at(150, 64)), Some(Seek));
        assert_eq!(l.hit(at(355, 64)), Some(Seek), "the rail spans the wider strip");
        assert_eq!(l.hit(centre(l.art())), None);
        assert_eq!(l.hit(at(70, 20)), None, "the title drags the window");
        // the title column runs from after the art to Prev: 124 DIP at 360 wide
        assert_eq!(l.hit(at(180, 20)), None, "still the title");
        assert_eq!(l.title(), rect(58, 11, 182, 29));
        let x = |a| l.buttons().into_iter().find(|b| b.0 == a).unwrap().1;
        assert!(l.title().r <= x(Prev).l);
        assert_eq!(x(Close).r, 350, "Close keeps a 10 DIP margin");
        assert_eq!(l.hit(at(100, 200)), None);
    }
}
