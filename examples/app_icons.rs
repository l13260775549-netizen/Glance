//! Platform icon packaging. This maintainer tool never runs inside Glance.
//! The original transparent PNG stays untouched. Resample its visible bounds
//! in linear light with premultiplied alpha, including at tray sizes.
use image::{
    codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder},
    imageops::{replace, resize, FilterType},
    ImageEncoder, Rgba, Rgba32FImage, RgbaImage,
};
use std::{error::Error, fs, path::Path};

const ICO_SIZES: [u32; 12] = [16, 20, 24, 28, 32, 36, 40, 48, 64, 96, 128, 256];

fn linear(channel: u8) -> f32 {
    let x = channel as f32 / 255.;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(value: f32) -> u8 {
    let x = value.clamp(0., 1.);
    let y = if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (y * 255.).round() as u8
}

fn source(img: &RgbaImage) -> Rgba32FImage {
    let (mut left, mut top) = img.dimensions();
    let (mut right, mut bottom) = (0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] < 16 {
            continue;
        }
        left = left.min(x);
        right = right.max(x);
        top = top.min(y);
        bottom = bottom.max(y);
    }
    assert!(left < right && top < bottom, "no visible artwork");
    let (w, h) = (right + 1 - left, bottom + 1 - top);
    assert!(w.abs_diff(h) < w / 20, "expected a square app tile");
    let lut: [f32; 256] = std::array::from_fn(|i| linear(i as u8));
    Rgba32FImage::from_fn(w, h, |x, y| {
        let p = img.get_pixel(x + left, y + top);
        let alpha = p[3] as f32 / 255.;
        let channel = |n: usize| lut[p[n] as usize] * alpha;
        Rgba([channel(0), channel(1), channel(2), alpha])
    })
}

fn raster(input: &Rgba32FImage, size: u32, inset: u32) -> RgbaImage {
    let side = size - 2 * inset;
    // Downsampling must preserve a tiny star and both eyes at tray sizes.
    // The large exports keep the original sprite's hard stair-step edges.
    let filter = if side >= 128 {
        FilterType::Nearest
    } else {
        FilterType::Lanczos3
    };
    let pixels = resize(input, side, side, filter);
    let tile = RgbaImage::from_fn(side, side, |x, y| {
        let p = pixels.get_pixel(x, y);
        let a = p[3].clamp(0., 1.);
        if a < 1. / 255. {
            return Rgba([0; 4]);
        }
        let channel = |n: usize| srgb(p[n] / a);
        let alpha = if a >= 0.99 {
            255
        } else {
            (a * 255.).round() as u8
        };
        Rgba([channel(0), channel(1), channel(2), alpha])
    });
    let mut out = RgbaImage::new(size, size);
    replace(&mut out, &tile, inset.into(), inset.into());
    out
}

fn png(img: &RgbaImage) -> image::ImageResult<Vec<u8>> {
    let mut data = Vec::new();
    PngEncoder::new_with_quality(&mut data, CompressionType::Best, PngFilter::Adaptive)
        .write_image(
            img,
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )?;
    Ok(data)
}

fn main() -> Result<(), Box<dyn Error>> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = project.join("assets");
    let base = source(&image::open(assets.join("glance.png"))?.to_rgba8());
    let mac = project.join("work/Glance.iconset");
    let win = project.join("work/Glance.ico-sizes");
    fs::create_dir_all(&mac)?;
    fs::create_dir_all(&win)?;
    for size in [16, 32, 64, 128, 256, 512, 1024] {
        let inset = (size * 100 + 512) / 1024;
        let bytes = png(&raster(&base, size, inset))?;
        for scale in [1, 2] {
            let points = size / scale;
            if ![16, 32, 128, 256, 512].contains(&points) {
                continue;
            }
            let suffix = if scale == 2 { "@2x" } else { "" };
            fs::write(
                mac.join(format!("icon_{points}x{points}{suffix}.png")),
                &bytes,
            )?;
        }
    }

    // ICO entries contain individual RGBA PNGs, including 125%, 150% and 175% scaling.
    let mut header = vec![0, 0, 1, 0, ICO_SIZES.len() as u8, 0];
    let mut frames = Vec::new();
    for size in ICO_SIZES {
        let data = png(&raster(&base, size, size / 32))?;
        let offset = (6 + 16 * ICO_SIZES.len() + frames.len()) as u32;
        header.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        header.extend((data.len() as u32).to_le_bytes());
        header.extend(offset.to_le_bytes());
        frames.extend_from_slice(&data);
        fs::write(win.join(format!("{size}.png")), &data)?;
    }
    header.extend(frames);
    fs::write(assets.join("glance.ico"), header)?;
    fs::write(
        assets.join("glance-badge.png"),
        png(&raster(&base, 192, 0))?,
    )?;
    println!(
        "Glance icons packaged. 10 macOS representations, 12 Windows sizes and a 192 px badge."
    );
    Ok(())
}
