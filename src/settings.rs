use crate::win::{Point, Rect};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Card,
    Strip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub volume: f64,
    pub video_rect: Option<Rect>,
    pub shape: Shape,
    pub audio_corner: Option<Point>,
    pub pinned: bool,
    /// `"auto"`, `"ko"` or `"en"`
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            volume: 100.0,
            video_rect: None,
            shape: Shape::Card,
            audio_corner: None,
            pinned: false,
            language: "auto".into(),
        }
    }
}

fn ints(v: &str, n: usize) -> Option<Vec<i32>> {
    let parts: Vec<i32> = v
        .split(',')
        .map(|p| p.trim().parse::<i32>())
        .collect::<Result<_, _>>()
        .ok()?;
    (parts.len() == n).then_some(parts)
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "volume" => {
                    if let Ok(x) = v.parse::<f64>() {
                        if x.is_finite() {
                            s.volume = x.clamp(0., 100.);
                        }
                    }
                }
                "video_rect" => {
                    if let Some(p) = ints(v, 4) {
                        // an empty or inverted rect means default placement
                        if p[2] > p[0] && p[3] > p[1] {
                            s.video_rect = Some(Rect { l: p[0], t: p[1], r: p[2], b: p[3] });
                        }
                    }
                }
                "shape" => match v {
                    "card" => s.shape = Shape::Card,
                    "strip" => s.shape = Shape::Strip,
                    _ => {}
                },
                "audio_corner" => {
                    if let Some(p) = ints(v, 2) {
                        s.audio_corner = Some(Point { x: p[0], y: p[1] });
                    }
                }
                "language" => s.language = crate::strings::normalize(v).into(),
                "pinned" => match v {
                    "0" => s.pinned = false,
                    "1" => s.pinned = true,
                    _ => {}
                },
                _ => {}
            }
        }
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut out = format!("volume={}\n", self.volume);
        if let Some(r) = self.video_rect {
            out += &format!("video_rect={},{},{},{}\n", r.l, r.t, r.r, r.b);
        }
        out += match self.shape {
            Shape::Card => "shape=card\n",
            Shape::Strip => "shape=strip\n",
        };
        if let Some(p) = self.audio_corner {
            out += &format!("audio_corner={},{}\n", p.x, p.y);
        }
        out += &format!("pinned={}\n", self.pinned as u8);
        out += &format!("language={}\n", self.language);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, out)?;
        std::fs::rename(&tmp, path)
    }
}

pub fn data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Bodle"))
}

fn overlap(a: Rect, b: Rect) -> i64 {
    let w = (a.r.min(b.r) - a.l.max(b.l)).max(0) as i64;
    let h = (a.b.min(b.b) - a.t.max(b.t)).max(0) as i64;
    w * h
}

fn centre_dist2(a: Rect, b: Rect) -> i64 {
    let dx = (a.l as i64 + a.r as i64) - (b.l as i64 + b.r as i64);
    let dy = (a.t as i64 + a.b as i64) - (b.t as i64 + b.b as i64);
    dx * dx + dy * dy
}

pub fn clamp_rect(r: Rect, works: &[Rect]) -> Rect {
    let mut best: Option<Rect> = None;
    let mut best_ov = 0i64;
    for &w in works {
        let ov = overlap(r, w);
        if ov > best_ov {
            best_ov = ov;
            best = Some(w);
        }
    }
    if best.is_none() {
        best = works.iter().copied().min_by_key(|&w| centre_dist2(r, w));
    }
    let Some(w) = best else { return r };
    let width = r.w().min(w.w());
    let height = r.h().min(w.h());
    let l = r.l.min(w.r - width).max(w.l);
    let t = r.t.min(w.b - height).max(w.t);
    Rect { l, t, r: l + width, b: t + height }
}

pub fn clamp_corner(p: Point, size: Point, works: &[Rect]) -> Point {
    let r = clamp_rect(
        Rect { l: p.x - size.x, t: p.y - size.y, r: p.x, b: p.y },
        works,
    );
    Point { x: r.r, y: r.b }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::rect;

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bodle_settings_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn roundtrip() {
        let d = tmp_dir("roundtrip");
        let path = d.join("settings.ini");
        let s = Settings {
            volume: 42.5,
            video_rect: Some(rect(10, 20, 970, 610)),
            shape: Shape::Strip,
            audio_corner: Some(Point { x: 1900, y: 1000 }),
            pinned: true,
            language: "en".into(),
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        assert!(!d.join("settings.ini.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn language_persists() {
        let d = tmp_dir("language");
        let path = d.join("settings.ini");
        let s = Settings { language: "en".into(), ..Settings::default() };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).language, "en");
        // an unknown value, or none at all, is automatic
        std::fs::write(&path, "language=fr\n").unwrap();
        assert_eq!(Settings::load(&path).language, "auto");
        std::fs::write(&path, "volume=50\n").unwrap();
        assert_eq!(Settings::load(&path).language, "auto");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_values_fall_back_per_key() {
        let d = tmp_dir("bad");
        let path = d.join("settings.ini");
        std::fs::write(
            &path,
            "volume=abc\npinned=1\nvideo_rect=1,2,3\nshape=wide\naudio_corner=x,y\nunknown=5\n",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.volume, 100.0);
        assert!(s.pinned);
        assert_eq!(s.video_rect, None);
        assert_eq!(s.shape, Shape::Card);
        assert_eq!(s.audio_corner, None);
        assert_eq!(Settings::load(&d.join("missing.ini")), Settings::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn load_rejects_empty_rect_and_clamps_volume() {
        let d = tmp_dir("sane");
        let path = d.join("settings.ini");
        std::fs::write(&path, "volume=250\nvideo_rect=100,100,100,500\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.volume, 100.0);
        assert_eq!(s.video_rect, None);
        std::fs::write(&path, "volume=-5\nvideo_rect=100,500,900,100\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.volume, 0.0);
        assert_eq!(s.video_rect, None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn clamp_off_screen_monitor() {
        let works = [rect(0, 0, 1920, 1040)];
        assert_eq!(clamp_rect(rect(3000, 100, 3960, 690), &works), rect(960, 100, 1920, 690));
    }

    #[test]
    fn clamp_partially_visible_moves_inside() {
        let works = [rect(0, 0, 1920, 1040), rect(1920, 0, 3840, 1040)];
        // mostly on the second monitor, hanging off its right and bottom edges
        assert_eq!(
            clamp_rect(rect(3500, 800, 4100, 1200), &works),
            rect(3240, 640, 3840, 1040)
        );
        // hanging off the top-left of the first monitor
        assert_eq!(clamp_rect(rect(-100, -50, 500, 350), &works), rect(0, 0, 600, 400));
        // already inside stays put
        assert_eq!(clamp_rect(rect(100, 100, 700, 500), &works), rect(100, 100, 700, 500));
    }

    #[test]
    fn clamp_too_big_shrinks() {
        let works = [rect(0, 0, 1920, 1040)];
        assert_eq!(clamp_rect(rect(-50, -50, 2950, 1550), &works), rect(0, 0, 1920, 1040));
    }

    #[test]
    fn clamp_corner_inside_work_area() {
        let works = [rect(0, 0, 1920, 1040)];
        let size = Point { x: 300, y: 80 };
        assert_eq!(clamp_corner(Point { x: 1900, y: 1000 }, size, &works), Point { x: 1900, y: 1000 });
        assert_eq!(clamp_corner(Point { x: 2500, y: 1500 }, size, &works), Point { x: 1920, y: 1040 });
        assert_eq!(clamp_corner(Point { x: 100, y: 20 }, size, &works), Point { x: 300, y: 80 });
    }
}
