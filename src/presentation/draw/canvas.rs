//! Drawing primitives, capsule chrome and avatar composition.
use super::{icon, Appearance, Palette, Text, WHITE};
use crate::shared::geometry::*;
use image::RgbaImage;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Pixmap, Shader, SpreadMode, Stroke, Transform,
};
fn color(c: u32, a: u8) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}
pub fn rounded(b: Rect, r: f32) -> Option<Path> {
    if b.w <= 0. || b.h <= 0. {
        return None;
    }
    let r = r.min(b.w / 2.).min(b.h / 2.).max(0.);
    let k = 0.5522848 * r;
    let (x, y, u, v) = (b.x, b.y, b.right(), b.bottom());
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(u - r, y);
    p.cubic_to(u - r + k, y, u, y + r - k, u, y + r);
    p.line_to(u, v - r);
    p.cubic_to(u, v - r + k, u - r + k, v, u - r, v);
    p.line_to(x + r, v);
    p.cubic_to(x + r - k, v, x, v - r + k, x, v - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish()
}

pub struct Canvas<'a> {
    pub pix: Pixmap,
    pub scale: f32,
    pub text: &'a mut Text,
    pub colors: &'static Palette,
}
impl<'a> Canvas<'a> {
    pub fn new(w: f32, h: f32, scale: f32, text: &'a mut Text, appearance: Appearance) -> Self {
        Self {
            colors: appearance.palette(),
            pix: Pixmap::new(
                (w * scale).round().max(1.) as u32,
                (h * scale).round().max(1.) as u32,
            )
            .unwrap(),
            scale,
            text,
        }
    }
    pub fn size(&self) -> Rect {
        rect(
            0.,
            0.,
            self.pix.width() as f32 / self.scale,
            self.pix.height() as f32 / self.scale,
        )
    }
    fn fill(&mut self, path: Option<Path>, shader: Shader<'static>) {
        let Some(p) = path else { return };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        self.pix.fill_path(
            &p,
            &paint,
            FillRule::Winding,
            Transform::from_scale(self.scale, self.scale),
            None,
        );
    }
    pub fn shape(&mut self, b: Rect, r: f32, c: u32, a: u8) {
        self.fill(rounded(b, r), Shader::SolidColor(color(c, a)))
    }
    pub fn grad(
        &mut self,
        b: Rect,
        r: f32,
        colors: &[(f32, u32, u8)],
        from: (f32, f32),
        to: (f32, f32),
    ) {
        let stops = colors
            .iter()
            .map(|&(p, c, a)| GradientStop::new(p, color(c, a)))
            .collect();
        if let Some(s) = LinearGradient::new(
            tiny_skia::Point::from_xy(from.0, from.1),
            tiny_skia::Point::from_xy(to.0, to.1),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            self.fill(rounded(b, r), s)
        }
    }
    fn stroke(&mut self, path: Option<Path>, width: f32, shader: Shader<'static>) {
        let Some(p) = path else { return };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pix.stroke_path(
            &p,
            &paint,
            &stroke,
            Transform::from_scale(self.scale, self.scale),
            None,
        )
    }
    pub fn rim(&mut self, b: Rect, r: f32, width: f32, opacity: f32) {
        let stops = [(0., 240), (0.17, 107), (0.46, 52), (0.79, 28), (1., 114)]
            .into_iter()
            .map(|(t, a)| GradientStop::new(t, color(0xebfbff, (a as f32 * opacity) as u8)))
            .collect();
        if let Some(s) = LinearGradient::new(
            tiny_skia::Point::from_xy(b.x, b.y),
            tiny_skia::Point::from_xy(b.x + b.w * 0.05, b.bottom()),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            self.stroke(rounded(b.inset(width / 2.), r - width / 2.), width, s)
        }
    }
    pub fn line(&mut self, pts: &[(f32, f32)], width: f32, c: u32, a: u8) {
        let mut p = PathBuilder::new();
        for (i, (x, y)) in pts.iter().enumerate() {
            if i == 0 {
                p.move_to(*x, *y)
            } else {
                p.line_to(*x, *y)
            }
        }
        self.stroke(p.finish(), width, Shader::SolidColor(color(c, a)));
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: u32, a: u8) {
        self.shape(rect(x - r, y - r, 2. * r, 2. * r), r, c, a)
    }
    pub fn glass(&mut self, r: f32, transparency: u8, opaque: bool, native_blur: bool) {
        let b = self.size();
        // Reveal the system material early in the slider's travel. On an
        // unblurred desktop, retain enough frost for text over busy windows.
        let reveal = if opaque {
            0.
        } else {
            (transparency.min(100) as f32 / 100.).cbrt()
        };
        let amount = if native_blur { 0.94 } else { 0.15 };
        let a = (255. * (1. - amount * reveal)).round() as u8;
        let light = self.colors.light;
        self.shape(b, r, self.colors.base, a);
        self.grad(
            b.inset(0.5),
            r - 0.5,
            &[
                (0., WHITE, if light { 66 } else { 23 }),
                (0.38, WHITE, if light { 18 } else { 5 }),
                (0.76, WHITE, 0),
                (1., WHITE, if light { 21 } else { 9 }),
            ],
            (0., 0.),
            (b.h * 0.115, b.h),
        );
        // A fine edge separates glass from similar-coloured windows. Let the
        // native material provide the depth, shadow and backdrop refraction.
        let edge = (1. / self.scale).max(0.5);
        self.stroke(
            rounded(b.inset(edge / 2.), r - edge / 2.),
            edge,
            Shader::SolidColor(color(0x11131a, if light { 32 } else { 57 })),
        );
        self.rim(
            b.inset(edge),
            r - edge,
            0.9,
            if light { 0.94 } else { 0.57 },
        );
    }
    pub fn avatar(&mut self, b: Rect, pic: Option<&RgbaImage>) {
        let s = b.w;
        let (x, y) = (b.x, b.y);
        if let Some(img) = pic {
            self.circle(b.cx(), b.cy(), s / 2., 0x385571, 255);
            let d = (s * self.scale).round().max(1.) as u32;
            let small = image::imageops::resize(img, d, d, image::imageops::FilterType::Triangle);
            let mut buf = Pixmap::new(d, d).unwrap();
            let data = buf.data_mut();
            for (u, v, p) in small.enumerate_pixels() {
                let dc = (d as f32 - 1.) / 2.;
                let cover =
                    (d as f32 / 2. + 0.5 - (u as f32 - dc).hypot(v as f32 - dc)).clamp(0., 1.);
                let a = (p[3] as f32 * cover) as u8;
                let i = ((v * d + u) * 4) as usize;
                for k in 0..3 {
                    data[i + k] = (p[k] as u16 * a as u16 / 255) as u8
                }
                data[i + 3] = a;
            }
            self.pix.draw_pixmap(
                (x * self.scale).round() as i32,
                (y * self.scale).round() as i32,
                buf.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
            self.rim(b, s / 2., 1., 0.65)
        } else {
            // Keep only the most recent raster. Animation can produce many
            // fractional sizes, and the common steady state allocates nothing.
            let side = (s * self.scale).round().max(1.) as u32;
            let badge = &mut self.text.badge;
            if badge.as_ref().is_none_or(|p| p.width() != side) {
                let mut pixels = icon(side).into_raw();
                for p in pixels.as_chunks_mut::<4>().0 {
                    let a = p[3] as u16;
                    for channel in &mut p[..3] {
                        *channel = ((*channel as u16 * a + 127) / 255) as u8;
                    }
                }
                *badge = Pixmap::from_vec(pixels, tiny_skia::IntSize::from_wh(side, side).unwrap());
            }
            if let Some(image) = badge {
                self.pix.draw_pixmap(
                    (x * self.scale).round() as i32,
                    (y * self.scale).round() as i32,
                    image.as_ref(),
                    &Default::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    pub fn check(&mut self, x: f32, y: f32, r: f32) {
        self.circle(x, y, r, self.colors.success_fill, 255);
        self.rim(rect(x - r, y - r, 2. * r, 2. * r), r, 0.9, 0.56);
        self.line(
            &[
                (x - r * 0.43, y),
                (x - r * 0.12, y + r * 0.31),
                (x + r * 0.47, y - r * 0.31),
            ],
            r * 0.163,
            self.colors.on_accent,
            255,
        )
    }
    pub fn arrow(&mut self, x: f32, y: f32, s: f32, up: bool) {
        let d = if up { -1. } else { 1. };
        self.line(
            &[
                (x - s, y - d * s * 0.43),
                (x, y + d * s * 0.45),
                (x + s, y - d * s * 0.43),
            ],
            (s * 0.38).max(1.35),
            self.colors.secondary,
            255,
        );
    }
    pub fn close(&mut self, x: f32, y: f32, r: f32) {
        self.circle(x, y, r, self.colors.ink, 21);
        let s = 0.32 * r;
        self.line(&[(x - s, y - s), (x + s, y + s)], 1.6, self.colors.ink, 224);
        self.line(&[(x + s, y - s), (x - s, y + s)], 1.6, self.colors.ink, 224)
    }
}
