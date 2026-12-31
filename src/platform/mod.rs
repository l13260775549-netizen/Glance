#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{migrate_login, system_language, Host};
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{migrate_login, system_language, Host};
