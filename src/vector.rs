//! Small, DPI-scaled GDI+ surface for the player controls.
#![allow(non_snake_case)]
use crate::win::H;
use std::ptr::null_mut;

#[repr(C)]
struct StartupInput {
    version: u32,
    debug: usize,
    no_thread: i32,
    no_codecs: i32,
}
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const StartupInput, output: *mut usize) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateFromHDC(dc: H, graph: *mut H) -> i32;
    fn GdipDeleteGraphics(graph: H) -> i32;
    fn GdipSetPageUnit(graph: H, unit: i32) -> i32;
    fn GdipScaleWorldTransform(graph: H, sx: f32, sy: f32, order: i32) -> i32;
    fn GdipSetSmoothingMode(graph: H, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(graph: H, mode: i32) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut H) -> i32;
    fn GdipSetSolidFillColor(brush: H, color: u32) -> i32;
    fn GdipDeleteBrush(brush: H) -> i32;
    fn GdipFillEllipse(graph: H, brush: H, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreatePath(mode: i32, path: *mut H) -> i32;
    fn GdipResetPath(path: H) -> i32;
    fn GdipAddPathArc(path: H, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipAddPathBezier(
        path: H,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> i32;
    fn GdipClosePathFigure(path: H) -> i32;
    fn GdipFillPath(graph: H, brush: H, path: H) -> i32;
    fn GdipDeletePath(path: H) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut H) -> i32;
    fn GdipSetPenLineCap197819(pen: H, start: i32, end: i32, dash: i32) -> i32;
    fn GdipSetPenLineJoin(pen: H, join: i32) -> i32;
    fn GdipDrawLines(graph: H, pen: H, points: *const [f32; 2], count: i32) -> i32;
    fn GdipDeletePen(pen: H) -> i32;
    fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, scan0: *const u32, bitmap: *mut H) -> i32;
    fn GdipDisposeImage(image: H) -> i32;
    fn GdipCreateTexture(image: H, wrap: i32, brush: *mut H) -> i32;
    fn GdipScaleTextureTransform(brush: H, sx: f32, sy: f32, order: i32) -> i32;
    fn GdipTranslateTextureTransform(brush: H, dx: f32, dy: f32, order: i32) -> i32;
    fn GdipSetInterpolationMode(graph: H, mode: i32) -> i32;
    fn GdipCreateLineBrush(
        p1: *const [f32; 2],
        p2: *const [f32; 2],
        c1: u32,
        c2: u32,
        wrap: i32,
        brush: *mut H,
    ) -> i32;
}

pub struct GraphicsRuntime(usize);
impl GraphicsRuntime {
    pub fn start() -> Result<Self, String> {
        let mut token = 0;
        let startup = StartupInput {
            version: 1,
            debug: 0,
            no_thread: 0,
            no_codecs: 0,
        };
        let status = unsafe { GdiplusStartup(&mut token, &startup, null_mut()) };
        if status == 0 {
            Ok(Self(token))
        } else {
            Err(crate::strings::display_failed(status as i32))
        }
    }
}
impl Drop for GraphicsRuntime {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}

pub struct Canvas {
    graph: H,
    brush: H,
    path: H,
}
impl Canvas {
    // The supplied DC is in device pixels. Apply DPI once, independently of the text DC mapping.
    pub fn new(dc: H, dpi: i32) -> Option<Self> {
        let mut g = Self {
            graph: 0,
            brush: 0,
            path: 0,
        };
        unsafe {
            if GdipCreateFromHDC(dc, &mut g.graph) != 0
                || GdipCreateSolidFill(0, &mut g.brush) != 0
                || GdipCreatePath(0, &mut g.path) != 0
            {
                return None;
            }
            GdipSetPageUnit(g.graph, 2); // UnitPixel
            if GdipSetSmoothingMode(g.graph, 5) != 0 {
                GdipSetSmoothingMode(g.graph, 4);
            }
            GdipSetPixelOffsetMode(g.graph, 4); // Half-pixel coverage at shape boundaries
            let scale = dpi as f32 / 96.;
            GdipScaleWorldTransform(g.graph, scale, scale, 0);
        }
        Some(g)
    }
    fn color(&self, bgr: u32) {
        self.color_alpha(bgr, 255);
    }
    fn color_alpha(&self, bgr: u32, alpha: u8) {
        let argb = (alpha as u32) << 24 | (bgr & 255) << 16 | (bgr & 0xff00) | (bgr >> 16 & 255);
        unsafe {
            GdipSetSolidFillColor(self.brush, argb);
        }
    }
    pub fn disc(&self, x: f32, y: f32, r: f32, c: u32) {
        self.color(c);
        unsafe {
            GdipFillEllipse(self.graph, self.brush, x - r, y - r, r * 2., r * 2.);
        }
    }
    fn fill_path(&self, c: u32) {
        self.color(c);
        unsafe {
            GdipClosePathFigure(self.path);
            GdipFillPath(self.graph, self.brush, self.path);
        }
    }
    pub fn rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        self.fill_alpha(x, y, w, h, r, c, 255);
    }
    fn round_path(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let d = (r * 2.).min(w).min(h);
        unsafe {
            GdipResetPath(self.path);
            GdipAddPathArc(self.path, x, y, d, d, 180., 90.);
            GdipAddPathArc(self.path, x + w - d, y, d, d, 270., 90.);
            GdipAddPathArc(self.path, x + w - d, y + h - d, d, d, 0., 90.);
            GdipAddPathArc(self.path, x, y + h - d, d, d, 90., 90.);
            GdipClosePathFigure(self.path);
        }
    }
    /// Rounded rectangle filled with a diagonal gradient from `from` (top-left) to `to`
    /// (bottom-right).
    pub fn gradient(&self, x: f32, y: f32, w: f32, h: f32, r: f32, from: u32, to: u32) {
        if w <= 0. || h <= 0. {
            return;
        }
        let argb = |bgr: u32| 0xff00_0000 | (bgr & 255) << 16 | (bgr & 0xff00) | (bgr >> 16 & 255);
        self.round_path(x, y, w, h, r);
        unsafe {
            let mut brush = 0;
            // the line runs corner to corner, so the whole shape lies between the two colours
            if GdipCreateLineBrush(&[x, y], &[x + w, y + h], argb(from), argb(to), 3, &mut brush) == 0 {
                GdipFillPath(self.graph, brush, self.path);
                GdipDeleteBrush(brush);
            }
        }
    }
    /// Rounded rectangle blended over what is already drawn.
    pub fn fill_alpha(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, alpha: u8) {
        if w <= 0. || h <= 0. {
            return;
        }
        self.round_path(x, y, w, h, r);
        self.color_alpha(c, alpha);
        unsafe {
            GdipFillPath(self.graph, self.brush, self.path);
        }
    }
    /// Top-down 32-bit pixels (alpha ignored) scaled into a rounded rectangle.
    pub fn image(&self, x: f32, y: f32, w: f32, h: f32, r: f32, pixels: &[u32], width: usize, height: usize) {
        if w <= 0. || h <= 0. || width == 0 || height == 0 || pixels.len() < width * height {
            return;
        }
        unsafe {
            let mut bitmap = 0;
            // PixelFormat32bppRGB
            if GdipCreateBitmapFromScan0(width as i32, height as i32, width as i32 * 4, 0x22009, pixels.as_ptr(), &mut bitmap) != 0 {
                return;
            }
            // a texture brush fills the rounded path, so its edge is antialiased like every other shape
            let mut brush = 0;
            if GdipCreateTexture(bitmap, 4, &mut brush) == 0 {
                GdipSetInterpolationMode(self.graph, 7); // high-quality bicubic
                GdipScaleTextureTransform(brush, w / width as f32, h / height as f32, 0);
                GdipTranslateTextureTransform(brush, x, y, 1);
                self.round_path(x, y, w, h, r);
                GdipFillPath(self.graph, brush, self.path);
                GdipDeleteBrush(brush);
            }
            GdipDisposeImage(bitmap);
        }
    }
    pub fn play(&self, cx: f32, cy: f32, scale: f32, c: u32) {
        let x = |v: f32| cx + v * scale;
        let y = |v: f32| cy + v * scale;
        unsafe {
            GdipResetPath(self.path);
            // Three rounded corners connected by the straight sides of the play mark.
            GdipAddPathBezier(
                self.path,
                x(-4.5),
                y(-5.4),
                x(-4.5),
                y(-6.7),
                x(-3.7),
                y(-7.0),
                x(-2.6),
                y(-6.3),
            );
            GdipAddPathBezier(
                self.path,
                x(6.0),
                y(-1.2),
                x(7.2),
                y(-0.5),
                x(7.2),
                y(0.5),
                x(6.0),
                y(1.2),
            );
            GdipAddPathBezier(
                self.path,
                x(-2.6),
                y(6.3),
                x(-3.7),
                y(7.0),
                x(-4.5),
                y(6.7),
                x(-4.5),
                y(5.4),
            );
        }
        self.fill_path(c);
    }
    /// The app-icon glyph (줍줍's exact chevron, turned to point right, leading into a soft play triangle), centred on
    /// (cx, cy). `scale` is tile size / 56, the icon's tile in its 64-unit grid; the
    /// coordinates are the icon's, already centred (see build-resources.ps1).
    pub fn logo(&self, cx: f32, cy: f32, scale: f32, c: u32) {
        let p = |x: f32, y: f32| [cx + x * scale, cy + y * scale];
        unsafe {
            let mut pen = 0;
            let argb = 0xff00_0000 | (c & 255) << 16 | (c & 0xff00) | (c >> 16 & 255);
            if GdipCreatePen1(argb, 6.5 * scale, 0, &mut pen) == 0 {
                GdipSetPenLineCap197819(pen, 2, 2, 0); // round caps
                GdipSetPenLineJoin(pen, 2); // round join
                let chevron = [p(-17.114, -9.), p(-8.114, 0.), p(-17.114, 9.)];
                GdipDrawLines(self.graph, pen, chevron.as_ptr(), 3);
                GdipDeletePen(pen);
            }
            GdipResetPath(self.path);
            let corners: [[f32; 8]; 3] = [
                [-1.114, -11.786, -1.114, -13.554, 0.139, -14.277, 1.67, -13.393],
                [22.083, -1.607, 23.614, -0.723, 23.614, 0.723, 22.083, 1.607],
                [1.67, 13.393, 0.139, 14.277, -1.114, 13.554, -1.114, 11.786],
            ];
            for k in corners {
                let (a, b, cc, d) = (p(k[0], k[1]), p(k[2], k[3]), p(k[4], k[5]), p(k[6], k[7]));
                GdipAddPathBezier(self.path, a[0], a[1], b[0], b[1], cc[0], cc[1], d[0], d[1]);
            }
        }
        self.fill_path(c);
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            if self.path != 0 {
                GdipDeletePath(self.path);
            }
            if self.brush != 0 {
                GdipDeleteBrush(self.brush);
            }
            if self.graph != 0 {
                GdipDeleteGraphics(self.graph);
            }
        }
    }
}
