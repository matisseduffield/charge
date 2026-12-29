//! What is known about both devices, what of it is shown, and what is kept for next time.

use crate::{
    Device, Reading,
    disk,
    prefs::{Follow, Prefs},
};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// At this much there may be another message.
const LAST: u8 = 5;
/// Once it's this much above where the message came, the next discharge gets one of its own. A level can waver.
const REFILLED: u8 = 10;
/// From here on it counts as full. Many never say 100.
const FULL: u8 = 98;
/// How long it has to have been on, in seconds, and how much has to be gone, before guessing how long the rest will last.
const ENOUGH: (u64, u8) = (2 * 3600, 3);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// The last level it gave.
    pub last: Option<u8>,
    /// The message has been shown for this discharge.
    warned: bool,
    /// So has the one for when it's nearly empty.
    last_call: bool,
    /// And the one for when it's full, for this charge.
    told_full: bool,
    /// When that last level came, in seconds since 1970.
    pub at: u64,
    /// The level this discharge is counted from, and for how many seconds it has been on since.
    from: u8,
    on: u64,
    /// What it said the last time it was asked. Nothing yet, right after the start.
    #[serde(skip)]
    pub now: Option<Reading>,
}

/// What there's a message about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Low,
    Full,
}

impl Known {
    /// Takes in what it said, and when. Gives back what there should be a message about.
    pub fn hear(&mut self, reading: Reading, when: u64, prefs: &Prefs) -> Option<News> {
        // Two readings further apart than this don't show that it was on all the while.
        let unbroken = (2 * prefs.every + 1) * 60;
        let before = self.now.replace(reading);
        if let Reading::Level { percent, charging } = reading {
            // A level can waver by a point or two without having been charged.
            let refilled = self.last.is_none_or(|last| percent > last.saturating_add(2));
            if charging || refilled || percent > self.from {
                (self.from, self.on) = (percent, 0);
            } else if matches!(before, Some(Reading::Level { charging: false, .. })) {
                let gone = when.saturating_sub(self.at);
                self.on += if gone <= unbroken { gone } else { 0 };
            }
            self.at = when;
        }
        match reading {
            Reading::Level { percent, charging } => {
                self.last = Some(percent);
                // Also while it charges: nobody may have seen this charge begin.
                self.told_full &= percent >= FULL - 3;
                if charging && prefs.full && percent >= FULL && !self.told_full {
                    self.told_full = true;
                    return Some(News::Full);
                }
                if charging || percent >= prefs.low_at + REFILLED {
                    (self.warned, self.last_call) = (false, false);
                } else if !prefs.low {
                    // Switched on later, it still comes for this discharge.
                } else if percent <= LAST && !self.last_call {
                    // Whoever hasn't heard yet hears it now, and only once.
                    let first = !std::mem::replace(&mut self.warned, true);
                    self.last_call = true;
                    return (first || prefs.again).then_some(News::Low);
                } else if percent <= prefs.low_at && !self.warned {
                    self.warned = true;
                    return Some(News::Low);
                }
            }
            Reading::Filling => {
                (self.warned, self.last_call) = (false, false);
                // Whatever level comes next is where the next discharge begins.
                (self.from, self.on) = (0, 0);
            }
            Reading::Away | Reading::Busy | Reading::Missing => {}
        }
        None
    }

    /// How many hours of use are left, going by this discharge so far.
    pub fn hours(&self) -> Option<u32> {
        let Some(Reading::Level { percent, charging: false }) = self.now else { return None };
        let gone = self.from.saturating_sub(percent);
        (self.on >= ENOUGH.0 && gone >= ENOUGH.1).then(|| (self.on as f64 / 3600.0 / f64::from(gone) * f64::from(percent)).round() as u32)
    }

    /// What the quiet line says instead while it's pointed at, if there's anything to add.
    pub fn more(&self, device: Device, when: u64) -> Option<String> {
        match self.now {
            Some(Reading::Level { .. }) => self.hours().map(|hours| if hours == 0 { "Under 1 h left".into() } else { format!("About {hours} h left") }),
            Some(Reading::Away) if self.last.is_some() && self.at > 0 => {
                let minutes = when.saturating_sub(self.at) / 60;
                let ago = match minutes {
                    0 => "Just now".into(),
                    1..60 => format!("{minutes} min ago"),
                    60..1440 => format!("{} h ago", minutes / 60),
                    1440..2880 => "1 day ago".into(),
                    _ => format!("{} days ago", minutes / 1440),
                };
                // The mouse still shows its level above this. The headset doesn't, so it comes along here.
                Some(if device == Device::Mouse { ago } else { format!("{}%, {}", self.last?, ago.to_lowercase()) })
            }
            _ => None,
        }
    }

    pub fn face(&self, device: Device) -> Face {
        let name = || device.name().to_owned();
        let away = |word, line| Face { ring: None, number: Number::Word(word), bolt: false, awake: false, line };
        match self.now {
            Some(Reading::Level { percent, charging }) => Face { ring: Some(percent), number: Number::Percent(percent), bolt: charging, awake: true, line: name() },
            // How far it is isn't known until it's unplugged, so there's no number to go by.
            Some(Reading::Filling) => Face { ring: self.last, number: Number::None, bolt: true, awake: true, line: "Charging".into() },
            // A mouse is hardly ever switched off, only asleep, and loses next to nothing meanwhile: its level still counts.
            Some(Reading::Away) if device == Device::Mouse => match self.last {
                Some(last) => Face { ring: Some(last), number: Number::Percent(last), ..away("", "Asleep".into()) },
                None => away("Asleep", name()),
            },
            Some(Reading::Away) => away("Off", name()),
            Some(Reading::Busy) => away("In use", format!("By {}", if device == Device::Mouse { "G HUB" } else { "NGENUITY" })),
            // It can only have been unplugged if it was ever there.
            Some(Reading::Missing) => away(if self.last.is_some() { "Unplugged" } else { "Not found" }, name()),
            // Something shows at once, and is put right within a second.
            None => match self.last {
                Some(last) => Face { ring: Some(last), number: Number::Percent(last), bolt: false, awake: true, line: name() },
                None => Face { number: Number::None, ..away("", name()) },
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Percent(u8),
    /// Why there's no number, such as that it's off.
    Word(&'static str),
    /// Only the bolt, or nothing yet.
    None,
}

/// What the popup shows for one of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// How full the ring is. `None` leaves it dim.
    pub ring: Option<u8>,
    pub number: Number,
    pub bolt: bool,
    /// Its drawing is dimmed when it isn't.
    pub awake: bool,
    pub line: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub mouse: Known,
    pub headset: Known,
    /// Where the popup was opened last.
    pub anchor: Option<(i32, i32)>,
}

impl Kept {
    pub fn of(&self, device: Device) -> &Known {
        match device {
            Device::Mouse => &self.mouse,
            Device::Headset => &self.headset,
        }
    }

    pub fn of_mut(&mut self, device: Device) -> &mut Known {
        match device {
            Device::Mouse => &mut self.mouse,
            Device::Headset => &mut self.headset,
        }
    }

    /// Neither has ever been there, so there's nothing to say about either.
    pub fn is_bare(&self) -> bool {
        Device::ALL.into_iter().map(|device| self.of(device)).all(|known| known.last.is_none() && known.now == Some(Reading::Missing))
    }

    /// The level the icon shows.
    pub fn level(&self, prefs: &Prefs) -> Option<u8> {
        match prefs.follow {
            Follow::Mouse if prefs.mouse => self.mouse.last,
            Follow::Headset if prefs.headset => self.headset.last,
            _ => self.lowest(&prefs.shown()),
        }
    }

    /// The lower of the two: of those that are on, a sleeping mouse included, or else of what was last known.
    pub fn lowest(&self, of: &[Device]) -> Option<u8> {
        let on = of.iter().filter_map(|d| match (self.of(*d).now, d) {
            (Some(Reading::Level { percent, .. }), _) => Some(percent),
            (Some(Reading::Away), Device::Mouse) => self.mouse.last,
            _ => None,
        });
        on.min().or_else(|| of.iter().filter_map(|d| self.of(*d).last).min())
    }

    /// When pointing at the icon.
    pub fn words(&self, prefs: &Prefs) -> String {
        let one = |device: Device| {
            let face = self.of(device).face(device);
            let name = device.name();
            match face.number {
                Number::Percent(p) if face.bolt => format!("{name} {p}%, charging"),
                Number::Percent(p) => format!("{name} {p}%"),
                Number::None if face.bolt => format!("{name} charging"),
                Number::Word(_) | Number::None => {
                    let why = if let Number::Word(word) = face.number { word.to_lowercase() } else { "off".into() };
                    match self.of(device).last {
                        Some(last) => format!("{name} {why}, last {last}%"),
                        None => format!("{name} {why}"),
                    }
                }
            }
        };
        prefs.shown().into_iter().map(one).collect::<Vec<_>>().join("\n")
    }

    /// Whatever can't be read, such as something a later version wrote, is left out and the rest still counts.
    pub fn load(path: &Path) -> Self {
        Self::read(path).unwrap_or_default()
    }

    /// An error if the file is there but can't be opened.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let Some(all) = disk::read(path)? else { return Ok(Self::default()) };
        fn part<T: serde::de::DeserializeOwned + Default>(all: &serde_json::Value, name: &str) -> T {
            all.get(name).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
        }
        let mut kept = Self { mouse: part(&all, "mouse"), headset: part(&all, "headset"), anchor: part(&all, "anchor") };
        for device in Device::ALL {
            let known = kept.of_mut(device);
            known.last = known.last.filter(|last| *last <= 100);
        }
        Ok(kept)
    }

    /// Read later than it should have been: what was heard or done meanwhile still counts.
    pub fn after(self, meanwhile: &Self) -> Self {
        let one = |known: Known, new: &Known| match new.at {
            0 => Known { now: new.now, ..known },
            at => Known { last: new.last, at, now: new.now, ..known },
        };
        Self { mouse: one(self.mouse, &meanwhile.mouse), headset: one(self.headset, &meanwhile.headset), anchor: meanwhile.anchor.or(self.anchor) }
    }

    /// Written beside the old one first, so there's always a whole one.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        disk::write(path, &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
    }
}
