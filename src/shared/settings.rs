use crate::shared::i18n::Language;
use serde::{Deserialize, Serialize};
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
        deserialize_with = "crate::shared::i18n::read_preference",
        skip_serializing_if = "Option::is_none"
    )]
    pub language: Option<Language>,
    pub scale: u16,
    pub transparency: u8,
    pub pin: bool,
    pub game_mode: bool,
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
            game_mode: true,
            locked: false,
            launch: Launch::Manual,
            pos: Position::default(),
            reduce_motion: false,
        }
    }
}
