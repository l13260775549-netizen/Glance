//! Shared Rust renderer. System fonts are mapped read-only, glyph coverage is
//! cached. All bitmap data passed to the OS is premultiplied RGBA.
use crate::{geometry::*, i18n::Language};
use ab_glyph::{Font, FontRef, ScaleFont};
use image::{Rgba, RgbaImage};
use std::{
    collections::HashMap,
    fs,
    path::{Path as FsPath, PathBuf},
    sync::OnceLock,
};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Pixmap, Shader, SpreadMode, Stroke, Transform,
};

pub const WHITE: u32 = 0xffffff;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

/// Text needs greater contrast than the saturated fills in a small progress bar.
#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub ink: u32,
    pub secondary: u32,
    pub accent: u32,
    pub fill: [u32; 2],
    pub success: u32,
    pub success_fill: u32,
    pub warning: u32,
    pub alert: u32,
    pub alert_fill: u32,
    pub pulse: u32,
    pub on_accent: u32,
    pub base: u32,
}
impl Appearance {
    pub fn palette(self) -> &'static Palette {
        match self {
            Self::Light => &Palette {
                light: true,
                ink: 0x17181c,
                secondary: 0x42454c,
                accent: 0x005c53,
                fill: [0x00877e, 0x00a28a],
                success: 0x0b592d,
                success_fill: 0x219d55,
                warning: 0x784100,
                alert: 0xa11629,
                alert_fill: 0xe33143,
                pulse: 0xe73c69,
                on_accent: WHITE,
                base: 0xf7f8fb,
            },
            Self::Dark => &Palette {
                light: false,
                ink: 0xfafafc,
                secondary: 0xd9d9df,
                accent: 0x80f5dc,
                fill: [0x3cd3c7, 0x73f4d4],
                success: 0x84f5ae,
                success_fill: 0x4cde83,
                warning: 0xffd482,
                alert: 0xffb3b9,
                alert_fill: 0xff6876,
                pulse: 0xff7596,
                on_accent: 0x10211d,
                base: 0x212226,
            },
        }
    }
}
pub const LEFT: i8 = -1;
pub const RIGHT: i8 = 1;
pub const MID: i8 = 0;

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
fn load_system(path: &FsPath, prefer_sc: bool) -> Option<FontRef<'static>> {
    // Process-wide mappings, retained once along with the font registry.
    let file = fs::File::open(path).ok()?;
    let bytes = unsafe { memmap2::Mmap::map(&file).ok()? };
    let mut index = 0;
    if prefer_sc {
        for i in 0..ttf_parser::fonts_in_collection(&bytes).unwrap_or(1) {
            let Ok(face) = ttf_parser::Face::parse(&bytes, i) else {
                continue;
            };
            let name = face
                .names()
                .into_iter()
                .find(|n| n.name_id == 6)
                .and_then(|n| n.to_string())
                .unwrap_or_default();
            if name.contains("SC-Medium") {
                index = i;
                break;
            }
            if name.contains("SC-Regular") {
                index = i
            }
        }
    }
    FontRef::try_from_slice_and_index(Box::leak(Box::new(bytes)), index).ok()
}
fn fonts() -> &'static Vec<FontRef<'static>> {
    static SYSTEM: OnceLock<Vec<FontRef<'static>>> = OnceLock::new();
    SYSTEM.get_or_init(|| {
        let mut families = Vec::new();
        let mut paths: Vec<(PathBuf, bool)> = Vec::new();
        #[cfg(target_os = "macos")]
        {
            let dir = PathBuf::from("/System/Library/Fonts");
            paths.push((dir.join("SFNS.ttf"), false));
            paths.push((dir.join("PingFang.ttc"), true));
            if let Ok(dirs) = fs::read_dir("/System/Library/AssetsV2/com_apple_MobileAsset_Font8") {
                for d in dirs.flatten() {
                    let f = d.path().join("AssetData/PingFang.ttc");
                    if f.is_file() {
                        paths.push((f, true));
                        break;
                    }
                }
            }
            paths.push((dir.join("STHeiti Medium.ttc"), true));
        }
        #[cfg(windows)]
        {
            let dir =
                PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
                    .join("Fonts");
            for f in [
                "seguisb.ttf",
                "segoeui.ttf",
                "msyh.ttc",
                "simhei.ttf",
                "simsun.ttc",
                "arial.ttf",
                "tahoma.ttf",
            ] {
                paths.push((dir.join(f), false))
            }
        }
        for (file, sc) in paths {
            if let Some(font) = load_system(&file, sc) {
                let chinese = font.glyph_id('进').0 != 0;
                families.push(font);
                if chinese && families.len() > 1 {
                    break;
                }
            }
        }
        families
    })
}
#[cfg(windows)]
pub const FALLBACK: &[u8] = include_bytes!("../assets/GlanceWin.ttf");
#[cfg(target_os = "macos")]
pub const FALLBACK: &[u8] = include_bytes!("../assets/GlanceUI.ttf");

fn japanese_font() -> Option<&'static FontRef<'static>> {
    static JAPANESE: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    JAPANESE
        .get_or_init(|| {
            #[cfg(target_os = "macos")]
            let candidates = ["ヒラギノ角ゴシック W5.ttc", "ヒラギノ角ゴシック W4.ttc"]
                .map(|name| PathBuf::from("/System/Library/Fonts").join(name));
            #[cfg(windows)]
            let candidates = {
                let dir = PathBuf::from(
                    std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
                )
                .join("Fonts");
                ["YuGothM.ttc", "meiryo.ttc", "YuGothR.ttc", "msgothic.ttc"]
                    .map(|name| dir.join(name))
            };
            candidates
                .iter()
                .find_map(|file| load_system(file, false).filter(|f| f.glyph_id('あ').0 != 0))
        })
        .as_ref()
}

// Some Chinese and Japanese glyphs share a code point but differ in shape.
// Use the same face for measuring, wrapping and drawing each character.
fn font_for(ch: char, lang: Language) -> Option<&'static FontRef<'static>> {
    static BUNDLED: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    let has = |font: &&FontRef<'static>| font.glyph_id(ch).0 != 0;
    let cjk = matches!(ch, '\u{3000}'..='\u{9fff}'|'\u{ff00}'..='\u{ffef}');
    let japanese = cjk && (lang == Language::Ja || matches!(ch, '\u{3040}'..='\u{30ff}'));
    if japanese {
        if let Some(f) = japanese_font().filter(has) {
            return Some(f);
        }
    }
    fonts()
        .iter()
        .find(has)
        .or_else(|| {
            if cjk && !japanese {
                japanese_font().filter(has)
            } else {
                None
            }
        })
        .or_else(|| {
            BUNDLED
                .get_or_init(|| FontRef::try_from_slice(FALLBACK).ok())
                .as_ref()
                .filter(has)
        })
}
struct Glyph {
    w: usize,
    h: usize,
    left: i32,
    top: i32,
    advance: f32,
    mask: Vec<u8>,
}
#[derive(Default)]
pub struct Text {
    lang: Language,
    glyphs: HashMap<(char, u16, bool), Glyph>,
    badge: Option<Pixmap>,
}
impl Text {
    pub fn set_language(&mut self, lang: Language) {
        if self.lang != lang {
            self.glyphs.clear();
            self.lang = lang;
        }
    }
    fn glyph(&mut self, c: char, px: f32, bold: bool) -> &Glyph {
        let k = (c, (px * 4.).round() as u16, bold);
        if self.glyphs.len() > 2500 {
            self.glyphs.clear()
        }
        self.glyphs.entry(k).or_insert_with(|| {
            let px = k.1 as f32 / 4.;
            let mut glyph = Glyph {
                w: 0,
                h: 0,
                left: 0,
                top: 0,
                advance: px * 0.67,
                mask: vec![],
            };
            let Some(font) = font_for(c, self.lang).or_else(|| fonts().first()) else {
                return glyph;
            };
            let scale = px * font.height_unscaled() / font.units_per_em().unwrap_or(1000.);
            let scaled = font.as_scaled(scale);
            let id = font.glyph_id(c);
            glyph.advance = scaled.h_advance(id) + if bold { px * 0.013 } else { 0. };
            let Some(outline) = font.outline_glyph(id.with_scale(scale)) else {
                return glyph;
            };
            let b = outline.px_bounds();
            let w = b.width() as usize + 1;
            let h = b.height() as usize;
            glyph.w = w;
            glyph.h = h;
            glyph.left = b.min.x as i32;
            glyph.top = b.min.y as i32;
            glyph.mask.resize(w * h, 0);
            let spread = if bold { (px * 0.028).min(0.92) } else { 0. };
            outline.draw(|x, y, a| {
                let i = y as usize * w + x as usize;
                let cov = (a * 255.).round() as u8;
                glyph.mask[i] = glyph.mask[i].max(cov);
                glyph.mask[i + 1] = glyph.mask[i + 1].max((a * spread * 255.).round() as u8);
            });
            glyph
        })
    }
    pub fn measure(&mut self, s: &str, px: f32, bold: bool) -> f32 {
        s.chars().map(|c| self.glyph(c, px, bold).advance).sum()
    }
    /// Fit translated controls to the current system font. Keep a readable
    /// lower bound on narrow displays and leave user-supplied titles alone.
    pub fn fit_size(&mut self, s: &str, width: f32, size: f32, scale: f32, bold: bool) -> f32 {
        let measured = self.measure(s, size * scale, bold);
        if measured <= width * scale || measured == 0. {
            return size;
        }
        // Glyphs are cached in quarter-pixel increments.
        let quarter_px = (size * scale * 4.).round();
        let fit = (quarter_px * width * scale / measured).floor() / (4. * scale);
        fit.max(11.).min(size)
    }
    pub fn has_cjk(&self) -> bool {
        ['进', 'あ']
            .iter()
            .all(|&ch| font_for(ch, self.lang).is_some())
    }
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
    pub fn control(&mut self, s: &str, b: Rect, font: f32, bold: bool, c: u32, align: i8) {
        let size = self.text.fit_size(s, b.w, font, self.scale, bold);
        self.label(s, b, size, bold, c, align)
    }
    pub fn label(&mut self, s: &str, b: Rect, font: f32, bold: bool, c: u32, align: i8) {
        let px = font * self.scale;
        let max = b.w * self.scale;
        let mut len = self.text.measure(s, px, bold);
        let mut cut = String::new();
        let s = if len > max + 0.5 {
            let ell = self.text.glyph('…', px, bold).advance;
            if ell > max {
                return;
            }
            len = ell;
            for ch in s.chars() {
                let d = self.text.glyph(ch, px, bold).advance;
                if len + d > max {
                    break;
                }
                cut.push(ch);
                len += d;
            }
            cut.push('…');
            &cut
        } else {
            s
        };
        let mut x = b.x * self.scale
            + if align == RIGHT {
                max - len
            } else if align == MID {
                (max - len) * 0.5
            } else {
                0.
            };
        let y = (b.cy() * self.scale + px * 0.355).round() as i32;
        let w = self.pix.width() as i32;
        let h = self.pix.height() as i32;
        let rgba = self.pix.data_mut();
        let rgb = [(c >> 16) & 255, (c >> 8) & 255, c & 255];
        for ch in s.chars() {
            let glyph = self.text.glyph(ch, px, bold);
            let left = x.round() as i32 + glyph.left;
            let top = y + glyph.top;
            for j in 0..glyph.h as i32 {
                if top + j < 0 || top + j >= h {
                    continue;
                }
                for i in 0..glyph.w as i32 {
                    if left + i < 0 || left + i >= w {
                        continue;
                    }
                    let a = glyph.mask[j as usize * glyph.w + i as usize] as u32;
                    if a == 0 {
                        continue;
                    }
                    let idx = (((top + j) * w + left + i) * 4) as usize;
                    for channel in 0..3 {
                        rgba[idx + channel] =
                            ((rgb[channel] * a + rgba[idx + channel] as u32 * (255 - a) + 127)
                                / 255) as u8;
                    }
                    rgba[idx + 3] = (a + (rgba[idx + 3] as u32 * (255 - a) + 127) / 255) as u8;
                }
            }
            x += glyph.advance;
        }
    }
    /// Align the units, tens and percent sign even with proportional system
    /// fonts. Returning the reserved width keeps compact titles still at 9 → 10.
    pub fn percent(&mut self, label: &str, right: f32, y: f32, font: f32, color: u32) -> f32 {
        let px = font * self.scale;
        let digit = ('0'..='9')
            .map(|d| self.text.glyph(d, px, true).advance)
            .fold(0., f32::max)
            / self.scale;
        let suffix = self.text.glyph('%', px, true).advance / self.scale;
        let mut x = right - suffix;
        self.label(
            "%",
            rect(x, y - font, suffix, font * 2.),
            font,
            true,
            color,
            MID,
        );
        let digits = label.trim_end_matches('%');
        for ch in digits.chars().rev() {
            x -= digit;
            self.label(
                ch.encode_utf8(&mut [0; 4]),
                rect(x, y - font, digit, font * 2.),
                font,
                true,
                color,
                MID,
            );
        }
        suffix + digit * digits.len().max(2) as f32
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
/// System blur is composited behind the captured layer. Check its glass coverage,
/// opaque details and rounded corners separately, including at full transparency.
pub fn valid_surface(pix: &Pixmap) -> bool {
    let pixels = pix.pixels();
    let covered = pixels.iter().filter(|p| p.alpha() > 10).count();
    let detail = pixels
        .iter()
        .filter(|p| {
            p.alpha() > 235 && (p.red().abs_diff(p.green()) > 35 || p.blue().abs_diff(p.red()) > 35)
        })
        .count();
    let w = pix.width() as usize;
    let n = pixels.len();
    covered > n / 2
        && detail > n / 1000
        && [0, w - 1, n - w, n - 1]
            .iter()
            .all(|&i| pixels[i].alpha() < 10)
}
pub fn image_of(pix: &Pixmap) -> RgbaImage {
    RgbaImage::from_fn(pix.width(), pix.height(), |x, y| {
        let c = pix.pixel(x, y).unwrap().demultiply();
        Rgba([c.red(), c.green(), c.blue(), c.alpha()])
    })
}
// Desktop packages carry the multi-resolution artwork separately. Keep
// only the small UI asset in the executable. Custom avatars use their own path.
pub const BADGE: &[u8] = include_bytes!("../assets/glance-badge.png");
pub fn icon(size: u32) -> RgbaImage {
    static IMAGE: OnceLock<RgbaImage> = OnceLock::new();
    let source = IMAGE.get_or_init(|| {
        image::load_from_memory_with_format(BADGE, image::ImageFormat::Png)
            .expect("bundled Glance badge")
            .into_rgba8()
    });
    use image::imageops::FilterType;
    let filter = if size >= 96 {
        FilterType::Nearest
    } else {
        FilterType::CatmullRom
    };
    image::imageops::resize(source, size, size, filter)
}

/// Reserve enough room for the percentage and break only between graphemes.
/// This path measures advance widths without creating any glyph bitmaps.
pub fn wrap_title(title: &str, width: f32, px: f32, lang: Language) -> Vec<String> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0.;
    let measure = |s: &str| {
        s.chars()
            .map(|ch| {
                let Some(font) = font_for(ch, lang).or_else(|| fonts().first()) else {
                    return px;
                };
                let id = font.glyph_id(ch);
                (font.h_advance_unscaled(id) / font.units_per_em().unwrap_or(1000.) + 0.016) * px
            })
            .sum::<f32>()
    };
    for atom in title.split_word_bounds() {
        let size = measure(atom);
        if size <= width && used + size > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            used = 0.;
        }
        for grapheme in atom.graphemes(true) {
            let advance = measure(grapheme);
            if used + advance > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                used = 0.;
            }
            if line.is_empty() && grapheme.trim().is_empty() {
                continue;
            }
            line.push_str(grapheme);
            used += advance;
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line)
    }
    lines
}
