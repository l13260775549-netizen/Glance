//! Local resources and system integration.
#[cfg(any(windows, test))]
pub(crate) mod clipboard;
pub(crate) mod platform;
pub(crate) mod storage;
