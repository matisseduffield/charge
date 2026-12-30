//! Logitech's HID++, as far as the battery goes. Only questions are asked, nothing in the devices is changed. What they mean is
//! from Logitech's own papers on it, and from Solaar and HeadsetControl for what those leave out.

use crate::{
    Device, Reading,
    family::{Family, SELDOM, Told, at, between},
    find::{Found, Link, Memory, plain},
    line::{Hid, Line, ask, listen},
    seen::Seen,
};
use hidapi::{DeviceInfo, HidApi};
use std::time::{Duration, Instant};

pub const LOGITECH: u16 = 0x046D;
/// Lightspeed receivers. The mouse is number 1 behind them, and few take a second device.
const LIGHTSPEED: [u16; 9] = [0xC539, 0xC53A, 0xC547, 0xC54D, 0xC53D, 0xC53F, 0xC541, 0xC545, 0xC54F];
/// Unifying, the small ones that came with one device, and Bolt. These have a list of what belongs to them.
const RECEIVERS: [u16; 17] = [0xC52B, 0xC532, 0xC548, 0xC52F, 0xC518, 0xC51A, 0xC51B, 0xC521, 0xC525, 0xC526, 0xC52E, 0xC531, 0xC534, 0xC535, 0xC537, 0xC517, 0xC52D];
const BOLT: u16 = 0xC548;
/// Behind a cable or Bluetooth there's only the device itself.
const ITSELF: u8 = 0xFF;
/// In the low half of the fourth byte, to tell our answers from those for G HUB.
const OURS: u8 = 0x0A;
const WAIT: Duration = Duration::from_millis(500);

const UNIFIED: u16 = 0x1004;
const STATUS: u16 = 0x1000;
const VOLTAGE: u16 = 0x1001;
const HEADSET_VOLTAGE: u16 = 0x1F20;
const NAME: u16 = 0x0005;

#[derive(Debug, PartialEq)]
pub enum Fault {
    /// No answer, or the receiver says it can't reach the mouse.
    Silent,
    /// The mouse answered, but has nothing here that we know.
    Unknown,
    /// It's from before 2010 or so, and speaks the first version.
    Old,
    Broken(String),
}

enum Answer {
    Said([u8; 16]),
    Refused,
    /// It knows the question, but not now.
    Occupied,
    Unreachable,
    Old,
}

fn question(line: &mut dyn Line, device: u8, feature: u8, function: u8, with: &[u8]) -> Result<[u8; 16], Fault> {
    let call = function << 4 | OURS;
    let mut bytes = [0u8; 20];
    bytes[..4].copy_from_slice(&[0x11, device, feature, call]);
    bytes[4..4 + with.len()].copy_from_slice(with);
    let pick = |r: &[u8]| match r {
        [0x11, d, f, c, rest @ ..] if (*d, *f, *c) == (device, feature, call) && rest.len() >= 16 => Some(Answer::Said(rest[..16].try_into().ok()?)),
        [0x11, d, 0xFF, f, c, 0x08, ..] if (*d, *f, *c) == (device, feature, call) => Some(Answer::Occupied),
        [0x11, d, 0xFF, f, c, ..] if (*d, *f, *c) == (device, feature, call) => Some(Answer::Refused),
        [0x10, d, 0x8F, f, c, 0x01, ..] if (*d, *f, *c) == (device, feature, call) => Some(Answer::Old),
        [0x10, d, 0x8F, f, c, ..] if (*d, *f, *c) == (device, feature, call) => Some(Answer::Unreachable),
        _ => None,
    };
    // Waking up can cost it the first question.
    for again in [false, true] {
        match ask(line, &bytes, WAIT, pick).map_err(Fault::Broken)? {
            Some(Answer::Said(answer)) => {
                // Or it was only slow, and answers both. That it doesn't have one feature looks just like the answer about the
                // next, so the second has to be out of the way first.
                if again && feature == 0 && answer[0] == 0 {
                    listen(line, WAIT, pick).map_err(Fault::Broken)?;
                }
                return Ok(answer);
            }
            Some(Answer::Refused) => return Err(Fault::Unknown),
            Some(Answer::Unreachable) => return Err(Fault::Silent),
            Some(Answer::Old) => return Err(Fault::Old),
            Some(Answer::Occupied) | None => {}
        }
    }
    Err(Fault::Silent)
}

/// Where the mouse keeps a feature, if it has it.
fn place(line: &mut dyn Line, device: u8, feature: u16) -> Result<Option<u8>, Fault> {
    let at = question(line, device, 0, 0, &feature.to_be_bytes())?[0];
    Ok((at != 0).then_some(at))
}

pub fn battery(line: &mut dyn Line, device: u8) -> Result<Reading, Fault> {
    if let Some(at) = place(line, device, UNIFIED)? {
        let [percent, steps, state, ..] = question(line, device, at, 1, &[])?;
        // Some only know roughly how full they are, and leave the percentage at nothing.
        let percent = match (percent, steps) {
            (0, s) if s & 8 != 0 => 90,
            (0, s) if s & 4 != 0 => 50,
            (0, s) if s & 2 != 0 => 20,
            (0, s) if s & 1 != 0 => 5,
            (p, _) => p.min(100),
        };
        return Ok(Reading::Level { percent, charging: matches!(state, 1..=3) });
    }
    if let Some(at) = place(line, device, STATUS)? {
        let [percent, _, state, ..] = question(line, device, at, 0, &[])?;
        // The percentage only counts while it's in use. Otherwise nought means that it can't tell.
        return Ok(match (percent, state) {
            (0, 3) => Reading::Level { percent: 100, charging: true },
            (0, 1 | 2 | 4) => Reading::Filling,
            (0, 5..) => Reading::On,
            _ => Reading::Level { percent: percent.min(100), charging: matches!(state, 1..=4) },
        });
    }
    if let Some(at) = place(line, device, VOLTAGE)? {
        let [high, low, flags, ..] = question(line, device, at, 0, &[])?;
        // The charger lifts the voltage, so meanwhile it says nothing about how full it is.
        return Ok(if flags & 0x80 != 0 { Reading::Filling } else { Reading::Level { percent: from_voltage(u16::from_be_bytes([high, low])), charging: false } });
    }
    Err(Fault::Unknown)
}

/// Straight lines between points measured on batteries like this one.
pub fn from_voltage(millivolts: u16) -> u8 {
    const POINTS: [(u16, u8); 13] = [
        (4186, 100), (4067, 90), (3989, 80), (3922, 70), (3859, 60), (3811, 50), (3778, 40), (3751, 30), (3717, 20), (3671, 10), (3646, 5), (3579, 2), (3500, 0),
    ];
    between(millivolts, &POINTS)
}

/// One of the few numbers a device or receiver of the first version keeps, asked for by its place. `None` if nothing comes back,
/// and nothing within that if it refuses.
fn number(line: &mut dyn Line, device: u8, long: bool, place: u8, with: u8) -> Result<Option<Option<Vec<u8>>>, String> {
    let what = if long { 0x83 } else { 0x81 };
    ask(line, &[0x10, device, what, place, with, 0, 0], WAIT, |r| match r {
        [0x10 | 0x11, d, w, p, rest @ ..] if (*d, *w, *p) == (device, what, place) && (!long || rest.first() == Some(&with)) => Some(Some(rest.to_vec())),
        [0x10, d, 0x8F, w, p, ..] if (*d, *w, *p) == (device, what, place) => Some(None),
        _ => None,
    })
}

/// The battery of one that speaks the first version.
pub fn old_battery(line: &mut dyn Line, device: u8) -> Result<Reading, Fault> {
    // The two places say it in different ways.
    let charging = |state: u8| matches!(state, 0x21..=0x26);
    let charges = |state: u8| matches!(state >> 6, 1 | 2);
    let mut said = |place| number(line, device, false, place, 0).map_err(Fault::Broken)?.ok_or(Fault::Silent);
    match said(0x0D)?.as_deref() {
        Some([percent @ 0..=100, _, state, ..]) => return Ok(Reading::Level { percent: *percent, charging: charges(*state) }),
        Some(_) => return Err(Fault::Unknown),
        None => {}
    }
    match said(0x07)?.as_deref() {
        // It only knows seven steps.
        Some([step @ 1..=7, state, ..]) => Ok(Reading::Level { percent: [5, 10, 20, 35, 50, 75, 100][usize::from(*step) - 1], charging: charging(*state) }),
        _ => Err(Fault::Unknown),
    }
}

/// What a device calls itself. `None` if it's neither a mouse nor a headset.
pub fn name(line: &mut dyn Line, device: u8) -> Result<Option<(Device, String)>, Fault> {
    let Some(at) = place(line, device, NAME)? else { return Ok(Some((Device::Mouse, String::new()))) };
    let kind = match question(line, device, at, 2, &[])?[0] {
        3..=5 => Device::Mouse,
        8 => Device::Headset,
        _ => return Ok(None),
    };
    let long = usize::from(question(line, device, at, 0, &[])?[0]).min(60);
    let mut letters = Vec::new();
    while letters.len() < long {
        letters.extend(question(line, device, at, 1, &[letters.len() as u8])?);
    }
    letters.truncate(long);
    Ok(Some((kind, calm(kind, &plain(&String::from_utf8_lossy(&letters))))))
}

/// Some of the names are shouted.
fn calm(kind: Device, name: &str) -> String {
    let words: Vec<String> = name
        .split(' ')
        .map(|word| match word {
            "PRO" => "Pro".into(),
            "PLUS" | "HERO" | "SUPERLIGHT" | "VERTICAL" | "ANYWHERE" | "MASTER" => word[..1].to_owned() + &word[1..].to_lowercase(),
            _ => word.into(),
        })
        .collect();
    let name = words.join(" ");
    match name.as_str() {
        // The two that don't say all of it.
        "Pro X" if kind == Device::Mouse => "G Pro X Superlight".into(),
        "Pro X 2" if kind == Device::Mouse => "G Pro X Superlight 2".into(),
        _ if name.starts_with("Pro ") => format!("G {name}"),
        _ => name,
    }
}

/// Which places behind a receiver are taken, by what, going by its own list: `None` for a keyboard and so on.
/// The other answer is that it has no such list.
pub fn taken(line: &mut dyn Line, bolt: bool) -> Result<Option<Vec<(u8, Option<String>)>>, String> {
    let mut all = Vec::new();
    for device in 1..=6u8 {
        let (what, kind_at) = if bolt { (0x50 + device, 1) } else { (0x1F + device, 7) };
        let about = match number(line, ITSELF, true, 0xB5, what)? {
            Some(Some(about)) => about,
            Some(None) => continue,
            None if device == 1 => return Ok(None),
            // It has a list, and was only too slow: whatever is there is asked itself.
            None => {
                all.push((device, Some(String::new())));
                continue;
            }
        };
        // A mouse, a trackball, or one that it can't tell.
        if !matches!(about.get(kind_at).map(|kind| kind & 0x0F), Some(0 | 2 | 8)) {
            all.push((device, None));
            continue;
        }
        let name = if bolt { None } else { number(line, ITSELF, true, 0xB5, 0x3F + device)?.flatten() };
        let name = name.and_then(|n| Some(String::from_utf8_lossy(n.get(2..2 + usize::from(*n.get(1)?))?).into_owned()));
        all.push((device, Some(plain(&name.unwrap_or_default()))));
    }
    Ok(Some(all))
}

/// Both paths of it: long questions go out on one, short ones on the other, and answers come in on either.
fn open(api: &HidApi, info: &DeviceInfo) -> Result<Hid, String> {
    let short = if info.usage_page() == 0xFF43 { info.usage() & 0xFF00 | 0x01 } else { 1 };
    let mut line = Hid::open(api, info)?;
    line.also = api
        .device_list()
        .find(|d| (d.vendor_id(), d.product_id(), d.usage_page(), d.usage(), d.interface_number()) == (LOGITECH, info.product_id(), info.usage_page(), short, info.interface_number()))
        .and_then(|d| d.open_device(api).ok());
    line.by_the_other = Some(0x10);
    Ok(line)
}

/// What its name is remembered by. Not by `via`: which of two receivers is the first changes when one is taken out.
fn key(info: &DeviceInfo, device: u8) -> String {
    format!("{}/{device}", info.path().to_string_lossy())
}

/// One of them, if it's a mouse or a headset with a battery. `called` is what its receiver has it down as.
fn one(line: &mut dyn Line, memory: &mut Memory, seen: &mut Seen, key: String, (via, device, link): (String, u8, Link), called: Option<String>) -> Option<Found> {
    let known = memory.names.get(&key).cloned();
    if known == Some(None) {
        return None;
    }
    let mut old = false;
    let reading = match battery(line, device) {
        Err(Fault::Old) => {
            old = true;
            old_battery(line, device)
        }
        other => other,
    };
    let reading = match reading {
        Ok(reading) => reading,
        Err(Fault::Silent) => Reading::Away,
        // Its receiver is there and only stumbled, as they do now and then with a mouse asleep. That doesn't mean that the mouse is gone.
        Err(Fault::Broken(why)) if link == Link::Radio => {
            seen.failed(format!("{via}: {why}"));
            Reading::Away
        }
        Err(why) => {
            // Everything with a cable for good ends up here, and there's nothing wrong with that.
            if link != Link::Cable {
                seen.failed(format!("{via} answered, but: {why:?}"));
            }
            return None;
        }
    };
    let known = match known.flatten() {
        None if reading != Reading::Away => {
            let new = if old { Some((Device::Mouse, called.unwrap_or_default())) } else { name(line, device).unwrap_or(Some((Device::Mouse, String::new()))) };
            // Not remembered while it didn't say, so it's asked again.
            if new.as_ref().is_none_or(|(_, name)| !name.is_empty()) {
                memory.names.insert(key, new.clone());
            }
            Some(new?)
        }
        known => known,
    };
    let (kind, name) = known.unwrap_or((Device::Mouse, String::new()));
    Some(Found { via, kind, name, link, sure: false, reading })
}

pub fn read(api: &HidApi, memory: &mut Memory, seen: &mut Seen, wanted: &dyn Fn(Device) -> bool, skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut found = Vec::new();
    if !wanted(Device::Mouse) {
        return found;
    }
    let by_bluetooth = |d: &DeviceInfo| {
        let path = d.path().to_string_lossy().to_lowercase();
        path.contains("{00001812-") || path.contains("{00001124-")
    };
    let speaks = |d: &&DeviceInfo| {
        d.vendor_id() == LOGITECH
            && match (d.usage_page(), d.usage()) {
                (0xFF00, 0x0002) => true,
                (0xFF43, 0x0202) => by_bluetooth(d),
                (0xFF43, 0x0302) => matches!(d.product_id(), 0xC54F | 0xC0A9 | 0xC0A4),
                _ => false,
            }
    };
    let mut paths: Vec<_> = api.device_list().filter(speaks).collect();
    // By cable first: while it charges the receiver may still answer for it with something old.
    let is_receiver = |product: u16| LIGHTSPEED.contains(&product) || RECEIVERS.contains(&product);
    paths.sort_by_key(|d| is_receiver(d.product_id()));
    for (at, info) in paths.iter().enumerate() {
        let product = info.product_id();
        // Two of the same receiver are told apart by which comes first.
        let same = paths[..at].iter().filter(|d| d.product_id() == product).count();
        let base = if same == 0 { format!("046D:{product:04X}") } else { format!("046D:{product:04X}#{}", same + 1) };
        let bluetooth = if by_bluetooth(info) { crate::bluetooth::address(&info.path().to_string_lossy()).map(|address| format!("bt/{address}")) } else { None };
        let link = if by_bluetooth(info) { Link::Bluetooth } else { Link::Cable };
        let itself = bluetooth.unwrap_or_else(|| base.clone());
        if !is_receiver(product) && (skip(&itself) || memory.names.get(&key(info, ITSELF)) == Some(&None)) {
            continue;
        }
        let mut line = match open(api, info) {
            Ok(line) => line,
            Err(why) => {
                seen.failed(format!("{base}: opening failed: {why}"));
                if LIGHTSPEED.contains(&product) {
                    found.push(Found { via: format!("{base}/1"), kind: Device::Mouse, name: String::new(), link: Link::Radio, sure: false, reading: Reading::Busy });
                }
                continue;
            }
        };
        if !is_receiver(product) {
            found.extend(one(&mut line, memory, seen, key(info, ITSELF), (itself, ITSELF, link), None).filter(|f| wanted(f.kind)));
        } else if LIGHTSPEED.contains(&product) {
            for device in 1..=2 {
                let via = format!("{base}/{device}");
                // Hardly anyone has a second one there, and nobody should wait for that each time the popup opens.
                let has_second = matches!(memory.names.get(&key(info, 2)), Some(Some(_)));
                if device == 2 && !has_second && memory.seldom.get(&via).is_some_and(|(since, _)| since.elapsed() < SELDOM) {
                    break;
                }
                let hidden = skip(&via);
                let is_there = if hidden { None } else { one(&mut line, memory, seen, key(info, device), (via.clone(), device, Link::Radio), None) };
                // Nothing is behind the second place if nothing answers at the first, unless there was before.
                let more = hidden || has_second || is_there.as_ref().is_some_and(Found::is_live) || memory.names.get(&key(info, device)) == Some(&None);
                if device == 2 && !is_there.as_ref().is_some_and(Found::is_live) {
                    memory.seldom.insert(via, (Instant::now(), Reading::Away));
                }
                found.extend(is_there);
                if !more {
                    break;
                }
            }
        } else {
            let list = match taken(&mut line, product == BOLT) {
                Ok(list) => list.unwrap_or_else(|| vec![(1, Some(String::new()))]),
                Err(why) => {
                    seen.failed(format!("{base}: {why}"));
                    continue;
                }
            };
            for (device, called) in list {
                let via = format!("{base}/{device}");
                if called.is_some() && !skip(&via) {
                    found.extend(one(&mut line, memory, seen, key(info, device), (via, device, Link::Radio), called));
                }
            }
        }
    }
    found
}

/// The headsets that say their battery's voltage. How far down each voltage is differs from one to the next.
pub fn headset(line: &mut dyn Line, product: u16) -> Told {
    let ask = |line: &mut dyn Line| -> Result<Reading, Fault> {
        let Some(at) = place(line, ITSELF, HEADSET_VOLTAGE)? else { return Err(Fault::Unknown) };
        let [high, low, state, ..] = question(line, ITSELF, at, 0, &[])?;
        let millivolts = u16::from_be_bytes([high, low]);
        Ok(match state {
            3 => Reading::Filling,
            _ if millivolts < 2500 => Reading::Away,
            _ => Reading::Level { percent: between(millivolts, curve(product)), charging: false },
        })
    };
    match ask(line) {
        Ok(reading) => Ok(reading),
        // The receiver answers in its stead, with a refusal, while the headset is off.
        Err(Fault::Silent | Fault::Unknown | Fault::Old) => Ok(Reading::Away),
        Err(Fault::Broken(why)) => Err(why),
    }
}

fn curve(product: u16) -> &'static [(u16, u8)] {
    match product {
        0x0A66 => &[(4200, 100), (3850, 50), (3790, 30), (3750, 20), (3680, 5), (3330, 0)],
        0x0AC4 => &[(4175, 100), (3817, 50), (3766, 30), (3730, 20), (3664, 5), (3310, 0)],
        0x0A5C | 0x0A89 | 0x0A5B | 0x0A87 | 0x0AFE => &[(4100, 100), (3950, 80), (3850, 60), (3750, 40), (3650, 20), (3500, 10), (3300, 5), (3150, 0)],
        0x0AA7 | 0x0AFB => &[(4150, 100), (3830, 50), (3780, 30), (3740, 20), (3670, 5), (3320, 0)],
        0x0AB5 => &[
            (4175, 100), (4127, 95), (4086, 90), (4054, 85), (4001, 80), (3968, 75), (3944, 70), (3914, 65), (3875, 60), (3840, 55), (3818, 50), (3800, 45), (3783, 40), (3771, 35), (3759, 30),
            (3744, 25), (3725, 20), (3695, 15), (3675, 10), (3630, 5), (3341, 0),
        ],
        0x0AAA | 0x0ABA => &[
            (4102, 100), (4046, 95), (3993, 90), (3950, 85), (3915, 80), (3877, 75), (3838, 70), (3809, 65), (3789, 60), (3772, 55), (3758, 50), (3747, 45), (3736, 40), (3722, 35), (3707, 30),
            (3687, 25), (3661, 20), (3644, 15), (3548, 10), (3426, 5), (3293, 0),
        ],
        _ => &[(4100, 100), (3850, 50), (3780, 30), (3730, 20), (3650, 5), (3300, 0)],
    }
}

pub const FAMILIES: &[Family] = &[
    Family {
        maker: LOGITECH,
        kind: Device::Headset,
        at: &[at(0xFF43, 0x0202)],
        ask: headset,
        seldom: false,
        products: &[
            (0x0A66, Link::Radio, "G533"),
            (0x0A5C, Link::Radio, "G633"),
            (0x0A89, Link::Radio, "G635"),
            (0x0A5B, Link::Radio, "G933"),
            (0x0A87, Link::Radio, "G935"),
            (0x0AB5, Link::Radio, "G733"),
            (0x0AFE, Link::Radio, "G733"),
            (0x0B1F, Link::Radio, "G733"),
            (0x0AA7, Link::Radio, "G Pro"),
            (0x0AAA, Link::Radio, "G Pro X"),
            (0x0ABA, Link::Radio, "G Pro X"),
            (0x0AFB, Link::Radio, "G Pro X 2"),
            (0x0AFC, Link::Radio, "G Pro X 2"),
        ],
    },
    Family { maker: LOGITECH, kind: Device::Headset, at: &[at(0x000C, 0x0001)], ask: headset, seldom: false, products: &[(0x0AC4, Link::Radio, "G535")] },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Says what it is, is called and holds, whatever it's asked.
    struct Made(u8, &'static [u8], Vec<Vec<u8>>);

    impl Line for Made {
        fn send(&mut self, q: &[u8]) -> Result<(), String> {
            let mut r = [&q[..4], &[0; 16]].concat();
            match (q[2], q[3] >> 4) {
                (0, _) => r[4] = q[5].max(1),
                (5, 0) => r[4] = self.1.len() as u8,
                (5, 1) => r[4..4 + self.1.len()].copy_from_slice(self.1),
                (5, _) => r[4] = self.0,
                _ => r[4] = 50,
            }
            self.2.push(r);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.2.pop())
        }
    }

    #[test]
    fn a_receiver_that_becomes_the_first_keeps_its_own_names() {
        let (mut memory, mut seen) = (Memory::default(), Seen::default());
        let mut ask = |path: &str, kind, name| one(&mut Made(kind, name, Vec::new()), &mut memory, &mut seen, path.into(), ("046D:C547/1".into(), 1, Link::Radio), None).map(|found| found.name);
        assert_eq!(ask("a/1", 0, b"G915"), None);
        // The keyboard's receiver was taken out, so the mouse's is the first now.
        assert_eq!(ask("b/1", 3, b"G502"), Some("G502".into()));
    }

    /// A receiver that takes no question.
    struct Stumbles;

    impl Line for Stumbles {
        fn send(&mut self, _: &[u8]) -> Result<(), String> {
            Err("A device attached to the system is not functioning. (os error 31)".into())
        }
        fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }
    }

    #[test]
    fn a_mouse_is_not_gone_because_its_receiver_stumbles() {
        let ask = |link| {
            let mut seen = Seen::default();
            (one(&mut Stumbles, &mut Memory::default(), &mut seen, "a/1".into(), ("046D:C54D/1".into(), 1, link), None).map(|found| found.reading), seen.is_fine())
        };
        // It's still written down, and the list of what's plugged in is made anew.
        assert_eq!(ask(Link::Radio), (Some(Reading::Away), false));
        assert_eq!(ask(Link::Cable), (None, true));
    }
}
