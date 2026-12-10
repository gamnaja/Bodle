//! Floating A-style control bar: a rounded translucent panel over the video.
use crate::{
    app::{rect, timestamp},
    theme::{
        ACCENT, CHIP_ALPHA, CHIP_TEXT, OVERLAY_BASE as BASE, OVERLAY_MUTED as MUTED, OVERLAY_RAIL as RAIL,
        OVERLAY_TEXT as TEXT, PANEL_ALPHA, WHITE,
    },
    win::*,
};
use std::time::Duration;

/// Panel height and its inset from the left, right and bottom edges of the client (DIP).
pub const HEIGHT: i32 = 64;
pub const INSET: i32 = 12;
pub const HIDE_AFTER: Duration = Duration::from_secs(2);
const RADIUS: f32 = 12.;
const RAIL_Y: i32 = 14;
const RAIL_INSET: i32 = 14;
const ROW: i32 = 42;
const VOLUME_W: i32 = 56;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Play,
    Prev,
    Next,
    Seek,
    Volume,
    Mute,
    Speed,
    Subs,
    Audio,
    List,
    Fullscreen,
    More,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarOptions {
    pub prev_next: bool,
    pub speed: f64,
    pub muted: bool,
    pub list_open: bool,
}

#[derive(Clone, Copy)]
pub struct Layout {
    /// floating panel rectangle in client pixels
    pub bounds: Rect,
    pub dpi: i32,
    /// panel width in DIP
    pub width: i32,
    /// client width in DIP; the width rules use it
    window: i32,
    o: BarOptions,
}
impl Layout {
    pub fn new(client: Rect, dpi: u32, o: &BarOptions) -> Self {
        let dpi = (dpi as i32).max(96);
        let px = |n: i32| (n * dpi + 48) / 96;
        let window = (client.w() * 96 + dpi / 2) / dpi;
        let b = (client.h() - px(INSET)).max(0);
        let bounds = rect(
            px(INSET),
            (b - px(HEIGHT)).max(0),
            (client.w() - px(INSET)).max(px(INSET)),
            b,
        );
        Self {
            bounds,
            dpi,
            width: (bounds.w() * 96 + dpi / 2) / dpi,
            window,
            o: *o,
        }
    }
    /// Converts bar-window pixels to panel DIP.
    pub fn local(&self, p: Point) -> Point {
        Point {
            x: p.x * 96 / self.dpi,
            y: p.y * 96 / self.dpi,
        }
    }
    #[cfg(test)]
    pub fn row_y(&self) -> i32 {
        ROW
    }
    /// Subs and Audio sit on the bar only at 640 DIP and wider; below that they live in More.
    pub fn subs_on_bar(&self) -> bool {
        self.window >= 640
    }
    fn volume_on_bar(&self) -> bool {
        self.window >= 420
    }
    fn speed_chip(&self) -> bool {
        (self.o.speed - 1.).abs() > 1e-9
    }
    /// Hit rectangles of every button on the row, in panel DIP.
    pub(crate) fn items(&self) -> Vec<(Action, Rect)> {
        self.row().0
    }
    /// The row plus the volume slot (rail, or `음소거` while muted) when the width shows it.
    fn row(&self) -> (Vec<(Action, Rect)>, Option<Rect>) {
        let button = |a, l, r| (a, rect(l, ROW - 14, r, ROW + 14));
        let mut v = vec![];
        let mut slot = None;
        let mut x = 10;
        if self.o.prev_next {
            v.push(button(Action::Prev, x, x + 24));
            x += 26;
        }
        v.push(button(Action::Play, x, x + 28));
        x += 30;
        if self.o.prev_next {
            v.push(button(Action::Next, x, x + 24));
        }
        let mut r = self.width - 10;
        for a in [Action::More, Action::Fullscreen, Action::List] {
            v.push(button(a, r - 24, r));
            r -= 24;
        }
        if self.subs_on_bar() {
            r -= 4;
            for a in [Action::Audio, Action::Subs] {
                v.push(button(a, r - 34, r));
                r -= 34;
            }
        }
        r -= 6;
        if self.volume_on_bar() {
            // the rail sits 2 DIP inside its slot so both ends stay grabbable
            let s = rect(r - VOLUME_W - 4, ROW - 14, r, ROW + 14);
            v.push((if self.o.muted { Action::Mute } else { Action::Volume }, s));
            slot = Some(s);
            r = s.l;
        }
        v.push(button(Action::Mute, r - 22, r));
        r -= 22;
        if self.speed_chip() {
            r -= 6;
            v.push(button(Action::Speed, r - 34, r));
        }
        (v, slot)
    }
    fn rect_of(&self, a: Action) -> Option<Rect> {
        self.items().into_iter().find(|(b, _)| *b == a).map(|(_, r)| r)
    }
    pub fn clock_bounds(&self) -> Rect {
        let items = self.items();
        let left = items
            .iter()
            .filter(|(a, _)| matches!(a, Action::Prev | Action::Play | Action::Next))
            .map(|(_, r)| r.r)
            .max()
            .unwrap_or(0)
            + 8;
        let right = items
            .iter()
            .filter(|(a, _)| !matches!(a, Action::Prev | Action::Play | Action::Next))
            .map(|(_, r)| r.l)
            .min()
            .unwrap_or(self.width)
            - 8;
        rect(left, ROW - 12, right.max(left), ROW + 12)
    }
    /// Volume rail ends in panel DIP. Without a slot (narrow widths) it degenerates to the speaker.
    pub fn volume_rail(&self) -> (i32, i32) {
        let r = match self.row().1 {
            Some(s) => s,
            None => self.rect_of(Action::Mute).unwrap_or(rect(self.width, 0, self.width, 0)),
        };
        (r.l + 2, r.l + 2 + VOLUME_W)
    }
    pub fn volume_at(&self, x: i32) -> i32 {
        let (left, right) = self.volume_rail();
        (100. * (x - left) as f64 / (right - left) as f64)
            .round()
            .clamp(0., 100.) as i32
    }
    fn rail(&self) -> (i32, i32) {
        (RAIL_INSET, (self.width - RAIL_INSET).max(RAIL_INSET + 1))
    }
    /// Where `fraction` of the timeline sits, in bar-window pixels (the inverse of `fraction`).
    pub fn rail_x(&self, fraction: f64) -> i32 {
        let (a, b) = self.rail();
        ((a as f64 + (b - a) as f64 * fraction.clamp(0., 1.)) * self.dpi as f64 / 96.).round() as i32
    }
    pub fn fraction(&self, physical_x: i32) -> f64 {
        let (a, b) = self.rail();
        ((physical_x as f64 * 96. / self.dpi as f64 - a as f64) / (b - a) as f64).clamp(0., 1.)
    }
    pub fn hit(&self, p: Point) -> Option<Action> {
        if p.x < 0 || p.x >= self.width || p.y < 0 || p.y >= HEIGHT {
            return None;
        }
        if p.y < RAIL_Y + 12 {
            return Some(Action::Seek);
        }
        self.items()
            .into_iter()
            .find(|(_, r)| p.x >= r.l && p.x < r.r && p.y >= r.t && p.y < r.b)
            .map(|(a, _)| a)
    }
    /// Paints the panel in panel DIP over whatever the DC holds (see `paint_matte`).
    pub fn draw(&self, dc: H, s: &Display) {
        let (items, slot) = self.row();
        let hot = |a| s.hover == Some(a);
        let ink = |a| if hot(a) { TEXT } else { MUTED };
        let cy = ROW as f32;
        if let Some(v) = crate::vector::Canvas::new(dc, self.dpi) {
            v.fill_alpha(0., 0., self.width as f32, HEIGHT as f32, RADIUS, BASE, PANEL_ALPHA);
            let (a, b) = self.rail();
            let fraction = if s.duration > 0. {
                (s.time / s.duration).clamp(0., 1.)
            } else {
                0.
            };
            let tip = a as f32 + ((b - a) as f64 * fraction) as f32;
            let top = RAIL_Y as f32 - 2.;
            v.rounded(a as f32, top, (b - a) as f32, 4., 2., RAIL);
            v.rounded(a as f32, top, tip - a as f32, 4., 2., ACCENT);
            v.disc(tip, RAIL_Y as f32, if hot(Action::Seek) { 7. } else { 6. }, WHITE);
            for &(action, r) in &items {
                let cx = (r.l + r.r) as f32 / 2.;
                match action {
                    Action::Play => {
                        v.disc(cx, cy, 14., ACCENT);
                        if s.paused {
                            v.play(cx + 0.5, cy, 0.8, WHITE);
                        } else {
                            for offset in [-4.2, 1.2] {
                                v.rounded(cx + offset, cy - 5.5, 3., 11., 1.2, WHITE);
                            }
                        }
                    }
                    Action::Speed => {
                        v.fill_alpha(r.l as f32, cy - 10., r.w() as f32, 20., 6., ACCENT, CHIP_ALPHA);
                    }
                    Action::Volume => {
                        let (l, rr) = self.volume_rail();
                        let knob = l as f32 + ((rr - l) as f64 * s.volume.clamp(0., 100.) / 100.) as f32;
                        v.rounded(l as f32, cy - 1.5, (rr - l) as f32, 3., 1.5, RAIL);
                        v.rounded(l as f32, cy - 1.5, knob - l as f32, 3., 1.5, TEXT);
                        if hot(Action::Volume) {
                            v.disc(knob, cy, 5., WHITE);
                        }
                    }
                    Action::More => {
                        for offset in [-5., 0., 5.] {
                            v.disc(cx + offset, cy, 1.5, ink(action));
                        }
                    }
                    _ => {}
                }
            }
        }
        scaled(dc, self.dpi, || {
            clock_label(
                dc,
                &timestamp(s.time),
                &timestamp(s.duration),
                self.clock_bounds(),
                TEXT,
                MUTED,
            );
            let glyph = |g: char, r: Rect, c: u32| symbol(dc, g, r, 14, c);
            for &(action, r) in &items {
                match action {
                    Action::Prev => glyph('\u{E892}', r, ink(action)),
                    Action::Next => glyph('\u{E893}', r, ink(action)),
                    Action::Fullscreen => glyph('\u{E740}', r, ink(action)),
                    Action::List => glyph(
                        '\u{E8FD}',
                        r,
                        if self.o.list_open { ACCENT } else { ink(action) },
                    ),
                    Action::Subs => label(dc, crate::strings::subs_button(), r, 12, 400, ink(action), 1),
                    Action::Audio => label(dc, crate::strings::audio(), r, 12, 400, ink(action), 1),
                    Action::Speed => label(
                        dc,
                        &format!("{}×", self.o.speed),
                        r,
                        11,
                        600,
                        CHIP_TEXT,
                        1,
                    ),
                    Action::Mute if Some(r) != slot => {
                        let silent = self.o.muted || s.volume < 0.5;
                        glyph(if silent { '\u{E74F}' } else { '\u{E767}' }, r, ink(action));
                    }
                    Action::Mute => label(dc, crate::strings::muted(), r, 12, 400, MUTED, 0),
                    _ => {}
                }
            }
        });
    }
}
pub struct Display {
    pub time: f64,
    pub duration: f64,
    pub volume: f64,
    pub paused: bool,
    pub hover: Option<Action>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{OVERLAY_MUTED as MUTED, OVERLAY_TEXT as TEXT};
    #[link(name = "gdi32")]
    extern "system" {
        fn GetPixel(dc: H, x: i32, y: i32) -> u32;
    }
    fn opts(prev_next: bool, speed: f64) -> BarOptions {
        BarOptions { prev_next, speed, muted: false, list_open: false }
    }
    fn layout(width: i32, dpi: i32, o: &BarOptions) -> Layout {
        Layout::new(rect(0, 0, width * dpi / 96, 600 * dpi / 96), dpi as u32, o)
    }
    fn centre(r: Rect) -> Point {
        Point { x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 }
    }
    /// Every action that any point of the panel reports.
    fn reachable(l: &Layout) -> std::collections::BTreeSet<String> {
        let mut found = std::collections::BTreeSet::new();
        for y in 0..64 {
            for x in 0..l.width {
                if let Some(a) = l.hit(Point { x, y }) {
                    found.insert(format!("{a:?}"));
                }
            }
        }
        found
    }

    #[test]
    fn layout_hits_by_width() {
        use Action::*;
        for dpi in [96, 144] {
            for width in [380, 420, 639, 640, 960] {
                let o = opts(true, 1.5);
                let l = layout(width, dpi, &o);
                assert_eq!(l.bounds.l, 12 * dpi / 96, "{width} {dpi}");
                assert_eq!(l.bounds.h(), 64 * dpi / 96);
                assert_eq!(l.bounds.b, 588 * dpi / 96);
                let mut want = vec![Prev, Play, Next, Seek, Mute, Speed, List, Fullscreen, More];
                if width >= 420 {
                    want.push(Volume);
                }
                if width >= 640 {
                    want.extend([Subs, Audio]);
                }
                let items = l.items();
                for &a in &want {
                    let p = if a == Seek {
                        Point { x: l.width / 2, y: 14 }
                    } else {
                        centre(items.iter().find(|(b, _)| *b == a).unwrap_or_else(|| panic!("{a:?} at {width}")).1)
                    };
                    assert_eq!(l.hit(p), Some(a), "{a:?} at {width} DIP, {dpi} dpi");
                }
                let found = reachable(&l);
                assert_eq!(found.contains("Subs"), width >= 640, "{width}");
                assert_eq!(found.contains("Audio"), width >= 640, "{width}");
                assert_eq!(found.contains("Volume"), width >= 420, "{width}");
                // nothing overlaps, everything stays on the panel, and the clock sits between the groups
                let clock = l.clock_bounds();
                for (i, (a, r)) in items.iter().enumerate() {
                    assert!(r.l >= 0 && r.r <= l.width, "{a:?} off panel at {width}");
                    assert!(r.r <= clock.l || r.l >= clock.r, "{a:?} overlaps the clock at {width}");
                    for (b, s) in &items[i + 1..] {
                        assert!(r.r <= s.l || s.r <= r.l, "{a:?} overlaps {b:?} at {width}");
                    }
                }
            }
        }
    }

    #[test]
    fn rail_x_is_the_inverse_of_fraction() {
        for dpi in [96, 144, 192] {
            let l = layout(640, dpi, &opts(true, 1.));
            for f in [0., 0.25, 0.5, 0.9, 1.] {
                assert!((l.fraction(l.rail_x(f)) - f).abs() < 0.005, "{f} at {dpi}");
            }
            assert_eq!(l.rail_x(-1.), l.rail_x(0.));
            assert_eq!(l.rail_x(2.), l.rail_x(1.));
        }
    }

    #[test]
    fn prev_next_only_when_list() {
        for width in [380, 640, 960] {
            let found = reachable(&layout(width, 96, &opts(false, 1.)));
            assert!(!found.contains("Prev") && !found.contains("Next"), "{width}");
            let found = reachable(&layout(width, 96, &opts(true, 1.)));
            assert!(found.contains("Prev") && found.contains("Next"), "{width}");
        }
    }

    #[test]
    fn speed_chip_only_when_not_one() {
        for width in [380, 640, 960] {
            assert!(!reachable(&layout(width, 96, &opts(false, 1.))).contains("Speed"));
            for speed in [0.5, 1.25, 3.] {
                assert!(reachable(&layout(width, 96, &opts(false, speed))).contains("Speed"));
            }
        }
    }

    #[test]
    fn volume_rail_maps_ends_and_mute_hides_it() {
        for width in [420, 559, 640, 960] {
            let o = opts(true, 1.5);
            let l = layout(width, 144, &o);
            let (x1, x2) = l.volume_rail();
            assert_eq!(x2 - x1, 56);
            for (x, v) in [(x1, 0), (x2, 100), ((x1 + x2) / 2, 50)] {
                assert_eq!(l.hit(Point { x, y: l.row_y() }), Some(Action::Volume));
                assert_eq!(l.volume_at(x), v);
            }
            let muted = BarOptions { muted: true, ..o };
            let m = layout(width, 144, &muted);
            assert_eq!(m.hit(Point { x: (x1 + x2) / 2, y: m.row_y() }), Some(Action::Mute));
        }
    }

    #[test]
    fn play_and_knob_edges_have_partial_pixel_coverage() {
        let _runtime = crate::vector::GraphicsRuntime::start().unwrap();
        unsafe {
            let screen = GetDC(0);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 1400, 140);
            let old = SelectObject(dc, bitmap);
            for dpi in [96, 144, 192] {
                let to_px = |n: i32| n * dpi / 96;
                let o = opts(true, 1.);
                let l = layout(664, dpi, &o);
                l.draw(
                    dc,
                    &Display { time: 50., duration: 100., paused: true, volume: 50., hover: None },
                );
                let play = centre(l.items().into_iter().find(|(a, _)| *a == Action::Play).unwrap().1);
                let knob = 14 + (l.width - 28) / 2;
                assert_eq!(GetPixel(dc, to_px(play.x), to_px(play.y)), 0xffffff);
                assert_eq!(GetPixel(dc, to_px(knob), to_px(14)), 0xffffff);
                for (cx, cy, r) in [(play.x, play.y, 16), (knob, 14, 8)] {
                    let mut shades = std::collections::BTreeSet::new();
                    for y in to_px(cy - r)..to_px(cy + r) {
                        for x in to_px(cx - r)..to_px(cx + r) {
                            shades.insert(GetPixel(dc, x, y));
                        }
                    }
                    assert!(shades.len() > 8, "jagged edge at {dpi} dpi, {cx},{cy}: {shades:?}");
                }
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(0, screen);
        }
    }

    #[test]
    fn clocks_fit_in_the_painted_font_at_supported_sizes() {
        let dc = unsafe { CreateCompatibleDC(0) };
        assert_ne!(dc, 0);
        for dpi in [96, 120, 144, 192] {
            scaled(dc, dpi, || {
                for width in [300, 380, 419, 420, 520, 639, 640, 960] {
                    let cases = [
                        (opts(false, 1.), &[("34:58", "2:02:26"), ("1:59:59", "2:02:26"), ("108:59:59", "120:00:00")][..]),
                        (opts(true, 1.5), &[("34:58", "2:02:26"), ("1:59:59", "2:02:26")][..]),
                    ];
                    // a full row (prev/next and a speed chip) is only promised from 380 DIP up
                    for (o, clocks) in cases.into_iter().filter(|(o, _)| width >= 380 || !o.prev_next) {
                        let l = layout(width, dpi, &o);
                        let r = l.clock_bounds();
                        for (elapsed, total) in clocks {
                            assert!(
                                clock_label(dc, elapsed, total, r, TEXT, MUTED) <= r.w(),
                                "{width} DIP, {dpi} dpi, {elapsed} / {total}, prev_next {}",
                                o.prev_next
                            );
                        }
                    }
                }
            });
        }
        unsafe {
            DeleteDC(dc);
        }
    }
}
