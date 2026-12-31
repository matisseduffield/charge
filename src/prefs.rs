//! What can be chosen in the settings.

use crate::{Device, disk};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// How the icon on the taskbar looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Ring,
    /// The same ring with the level written in it.
    Number,
    /// The mice around the headsets, the lowest of each.
    Both,
    Battery,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Ring, Self::Number, Self::Both, Self::Battery];

    pub fn title(self) -> &'static str {
        match self {
            Self::Ring => "Ring",
            Self::Number => "Number",
            Self::Both => "Both",
            Self::Battery => "Battery",
        }
    }
}

/// Whose level the icon shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Follow {
    #[default]
    Lowest,
    Mouse,
    Headset,
}

impl Follow {
    pub const ALL: [Self; 3] = [Self::Lowest, Self::Mouse, Self::Headset];

    pub fn title(self) -> &'static str {
        match self {
            Self::Lowest => "Lowest",
            Self::Mouse => "Mouse",
            Self::Headset => "Headset",
        }
    }
}

pub const LOWS: [u8; 4] = [10, 15, 20, 30];
/// Minutes.
pub const EVERY: [u64; 3] = [1, 5, 15];
pub const AMBERS: [u8; 3] = [30, 40, 50];
pub const REDS: [u8; 3] = [10, 15, 20];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    /// Whether that kind is shown at all. A single one among several is switched off where it's kept.
    pub mouse: bool,
    pub headset: bool,
    pub controller: bool,
    /// Whether the hours that are left are there without pointing at anything.
    pub time_left: bool,
    /// Minutes between two times of asking.
    pub every: u64,
    /// Whether there's an icon on the taskbar at all. Without, opening Charge again opens the popup.
    pub icon: bool,
    pub style: Style,
    pub follow: Follow,
    /// Amber below this, and red below that.
    pub amber: u8,
    pub red: u8,
    /// Whether a message comes when one is low, and at how much.
    pub low: bool,
    pub low_at: u8,
    /// Another one when it's nearly empty.
    pub again: bool,
    /// One when something is full.
    pub full: bool,
    /// For messages, and for switches in the settings.
    pub sound: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { mouse: true, headset: true, controller: true, time_left: false, every: 5, icon: true, style: Style::Ring, follow: Follow::Lowest, amber: 50, red: 20, low: true, low_at: 15, again: false, full: false, sound: false }
    }
}

impl Prefs {
    pub fn shows(&self, device: Device) -> bool {
        match device {
            Device::Mouse => self.mouse,
            Device::Headset => self.headset,
            Device::Controller => self.controller,
        }
    }

    /// Whatever can't be read is as if it had never been chosen, and the rest still counts.
    pub fn load(path: &Path) -> Self {
        Self::read(path).unwrap_or_default()
    }

    /// An error if the file is there but can't be opened.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let usual = Self::default();
        let Some(all) = disk::read(path)? else { return Ok(usual) };
        fn read<T: serde::de::DeserializeOwned>(all: &serde_json::Value, name: &str, usual: T) -> T {
            all.get(name).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or(usual)
        }
        fn one_of<T: serde::de::DeserializeOwned + PartialEq + Copy>(all: &serde_json::Value, name: &str, of: &[T], usual: T) -> T {
            Some(read(all, name, usual)).filter(|found| of.contains(found)).unwrap_or(usual)
        }
        let (mouse, controller) = (read(&all, "mouse", usual.mouse), read(&all, "controller", usual.controller));
        Ok(Self {
            mouse,
            headset: read(&all, "headset", usual.headset) || !mouse && all.get("controller").is_none(),
            controller,
            time_left: read(&all, "time_left", usual.time_left),
            every: one_of(&all, "every", &EVERY, usual.every),
            icon: read(&all, "icon", usual.icon),
            style: read(&all, "style", usual.style),
            follow: read(&all, "follow", usual.follow),
            amber: one_of(&all, "amber", &AMBERS, usual.amber),
            red: one_of(&all, "red", &REDS, usual.red),
            low: read(&all, "low", usual.low),
            low_at: one_of(&all, "low_at", &LOWS, usual.low_at),
            again: read(&all, "again", usual.again),
            full: read(&all, "full", usual.full),
            sound: read(&all, "sound", usual.sound),
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        disk::write(path, &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
    }
}
