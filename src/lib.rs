//! Everything about batteries that can be tested without a window or a real device.

pub mod asus;
pub mod bluetooth;
pub mod centurion;
pub mod compx;
pub mod controller;
pub mod corsair;
pub mod digits;
pub mod disk;
pub mod family;
pub mod find;
pub mod glorious;
pub mod headset;
pub mod hyperx;
pub mod icons;
pub mod keep;
pub mod line;
pub mod listed;
pub mod logitech;
pub mod others;
pub mod prefs;
pub mod razer;
pub mod report;
pub mod ring;
pub mod seen;
pub mod settle;
pub mod sounds;
pub mod standard;
pub mod steelseries;
pub mod using;
pub mod week;
pub mod windows;

pub const NAME: &str = "Charge";

/// What a device said about its battery just now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    Level { percent: u8, charging: bool },
    /// Only roughly how full it is, which is all that many controllers tell.
    Rough { step: Step, charging: bool },
    /// Charging, and it doesn't say how far it is.
    Filling,
    /// It's on, but doesn't tell its level now.
    On,
    /// Switched off, asleep or out of range.
    Away,
    /// Another program holds it and won't share.
    Busy,
    /// Neither it nor its receiver is plugged in, or it speaks another language.
    Missing,
}

impl Reading {
    /// The level, or about what a rough one stands for, and whether it's charging.
    pub fn level(self) -> Option<(u8, bool)> {
        match self {
            Self::Level { percent, charging } => Some((percent, charging)),
            Self::Rough { step, charging } => Some((step.percent(), charging)),
            _ => None,
        }
    }

    pub fn step(self) -> Option<Step> {
        if let Self::Rough { step, .. } = self { Some(step) } else { None }
    }
}

/// The four levels that Windows has for controllers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Step {
    Empty,
    Low,
    Medium,
    Full,
}

impl Step {
    /// How full its ring is.
    pub fn percent(self) -> u8 {
        match self {
            Self::Empty => 5,
            Self::Low => 25,
            Self::Medium => 60,
            Self::Full => 100,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::Full => "Full",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Device {
    Mouse,
    Headset,
    Controller,
}

impl Device {
    pub const ALL: [Self; 3] = [Self::Mouse, Self::Headset, Self::Controller];

    pub fn name(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::Headset => "Headset",
            Self::Controller => "Controller",
        }
    }
}
