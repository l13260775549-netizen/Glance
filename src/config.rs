use crate::i18n::{Language, Msg};
use fs2::FileExt;
use image::{imageops::FilterType, ImageFormat, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Cursor, Write},
    path::{Path, PathBuf},
};
pub fn user_dir() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}
// Retain the existing location across the Glance rename. This also shares
// the lock and MCP snapshot with the previous version during an upgrade.
pub fn profile() -> PathBuf {
    if let Some(p) = std::env::var_os("ISLAND_CONFIG_DIR") {
        return PathBuf::from(p);
    }
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| user_dir().join("AppData/Local"))
            .join("CodexIsland")
    } else {
        user_dir().join("Library/Application Support/CodexIsland")
    }
}
/// Explicitly release before closing the handle. A concurrent process launch
/// can briefly retain a duplicated descriptor while it is setting up exec.
pub struct Instance(fs::File);
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}
pub fn lock(dir: &Path) -> io::Result<Instance> {
    fs::create_dir_all(dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("instance.lock"))?;
    file.try_lock_exclusive()?;
    Ok(Instance(file))
}
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.flush()?;
    tmp.persist(path)?;
    Ok(())
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launch {
    #[default]
    Manual,
    Login,
    Follow,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Edge {
    #[default]
    Top,
    Right,
    Bottom,
    Left,
    Free,
}
impl Edge {
    pub fn side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    pub screen: i64,
    pub x: f32,
    pub y: f32,
    pub edge: Edge,
    pub vertical: bool,
}
impl Default for Position {
    fn default() -> Self {
        Self {
            screen: 0,
            x: 0.5,
            y: 0.,
            edge: Edge::Top,
            vertical: false,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// None follows the system language. Keep old settings files valid.
    #[serde(
        default,
        deserialize_with = "crate::i18n::read_preference",
        skip_serializing_if = "Option::is_none"
    )]
    pub language: Option<Language>,
    pub scale: u16,
    pub transparency: u8,
    pub pin: bool,
    pub locked: bool,
    pub launch: Launch,
    pub pos: Position,
    pub reduce_motion: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            language: None,
            scale: 100,
            transparency: 20,
            pin: true,
            locked: false,
            launch: Launch::Manual,
            pos: Position::default(),
            reduce_motion: false,
        }
    }
}
impl Config {
    pub fn load(dir: &Path) -> Self {
        let mut c: Self = fs::read(dir.join("settings.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        c.scale = c.scale.clamp(60, 200);
        c.transparency = c.transparency.min(100);
        c.pos.x = c.pos.x.clamp(0., 1.);
        c.pos.y = c.pos.y.clamp(0., 1.);
        c
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        atomic(
            &dir.join("settings.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }
}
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
