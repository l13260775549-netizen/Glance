//! Host events and operations consumed by the window controller.
use crate::{
    presentation::draw,
    presentation::layout::Action,
    shared::{
        geometry::*,
        i18n::{Language, Msg},
        settings::Launch,
    },
};
use image::RgbaImage;
use std::{io, path::PathBuf};
use tiny_skia::Pixmap;
#[derive(Debug, Clone)]
pub enum Event {
    Move(Point),
    Down(Point),
    Up(Point),
    Menu,
    Wheel(f32, bool),
    Exec(Action),
    Drop(PathBuf),
    Escape,
    Outside,
    Display,
    Focus(bool),
    Paste,
    End,
}
pub trait Native {
    fn set_language(&mut self, lang: Language);
    fn screens(&self) -> Vec<Screen>;
    fn accessibility(&self) -> (bool, bool);
    fn native_blur(&self) -> bool;
    fn appearance(&mut self) -> draw::Appearance;
    fn wake(&self) -> Box<dyn Fn() + Send>;
    fn running(&self) -> bool;
    fn fullscreen(&self, test_window: Option<usize>) -> bool;
    fn set_passive(&mut self, passive: bool);
    /// Actual native visibility and pointer pass-through.
    fn overlay_state(&self) -> (bool, bool);
    fn set_visible(&mut self, show: bool);
    fn present(&mut self, frame: Rect, radius: f32, screen: Screen, pin: bool, pixels: &Pixmap);
    fn events(&mut self, ms: u32, panel_open: bool, track: bool) -> Vec<Event>;
    fn pick(&mut self) -> Option<PathBuf>;
    fn paste(&mut self) -> Result<RgbaImage, Msg>;
    fn copy(&mut self, s: &str) -> bool;
    fn follow_link(&mut self, url: &str) -> bool;
    fn startup(&mut self, mode: Launch) -> io::Result<()>;
    fn verify(&mut self, index: usize) -> bool;
    fn association(&self) -> bool;
    fn holds_input_focus(&self) -> bool;
    fn checks(&mut self, _pin: bool, _locked: bool, _game_mode: bool) {}
    fn material(&self) -> &'static str;
}
