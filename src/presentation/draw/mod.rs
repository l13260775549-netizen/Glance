//! Shared Rust renderer. System fonts are mapped read-only, glyph coverage is
//! cached. All bitmap data passed to the OS is premultiplied RGBA.
mod canvas;
mod notice;
pub use notice::notice;
mod text;
pub use canvas::{rounded, Canvas};
pub use text::{wrap_title, Text};

use image::{Rgba, RgbaImage};
use std::sync::OnceLock;
use tiny_skia::Pixmap;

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

#[cfg(windows)]
pub const FALLBACK: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/GlanceWin.ttf"));
#[cfg(target_os = "macos")]
pub const FALLBACK: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/GlanceUI.ttf"));

// Desktop packages carry the multi-resolution artwork separately. Keep
// only the small UI asset in the executable. Custom avatars use their own path.
pub const BADGE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/glance-badge.png"
));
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
