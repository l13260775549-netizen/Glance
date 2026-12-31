//! Profile files, process lock and atomic replacement of local data.
mod avatar;
use crate::shared::settings::Config;
#[cfg(any(windows, test))]
pub(crate) use avatar::prepare_avatar;
pub(crate) use avatar::{decode_avatar, read_avatar, save_avatar};
use fs2::FileExt;
use std::{
    fs,
    io::{self, Write},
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
