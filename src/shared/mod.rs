//! Common data types. No subscriptions, filesystem access or application state.
pub(crate) mod client;
pub(crate) mod geometry;
pub(crate) mod i18n;
pub(crate) mod settings;
use std::time::{SystemTime, UNIX_EPOCH};
pub type Ms = i64;
pub fn now() -> Ms {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as Ms
}
