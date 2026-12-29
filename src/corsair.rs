//! Corsair. What its devices say is from ckb-next, HeadsetControl and OpenMouse. Only questions are asked, and nothing is
//! switched over to being controlled by a program.

use crate::{
    Device, Reading,
    compx,
    family::{Family, Told, at, level},
    find::{Found, Link, plain},
    line::{Hid, Line, ask, padded},
    seen::Seen,
};
use hidapi::HidApi;
use std::time::Duration;

const CORSAIR: u16 = 0x1B1C;

/// The Void and HS headsets.
fn void(line: &mut dyn Line, _: u16) -> Told {
    let answer = ask(line, &[0xC9, 0x64], Duration::from_millis(1000), |r| match r {
        [_, _, percent, _, state, ..] => Some((percent & 0x7F, *state)),
        _ => None,
    })?;
    Ok(match answer {
        Some((percent, state @ (1 | 2 | 4 | 5))) => level(percent, state >= 4),
        _ => Reading::Away,
    })
}

/// How everything Corsair makes now is asked: a place to ask, a property, and a number that comes back.
pub struct Bragi<'a> {
    line: &'a mut dyn Line,
    /// What goes before each question. Which of the three it is shows from the first answer.
    before: Option<&'static [u8]>,
}

/// The receiver, or the device itself if it's on a cable.
const ITSELF: u8 = 0x08;
const BATTERY: u8 = 0x0F;
const CHARGING: u8 = 0x10;
const PRODUCT: u8 = 0x12;
const CHILDREN: u8 = 0x36;

impl<'a> Bragi<'a> {
    pub fn new(line: &'a mut dyn Line) -> Self {
        Self { line, before: None }
    }

    fn get(&mut self, target: u8, property: u8) -> Result<Option<u32>, String> {
        const WAYS: [&[u8]; 3] = [&[0x02], &[0x00, 0x02], &[0x00]];
        let mut fault = None;
        let ways: Vec<&'static [u8]> = self.before.map_or(WAYS.to_vec(), |way| vec![way]);
        for before in ways {
            // Reports with a number bring it back in front of the answer.
            let skip = usize::from(before != [0x00]);
            let question = padded(&[before, &[target, 0x02, property]].concat(), 64 + usize::from(before[0] == 0));
            let answer = ask(self.line, &question, Duration::from_millis(300), |r| match r.get(skip..)? {
                [from, 0x02, 0x00, a, b, c, d, ..] if *from == target & 0x07 => Some(Some(u32::from_le_bytes([*a, *b, *c, *d]))),
                [from, 0x02, 1..=0xFF, ..] if *from == target & 0x07 => Some(None),
                _ => None,
            });
            match answer {
                Ok(Some(value)) => {
                    self.before = Some(before);
                    return Ok(value);
                }
                Ok(None) => {}
                Err(why) => fault = Some(why),
            }
        }
        fault.map_or(Ok(None), Err)
    }

    /// Each device with a battery: its place, its own product number if it has one, and its reading.
    pub fn batteries(&mut self) -> Result<Vec<(u8, Option<u16>, Reading)>, String> {
        let mut all = Vec::new();
        let children = self.get(ITSELF, CHILDREN)?.filter(|bits| bits & 0xFE != 0);
        if self.before.is_none() {
            return Ok(all);
        }
        let behind = (1..=7u8).filter(|child| children.map_or(*child <= 3, |bits| bits >> child & 1 == 1)).map(|child| ITSELF | child);
        for target in behind.chain([ITSELF]) {
            if target == ITSELF && !all.is_empty() {
                break;
            }
            let mut tenths = None;
            // Right after it wakes up it says nought, or something that can't be.
            for _ in 0..3 {
                tenths = self.get(target, BATTERY)?;
                if !matches!(tenths, Some(0 | 1001..)) {
                    break;
                }
            }
            let Some(tenths @ 0..=1000) = tenths else { continue };
            let product = if target == ITSELF { None } else { self.get(target, PRODUCT)?.and_then(|id| u16::try_from(id).ok()).filter(|id| *id != 0) };
            let charging = matches!(self.get(target, CHARGING)?, Some(1 | 3));
            all.push((target, product, level(((tenths + 5) / 10) as u8, charging)));
        }
        Ok(all)
    }
}

/// Those that can be told by their number, by cable as well as through a receiver.
const MICE: [(u16, &str); 9] = [
    (0x1B4C, "Ironclaw"),
    (0x1B66, "Ironclaw"),
    (0x1B80, "Dark Core RGB Pro"),
    (0x1B81, "Dark Core RGB Pro"),
    (0x1B7E, "Dark Core RGB Pro SE"),
    (0x1B7F, "Dark Core RGB Pro SE"),
    (0x1B5E, "Harpoon"),
    (0x1B65, "Harpoon"),
    (0x2B22, "Scimitar Elite SE"),
];
const HEADSETS: [(u16, &str); 7] =
    [(0x2A08, "Void v2"), (0x2A02, "Virtuoso Max"), (0x0A97, "HS80 Max"), (0x0A64, "Virtuoso XT"), (0x0A62, "Virtuoso XT"), (0x0A3E, "Virtuoso SE"), (0x0A3D, "Virtuoso SE")];
/// The receivers that anything can belong to.
const RECEIVERS: [u16; 3] = [0x1BDC, 0x1BA6, 0x2B00];

/// What it is and is called, by its own number and what's plugged in calls itself. `None` for keyboards and what isn't known.
fn which(own: Option<u16>, plugged: u16, called: &str) -> Option<(Device, String)> {
    let id = own.unwrap_or(plugged);
    let known = |of: &[(u16, &str)]| of.iter().find(|(product, _)| *product == id).map(|(_, name)| (*name).to_owned());
    if let Some(name) = known(&MICE) {
        return Some((Device::Mouse, name));
    }
    if let Some(name) = known(&HEADSETS) {
        return Some((Device::Headset, name));
    }
    let called = plain(called);
    let lower = called.to_lowercase();
    let name = if lower.contains("receiver") || lower.contains("dongle") { String::new() } else { called };
    // All of its headsets have such numbers.
    if matches!(id >> 8, 0x0A | 0x2A) {
        return Some((Device::Headset, name));
    }
    let is_mouse = ["m55", "m65", "m75", "katar", "sabre", "harpoon", "ironclaw", "dark core", "darkstar", "scimitar", "nightsabre"].iter().any(|word| lower.contains(word));
    is_mouse.then_some((Device::Mouse, name))
}

/// The ones that are asked that way. One receiver may have several behind it.
pub fn read(api: &HidApi, seen: &mut Seen, wanted: &dyn Fn(Device) -> bool, skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut busy: Vec<u16> = Vec::new();
    for info in api.device_list().filter(|d| d.vendor_id() == CORSAIR) {
        let product = info.product_id();
        let known = MICE.iter().chain(&HEADSETS).any(|(id, _)| *id == product) || RECEIVERS.contains(&product);
        let fits = info.usage_page() == 0xFF42 || known && (info.usage_page() >= 0xFF00 || info.interface_number() == 4);
        let base = format!("1B1C:{product:04X}");
        if !fits || FAMILIES.iter().any(|f| f.product(product).is_some()) || found.iter().any(|f| f.via.starts_with(&base)) || skip(&base) {
            continue;
        }
        let mut line = match Hid::open(api, info) {
            Ok(line) => line,
            Err(why) => {
                seen.failed(format!("{base}: opening failed: {why}"));
                busy.push(product);
                continue;
            }
        };
        match Bragi::new(&mut line).batteries() {
            Ok(all) => {
                for (target, own, reading) in all {
                    let Some((kind, name)) = which(own, product, info.product_string().unwrap_or_default()) else { continue };
                    let via = if target == ITSELF { base.clone() } else { format!("{base}/{}", target & 7) };
                    let link = if target == ITSELF && !matches!(product >> 8, 0x0A | 0x2A) { Link::Cable } else { Link::Radio };
                    if wanted(kind) && !skip(&via) {
                        found.push(Found { via, kind, name, link, sure: false, reading });
                    }
                }
            }
            Err(why) => seen.failed(format!("{base}: {:04X}/{:04X}: {why}", info.usage_page(), info.usage())),
        }
    }
    // Plugged in for certain, but silent: the headset is off, or another program has it.
    for (product, name) in HEADSETS {
        let via = format!("1B1C:{product:04X}");
        let there = api.device_list().any(|d| (d.vendor_id(), d.product_id()) == (CORSAIR, product));
        if there && wanted(Device::Headset) && !skip(&via) && !found.iter().any(|f| f.via.starts_with(&via)) {
            let reading = if busy.contains(&product) { Reading::Busy } else { Reading::Away };
            found.push(Found { via, kind: Device::Headset, name: name.into(), link: Link::Radio, sure: true, reading });
        }
    }
    found
}

pub const FAMILIES: &[Family] = &[
    Family {
        maker: CORSAIR,
        kind: Device::Headset,
        at: &[at(0xFFC5, 0x0001), at(0xFF00, 0)],
        ask: void,
        seldom: false,
        products: &[
            (0x1B1C, Link::Radio, "Void"),
            (0x1B27, Link::Radio, "Void"),
            (0x0A14, Link::Radio, "Void Pro"),
            (0x0A16, Link::Radio, "Void Pro"),
            (0x0A17, Link::Radio, "Void Pro"),
            (0x0A1D, Link::Radio, "Void Pro"),
            (0x0A1A, Link::Radio, "Void Pro"),
            (0x1B2A, Link::Radio, "Void"),
            (0x1B23, Link::Radio, "Void"),
            (0x1B29, Link::Radio, "Void"),
            (0x0A55, Link::Radio, "Void Elite"),
            (0x0A51, Link::Radio, "Void Elite"),
            (0x0A52, Link::Radio, "Void Elite"),
            (0x0A75, Link::Radio, "Void Elite"),
            (0x0A56, Link::Radio, "Void Elite"),
            (0x0A38, Link::Radio, "HS70"),
            (0x0A4F, Link::Radio, "HS70 Pro"),
            (0x0A2B, Link::Radio, "HS70 SE"),
        ],
    },
    Family {
        maker: CORSAIR,
        kind: Device::Mouse,
        at: &[at(0xFF02, 0x0002)],
        ask: compx::battery,
        seldom: false,
        products: &[(0x2B2A, Link::Radio, "Sabre v2 Pro"), (0x2B34, Link::Radio, "Sabre v2 Pro"), (0x2B35, Link::Radio, "Sabre v2 Pro"), (0x2B28, Link::Radio, "Sabre v2 Pro")],
    },
];
