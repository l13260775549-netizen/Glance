//! Font discovery, glyph cache, line breaking and text rasterization.
use super::{Canvas, FALLBACK, MID, RIGHT};
use crate::{shared::geometry::*, shared::i18n::Language};
use ab_glyph::{Font, FontRef, ScaleFont};
use std::{
    collections::HashMap,
    fs,
    path::{Path as FsPath, PathBuf},
    sync::OnceLock,
};
use tiny_skia::Pixmap;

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
    pub(super) badge: Option<Pixmap>,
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

impl Canvas<'_> {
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
