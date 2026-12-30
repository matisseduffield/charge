//! Game controllers. PlayStation and Switch ones say how full they are along with every move, so it's enough to listen for a moment. For
//! those that Windows takes for an Xbox controller, Windows knows, though only roughly. Whatever tells its level by Bluetooth is in `bluetooth`.
//!
//! None is asked or changed. By Bluetooth a PlayStation or Switch controller leaves the battery out until a game or Steam has switched it
//! over. Charge doesn't do that, as games that only know the short form would lose it.

use crate::{
    Device, Reading, Step,
    bluetooth::{self, Node},
    find::{Found, Link},
    line::{Hid, Line},
};
use hidapi::{DeviceInfo, HidApi};
use std::time::{Duration, Instant};

pub const SONY: u16 = 0x054C;
pub const NINTENDO: u16 = 0x057E;
pub const MICROSOFT: u16 = 0x045E;

/// PlayStation and Switch controllers by their number.
pub const LISTENED: [(u16, u16, &str); 8] = [
    (SONY, 0x05C4, "DualShock 4"),
    (SONY, 0x09CC, "DualShock 4"),
    (SONY, 0x0BA0, "DualShock 4"),
    (SONY, 0x0CE6, "DualSense"),
    (SONY, 0x0DF2, "DualSense Edge"),
    (NINTENDO, 0x2006, "Joy-Con (L)"),
    (NINTENDO, 0x2007, "Joy-Con (R)"),
    (NINTENDO, 0x2009, "Switch Pro Controller"),
];

/// Sony's own receiver for the DualShock 4. It's there without the controller as well.
const RECEIVER: u16 = 0x0BA0;

pub fn listened(maker: u16, product: u16) -> Option<&'static str> {
    LISTENED.iter().find(|one| (one.0, one.1) == (maker, product)).map(|one| one.2)
}

/// What a report says about the battery. `None` if it's one that leaves it out.
pub fn heard(maker: u16, product: u16, by_bluetooth: bool, report: &[u8]) -> Option<Reading> {
    let byte = |at: usize| report.get(at).copied();
    match (maker, product) {
        (NINTENDO, _) => {
            if !matches!(byte(0)?, 0x21 | 0x30 | 0x31) {
                return None;
            }
            let state = byte(2)? >> 4;
            let step = match state & 0xE {
                8 => Step::Full,
                6 => Step::Medium,
                4 => Step::Low,
                0 | 2 => Step::Empty,
                _ => return None,
            };
            Some(Reading::Rough { step, charging: state & 1 == 1 })
        }
        (_, 0x0CE6 | 0x0DF2) => {
            let state = byte(match (by_bluetooth, byte(0)?) {
                (false, 0x01) => 53,
                (true, 0x31) => 54,
                _ => return None,
            })?;
            match state >> 4 {
                0 => Some(tens(state, false)),
                1 => Some(tens(state, true)),
                2 => Some(Reading::Level { percent: 100, charging: true }),
                // Too warm, or something's wrong with the cable.
                _ => Some(Reading::On),
            }
        }
        _ => {
            let at = match (by_bluetooth, byte(0)?) {
                (false, 0x01) => 30,
                (true, 0x11) => 32,
                _ => return None,
            };
            let state = byte(at)?;
            if product == RECEIVER && byte(at + 1)? & 4 != 0 {
                return Some(Reading::Away);
            }
            match (state & 0x10 != 0, state & 0xF) {
                (cable, 0..=10) => Some(tens(state, cable)),
                (true, 11) => Some(Reading::Level { percent: 100, charging: true }),
                _ => Some(Reading::On),
            }
        }
    }
}

/// Nought stands for up to nine percent, one for ten to nineteen, and ten for all of it.
fn tens(state: u8, charging: bool) -> Reading {
    Reading::Level { percent: ((state & 0xF) * 10 + 5).min(100), charging }
}

/// They speak up to a thousand times a second by cable, and less often by Bluetooth. Some only when something is pressed.
const PATIENCE: Duration = Duration::from_millis(120);

pub fn listen(line: &mut dyn Line, maker: u16, product: u16, by_bluetooth: bool) -> Result<Reading, String> {
    let until = Instant::now() + PATIENCE;
    let mut spoke = false;
    // Not only until the time is up: something made up in a test never waits.
    for _ in 0..200 {
        let left = until.saturating_duration_since(Instant::now());
        let Some(report) = line.receive(left)? else { break };
        spoke = true;
        if let Some(reading) = heard(maker, product, by_bluetooth, &report) {
            return Ok(reading);
        }
        if left.is_zero() {
            break;
        }
    }
    // By Bluetooth it's only there while it's connected.
    Ok(if spoke || by_bluetooth { Reading::On } else { Reading::Away })
}

/// One that Windows takes for an Xbox controller. It has room for four.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub maker: u16,
    pub product: u16,
    /// What kind of battery, and how full, in Windows' numbers.
    pub kind: u8,
    pub level: u8,
}

impl Slot {
    fn reading(&self) -> Option<Reading> {
        // Razer's always say that they're nearly empty.
        if self.maker == 0x1532 {
            return None;
        }
        let step = [Step::Empty, Step::Low, Step::Medium, Step::Full].get(usize::from(self.level)).copied()?;
        match self.kind {
            // Batteries that are changed, and those that are charged.
            2 | 3 => Some(Reading::Rough { step, charging: false }),
            // On a cable, or it doesn't say. That's only of interest if it's one that did once.
            _ => Some(Reading::On),
        }
    }

    fn name(&self) -> String {
        let maker = match self.maker {
            MICROSOFT | 0 => return if matches!(self.product, 0x0B00 | 0x0B05 | 0x0B22) { "Xbox Elite Controller Series 2" } else { "Xbox Controller" }.into(),
            0x046D => "Logitech",
            0x0E6F => "PDP",
            0x0F0D => "Hori",
            0x20D6 | 0x24C6 => "PowerA",
            0x2DC8 => "8BitDo",
            0x3537 => "GameSir",
            _ => return Device::Controller.name().into(),
        };
        format!("{maker} controller")
    }
}

/// Those of them that aren't in `by_bluetooth`, which has the numbers of all that tell their level more exactly.
pub fn xbox(mut slots: Vec<Slot>, by_bluetooth: &[(u16, u16)]) -> Vec<Found> {
    for (maker, product) in by_bluetooth {
        // It may have another number here.
        let same = slots.iter().position(|slot| (slot.maker, slot.product) == (*maker, *product)).or_else(|| slots.iter().position(|slot| slot.maker == *maker));
        if let Some(at) = same {
            slots.remove(at);
        }
    }
    let mut found: Vec<Found> = Vec::new();
    for slot in slots {
        if let Some(reading) = slot.reading() {
            let via = numbered(&format!("{:04X}:{:04X}", slot.maker, slot.product), &found);
            found.push(Found { via, kind: Device::Controller, name: slot.name(), link: Link::Radio, sure: false, reading });
        }
    }
    found
}

/// Of two that are the same the second gets a number behind it.
fn numbered(via: &str, found: &[Found]) -> String {
    let taken = |via: &str| found.iter().any(|other| other.via == via);
    (1..).map(|at| if at == 1 { via.to_owned() } else { format!("{via}#{at}") }).find(|via| !taken(via)).unwrap_or_default()
}

/// All that Bluetooth itself has nothing about.
pub fn read(api: &HidApi, nodes: &[Node], skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for info in api.device_list().filter(|d| d.usage_page() == 1 && matches!(d.usage(), 4 | 5)) {
        let Some(name) = listened(info.vendor_id(), info.product_id()) else { continue };
        if let Some(one) = one(api, nodes, info, name, &found, skip) {
            found.push(one);
        }
    }
    found.extend(xbox(crate::windows::slots(), &told(nodes)));
    // Only now, or the second of two that are the same would have the number of the first.
    found.retain(|one| !skip(&one.via));
    found
}

/// The numbers of all controllers that are connected by Bluetooth and tell their level that way.
fn told(nodes: &[Node]) -> Vec<(u16, u16)> {
    let live = bluetooth::gather(nodes, |_| false, |_| false, |_| true);
    let mine = |via: &str, node: &&Node| bluetooth::address(&node.id).is_some_and(|address| via.strip_prefix("bt/") == Some(&address));
    live.iter().filter(|one| one.is_live()).filter_map(|one| nodes.iter().filter(|node| mine(&one.via, node)).find_map(|node| bluetooth::product(&node.id))).collect()
}

fn one(api: &HidApi, nodes: &[Node], info: &DeviceInfo, name: &str, found: &[Found], skip: &dyn Fn(&str) -> bool) -> Option<Found> {
    let (maker, product, path) = (info.vendor_id(), info.product_id(), info.path().to_string_lossy());
    let by_bluetooth = path.to_ascii_uppercase().contains("{00001124");
    // On a cable a Switch controller has to be talked into speaking. A made-up one is some other controller in disguise.
    if maker == NINTENDO && !by_bluetooth || !by_bluetooth && is_made_up(&path) {
        return None;
    }
    // By Bluetooth its serial number is its address.
    let address = info.serial_number().map(|serial| serial.replace([':', '-'], "").to_ascii_uppercase()).filter(|serial| by_bluetooth && serial.len() == 12);
    let via = numbered(&address.as_ref().map_or_else(|| format!("{maker:04X}:{product:04X}"), |address| format!("bt/{address}")), found);
    // It isn't listened to if it's left out anyway.
    let gone = skip(&via) || address.is_some_and(|address| nodes.iter().any(|node| node.connected == Some(false) && bluetooth::address(&node.id).as_ref() == Some(&address)));
    let reading = if gone {
        Reading::Away
    } else {
        // Whatever goes wrong, it's there. A game may have it to itself.
        Hid::open(api, info).and_then(|mut line| listen(&mut line, maker, product, by_bluetooth)).unwrap_or(Reading::On)
    };
    let link = if by_bluetooth { Link::Bluetooth } else if product == RECEIVER { Link::Radio } else { Link::Cable };
    Some(Found { via, kind: Device::Controller, name: name.into(), link, sure: false, reading })
}

/// It hangs on something that's only a program, and on no plug.
fn is_made_up(path: &str) -> bool {
    // \\?\HID#VID_054C&PID_05C4#7&1a2b&0&0000#{…} is HID\VID_054C&PID_05C4\7&1a2b&0&0000 in Windows' list.
    let id = path.trim_start_matches(r"\\?\").split("#{").next().unwrap_or_default().replace('#', r"\");
    crate::windows::above(&id).iter().any(|above| above.to_ascii_uppercase().starts_with(r"ROOT\"))
}
