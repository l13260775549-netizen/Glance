use super::*;
use crate::presentation::draw;
use image::RgbaImage;

fn readable(image: &RgbaImage) {
    let n = image.width();
    assert_eq!(n, image.height());
    let luma = |x: u32, y: u32| {
        let p = image.get_pixel(x, y);
        assert!(p[3] > 200);
        (54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32) / 256
    };
    // The face, both dark eyes and the gold star must read at tray scale.
    let range = |left: u32, right: u32, top: u32, bottom: u32| {
        let mut min = 255;
        let mut max = 0;
        for y in top * n / 100..(bottom * n).div_ceil(100) {
            for x in left * n / 100..(right * n).div_ceil(100) {
                let v = luma(x, y);
                min = min.min(v);
                max = max.max(v);
            }
        }
        (min, max)
    };
    let star = range(76, 87, 19, 32).1;
    let field = range(47, 65, 19, 32).1;
    let left = range(24, 37, 68, 81).0;
    let right = range(54, 66, 68, 81).0;
    let face = range(40, 49, 67, 80).1;
    assert!(
        field < 110 && star >= field + 75 && face > 150 && left.max(right) + 100 <= face,
        "{n}px: field {field} star {star} face {face} eyes {left} {right}"
    );
    assert!(image.get_pixel(0, 0)[3] < 16);
    assert!(image.get_pixel(n / 2, n / 2)[3] > 240);
}

#[test]
fn windows_family_includes_all_tray_and_explorer_resolutions() {
    let ico = include_bytes!("../../assets/glance.ico");
    let number =
        |index: usize| u32::from_le_bytes(ico[index..index + 4].try_into().unwrap()) as usize;
    let sizes = [16, 20, 24, 28, 32, 36, 40, 48, 64, 96, 128, 256];
    assert_eq!(&ico[..6], &[0, 0, 1, 0, sizes.len() as u8, 0]);
    let mut offset = 6 + sizes.len() * 16;
    for (i, sz) in sizes.into_iter().enumerate() {
        let j = 6 + i * 16;
        assert_eq!(&ico[j..j + 8], &[sz as u8, sz as u8, 0, 0, 1, 0, 32, 0]);
        assert_eq!(offset, number(j + 12));
        let end = offset + number(j + 8);
        let img = image::load_from_memory(&ico[offset..end])
            .unwrap()
            .into_rgba8();
        assert_eq!(img.dimensions(), (sz, sz));
        readable(&img);
        offset = end;
    }
    assert_eq!(offset, ico.len());
}

#[test]
fn mac_icon_has_retina_desktop_and_small_sizes() {
    let file = include_bytes!("../../assets/Glance.icns");
    let n = |index: usize| u32::from_be_bytes(file[index..index + 4].try_into().unwrap()) as usize;
    assert_eq!(&file[..4], b"icns");
    assert_eq!(n(4), file.len());
    let mut pos = 8;
    let mut types = Vec::new();
    while pos < file.len() {
        types.push(&file[pos..pos + 4]);
        let len = n(pos + 4);
        assert!(len >= 8);
        pos += len;
    }
    assert_eq!(pos, file.len());
    for kind in [
        b"ic04", b"ic05", b"ic07", b"ic08", b"ic09", b"ic10", b"ic11", b"ic12", b"ic13", b"ic14",
    ] {
        assert!(types.contains(&kind.as_slice()), "{kind:?}");
    }
}

#[test]
fn default_badge_is_readable_and_custom_avatar_still_wins() {
    let mut fonts = draw::Text::default();
    let pic = RgbaImage::from_pixel(52, 52, image::Rgba([249, 30, 67, 255]));
    for n in [16, 18, 24, 32, 48, 64, 96, 128, 192] {
        let bounds = rect(0., 0., n as f32, n as f32);
        let mut canvas =
            draw::Canvas::new(bounds.w, bounds.h, 1., &mut fonts, draw::Appearance::Light);
        canvas.avatar(bounds, None);
        readable(&draw::image_of(&canvas.pix));
        canvas.avatar(bounds, Some(&pic));
        assert_eq!(
            draw::image_of(&canvas.pix).get_pixel(n / 2, n / 2),
            pic.get_pixel(26, 26)
        );
    }
}
