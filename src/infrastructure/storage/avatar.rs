use super::atomic;
use crate::shared::i18n::Msg;
use image::{imageops::FilterType, ImageFormat, ImageReader, RgbaImage};
use std::{
    fs,
    io::{self, Cursor},
    path::Path,
};
pub fn prepare_avatar(mut img: RgbaImage) -> Result<RgbaImage, Msg> {
    let (w, h) = img.dimensions();
    let size = w.min(h);
    if size == 0 || w as u64 * h as u64 > 32_000_000 {
        return Err(Msg::ImageSize);
    }
    let square = image::imageops::crop(&mut img, (w - size) / 2, (h - size) / 2, size, size);
    Ok(image::imageops::resize(
        &*square,
        256,
        256,
        FilterType::Lanczos3,
    ))
}
pub fn decode_avatar(bytes: &[u8]) -> Result<RgbaImage, Msg> {
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(Msg::ImageLimit);
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| Msg::ImageUnreadable)?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Png)
    ) {
        return Err(Msg::ImageFormat);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10000);
    limits.max_image_height = Some(10000);
    limits.max_alloc = Some(160_000_000);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| Msg::ImageSize)?;
    use image::ImageDecoder;
    let (w, h) = decoder.dimensions();
    if (w as u64) * (h as u64) > 32_000_000 {
        return Err(Msg::ImagePixels);
    }
    let angle = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|_| Msg::ImageDecode)?;
    image.apply_orientation(angle);
    prepare_avatar(image.into_rgba8())
}
pub fn read_avatar(path: &Path) -> Result<RgbaImage, Msg> {
    let m = path.metadata().map_err(|_| Msg::ImageMissing)?;
    if !m.is_file() || m.len() > 16 * 1024 * 1024 {
        return Err(Msg::ImageLimit);
    }
    decode_avatar(&fs::read(path).map_err(|_| Msg::ImageUnreadable)?)
}
pub fn save_avatar(dir: &Path, pic: Option<&RgbaImage>) -> io::Result<()> {
    let path = dir.join("avatar.png");
    if let Some(pic) = pic {
        let mut buf = Cursor::new(Vec::new());
        pic.write_to(&mut buf, ImageFormat::Png)
            .map_err(io::Error::other)?;
        atomic(&path, buf.get_ref())
    } else {
        match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}
