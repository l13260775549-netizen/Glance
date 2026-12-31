//! Stable client identifiers shared by the event adapters and display model.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Client {
    Antigravity,
    Grok,
    GrokDesktop,
    Kimi,
    Qwen,
}

impl Client {
    pub(crate) const ALL: [Self; 5] = [
        Self::Antigravity,
        Self::Grok,
        Self::GrokDesktop,
        Self::Kimi,
        Self::Qwen,
    ];
    pub(crate) fn parse(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.slug() == slug)
    }
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::Grok => "grok",
            Self::GrokDesktop => "grok-desktop",
            Self::Kimi => "kimi",
            Self::Qwen => "qwen",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::Grok | Self::GrokDesktop => "Grok",
            Self::Kimi => "Kimi",
            Self::Qwen => "Qwen",
        }
    }
}
pub fn provider(id: &str) -> Option<&'static str> {
    Client::parse(id.split_once(':')?.0).map(Client::label)
}
