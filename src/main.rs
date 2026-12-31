#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod app;
mod features;
mod infrastructure;
mod presentation;
mod shared;
#[cfg(test)]
mod tests;
fn main() {
    app::run()
}
