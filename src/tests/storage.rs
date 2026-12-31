use super::*;
#[test]
fn avatar_allowed_formats_only_and_source_unmodified() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let orig = image::RgbaImage::from_fn(17, 11, |x, _| image::Rgba([x as u8, 4, 6, 255]));
    for format in [
        image::ImageFormat::Png,
        image::ImageFormat::Jpeg,
        image::ImageFormat::WebP,
    ] {
        let mut buf = Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(orig.clone())
            .write_to(&mut buf, format)
            .unwrap();
        let path = dir.join("original");
        fs::write(&path, buf.get_ref()).unwrap();
        let p = read_avatar(&path).unwrap();
        assert_eq!(p.dimensions(), (256, 256));
        save_avatar(dir, Some(&p)).unwrap();
        save_avatar(dir, None).unwrap();
        assert!(!dir.join("avatar.png").exists());
        assert_eq!(&fs::read(&path).unwrap(), buf.get_ref())
    }
    assert!(decode_avatar(b"not an image").is_err())
}
#[test]
fn clipboard_validates_stride_and_orientation() {
    let mut bytes = vec![0; 56];
    bytes[0] = 40;
    bytes[4] = 2;
    bytes[8] = 2;
    bytes[14] = 24;
    bytes[40..46].copy_from_slice(&[0, 0, 255, 0, 0, 255]);
    bytes[48..54].copy_from_slice(&[255, 0, 0, 255, 0, 0]);
    let pic = crate::infrastructure::clipboard::dib(&bytes).unwrap();
    assert!(pic[(0, 0)][2] > 245);
    assert!(pic[(0, 255)][0] > 245);
    assert!(crate::infrastructure::clipboard::dib(&bytes[..48]).is_err());
    bytes[6] = 255;
    assert!(crate::infrastructure::clipboard::dib(&bytes).is_err())
}

#[test]
fn settings_isolated_corrupt_and_limits() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    fs::write(&path, "broken").unwrap();
    assert_eq!(Config::load(tmp.path()), Config::default());
    fs::write(
        &path,
        r#"{"scale":20,"transparency":205,"pin":false,"locked":true}"#,
    )
    .unwrap();
    let mut cfg = Config::load(tmp.path());
    assert_eq!((cfg.scale, cfg.transparency), (60, 100));
    assert!(!cfg.pin && cfg.locked);
    cfg.pos.edge = Edge::Right;
    cfg.launch = Launch::Follow;
    cfg.save(tmp.path()).unwrap();
    assert_eq!(Config::load(tmp.path()), cfg);
    let hold = lock(tmp.path()).unwrap();
    assert!(lock(tmp.path()).is_err());
    drop(hold);
    assert!(lock(tmp.path()).is_ok())
}
