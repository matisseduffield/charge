//! Everything about batteries that can be tested without a window or a real device.

pub mod headset;
pub mod keep;
pub mod line;
pub mod mouse;
pub mod ring;
pub mod seen;

pub const NAME: &str = "Charge";

/// What a device said about its battery just now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    Level { percent: u8, charging: bool },
    /// Charging, and it doesn't say how far it is.
    Filling,
    /// Switched off, asleep or out of range.
    Away,
    /// Another program holds it and won't share.
    Busy,
    /// Neither it nor its receiver is plugged in, or it speaks another language.
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Mouse,
    Headset,
}

impl Device {
    pub const ALL: [Self; 2] = [Self::Mouse, Self::Headset];

    pub fn name(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::Headset => "Headset",
        }
    }
}
