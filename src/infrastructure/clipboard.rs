//! Decode the uncompressed BGR/BGRA DIB formats used by Windows screenshots.
use crate::shared::i18n::Msg;
use image::{Rgba, RgbaImage};
pub fn dib(data: &[u8]) -> Result<RgbaImage, Msg> {
    let bad = Msg::ClipboardFormat;
    if data.len() < 40 {
        return Err(bad);
    }
    let u32at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let len = u32at(0) as usize;
    let w = u32at(4) as i32;
    let height = u32at(8) as i32;
    let depth = u16::from_le_bytes([data[14], data[15]]);
    let compression = u32at(16);
    if !matches!(len, 40 | 52 | 56 | 108 | 124)
        || !matches!(depth, 24 | 32)
        || !matches!(compression, 0 | 3)
        || w < 1
        || height == 0
        || w > 10000
        || height.unsigned_abs() > 10000
        || u32at(32) != 0
    {
        return Err(bad);
    }
    let h = height.unsigned_abs() as usize;
    let w = w as usize;
    let step = depth as usize / 8;
    let stride = (w * step).div_ceil(4) * 4;
    let off = if len == 40 && compression == 3 {
        52
    } else {
        len
    };
    if w * h > 32_000_000 || off + stride * h > data.len() {
        return Err(bad);
    }
    let alpha = len >= 108 && step == 4 && u32at(52) == 0xff000000;
    crate::infrastructure::storage::prepare_avatar(RgbaImage::from_fn(
        w as u32,
        h as u32,
        |x, y| {
            let line = if height > 0 {
                h - 1 - y as usize
            } else {
                y as usize
            };
            let j = off + line * stride + x as usize * step;
            Rgba([
                data[j + 2],
                data[j + 1],
                data[j],
                if alpha { data[j + 3] } else { 255 },
            ])
        },
    ))
}
