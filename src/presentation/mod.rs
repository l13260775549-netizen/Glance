//! Rendering and the platform-independent window contract.
mod native;
pub(crate) use native::{Event, Native};
pub(crate) mod draw;
pub(crate) mod layout;
pub(crate) mod paint;
