//! ASUS ROG and TUF. What the mice say is from g-helper, and what the headsets and the Omni receiver say from BatteryHub. Only
//! questions are asked.

use crate::{
    Device, Reading,
    family::{At, Family, Told, level, on},
    find::{Found, Link},
    line::{Hid, Line, ask, padded},
    seen::Seen,
};
use hidapi::HidApi;
use std::time::Duration;

const ASUS: u16 = 0x0B05;
/// One receiver for several of its things.
const OMNI: u16 = 0x1ACE;

/// Their level, and whether they charge. `number` is the number of the report, which goes in front of the answer if there is one.
fn question(line: &mut dyn Line, number: u8) -> Result<Option<(u8, u8, u8)>, String> {
    let skip = usize::from(number != 0);
    let answer = ask(line, &padded(&[number, 0x12, 0x07], 64), Duration::from_millis(500), |r| match r.get(skip..)? {
        // Asleep.
        [0xFF, 0xAA, ..] => Some(None),
        [0x12, 0x07, _, _, percent, _, other, _, _, charging, ..] => Some(Some((*percent, *other, *charging))),
        _ => None,
    })?;
    Ok(answer.flatten())
}

fn told(answer: Option<(u8, u8, u8)>) -> Reading {
    match answer {
        // Nought is what it says when it doesn't know.
        Some((percent @ 1..=100, _, charging)) => level(percent, charging != 0),
        _ => Reading::Away,
    }
}

pub fn mouse(line: &mut dyn Line, _: u16) -> Told {
    Ok(told(question(line, 0)?))
}

/// The earlier ones only have four steps.
fn quarters(line: &mut dyn Line, product: u16) -> Told {
    let answer = question(line, 0)?.map(|(percent, other, charging)| {
        let step = if product == 0x18B4 { other } else { percent };
        (step.saturating_mul(25), 0, charging)
    });
    Ok(told(answer))
}

fn omni_mouse(line: &mut dyn Line, _: u16) -> Told {
    Ok(told(question(line, 3)?))
}

pub fn headset(line: &mut dyn Line, _: u16) -> Told {
    let mut question = |what: u8, place: usize| {
        ask(line, &padded(&[0xCC, 0x12, what], 64), Duration::from_millis(1200), |r| match r {
            [0xCC, 0xFF, 0xAA, ..] | [0xCC, 0x12, _, _, _, 0xFF, 0xAA, ..] => Some(None),
            [0xCC, 0x12, w, ..] if *w == what => r.get(place).map(|value| Some(*value)),
            _ => None,
        })
        .map(Option::flatten)
    };
    let Some(percent @ 0..=100) = question(0x07, 6)? else { return Ok(Reading::Away) };
    Ok(level(percent, question(0x08, 5)? == Some(1)))
}

/// Which products belong to an Omni receiver.
pub fn paired(line: &mut dyn Line) -> Result<Vec<u16>, String> {
    let list = ask(line, &padded(&[0x01, 0xA0, 0x00], 64), Duration::from_millis(500), |r| r.starts_with(&[0x01, 0xA0, 0x00]).then(|| r[5.min(r.len())..].to_vec()))?;
    let ids = list.unwrap_or_default();
    Ok(ids.chunks(4).filter_map(|four| Some(u16::from_le_bytes(four.first_chunk().copied()?))).take_while(|id| *id != 0).collect())
}

/// What's behind an Omni receiver is only named by its number there.
const BEHIND_OMNI: [(u16, &str); 12] = [
    (0x1A72, "Gladius III Aimpoint"),
    (0x1A94, "Harpe Ace"),
    (0x1B68, "Harpe Ace Extreme"),
    (0x1B69, "Harpe Ace Extreme"),
    (0x1B65, "Harpe Ace Mini"),
    (0x1A68, "Keris Aimpoint"),
    (0x1A6A, "Keris Aimpoint"),
    (0x1B1A, "Keris II Ace"),
    (0x1B18, "Keris II Ace"),
    (0x1C0E, "Keris II Origin"),
    (0x1D4E, "Keris II Origin"),
    (0x1AD7, "Strix Impact III"),
];

pub fn read(api: &HidApi, seen: &mut Seen, wanted: &dyn Fn(Device) -> bool, skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut found = Vec::new();
    if !wanted(Device::Mouse) {
        return found;
    }
    // Its list is on the first of the paths, and the mice answer on the third.
    let path = |which: &str| {
        api.device_list().find(|d| {
            let path = d.path().to_string_lossy().to_lowercase();
            (d.vendor_id(), d.product_id(), d.interface_number()) == (ASUS, OMNI, 2) && path.contains(which)
        })
    };
    let (Some(list), Some(mice)) = (path("&col01"), path("&col03")) else { return found };
    let mut fault = |why: String| seen.failed(format!("0B05:1ACE: {why}"));
    let products = match Hid::open(api, list).and_then(|mut line| paired(&mut line)) {
        Ok(products) => products,
        Err(why) => {
            fault(why);
            return found;
        }
    };
    for (product, name) in BEHIND_OMNI.iter().filter(|(product, _)| products.contains(product)) {
        let via = format!("0B05:1ACE/{product:04X}");
        if skip(&via) {
            continue;
        }
        match Hid::open(api, mice).and_then(|mut line| omni_mouse(&mut line, *product)) {
            Ok(reading) => found.push(Found { via, kind: Device::Mouse, name: (*name).into(), link: Link::Radio, sure: true, reading }),
            Err(why) => fault(why),
        }
    }
    found
}

pub const FAMILIES: &[Family] = &[
    Family {
        maker: ASUS,
        kind: Device::Mouse,
        at: &[on(0)],
        ask: mouse,
        seldom: false,
        products: &[
            (0x1A18, Link::Cable, "Chakram X"),
            (0x1A1A, Link::Radio, "Chakram X"),
            (0x197D, Link::Cable, "Gladius III"),
            (0x197F, Link::Radio, "Gladius III"),
            (0x1A70, Link::Cable, "Gladius III Aimpoint"),
            (0x1A72, Link::Radio, "Gladius III Aimpoint"),
            (0x1B0A, Link::Cable, "Gladius III Aimpoint"),
            (0x1B0C, Link::Radio, "Gladius III Aimpoint"),
            (0x1A92, Link::Cable, "Harpe Ace"),
            (0x1A94, Link::Radio, "Harpe Ace"),
            (0x1B67, Link::Cable, "Harpe Ace Extreme"),
            (0x1B63, Link::Cable, "Harpe Ace Mini"),
            (0x1C69, Link::Cable, "Harpe II Ace"),
            (0x1A66, Link::Cable, "Keris Aimpoint"),
            (0x1A68, Link::Radio, "Keris Aimpoint"),
            (0x1B16, Link::Cable, "Keris II Ace"),
            (0x1C0C, Link::Cable, "Keris II Origin"),
            (0x1D4C, Link::Cable, "Keris II Origin"),
            (0x1977, Link::Cable, "Spatha X"),
            (0x1979, Link::Radio, "Spatha X"),
            (0x19F4, Link::Radio, "TUF M4"),
            (0x1A8D, Link::Radio, "TX Gaming"),
            (0x1AF3, Link::Cable, "TX Gaming Mini"),
            (0x1AF5, Link::Radio, "TX Gaming Mini"),
            (0x1C56, Link::Cable, "TUF Mini Miku"),
            (0x1C57, Link::Radio, "TUF Mini Miku"),
        ],
    },
    Family {
        maker: ASUS,
        kind: Device::Mouse,
        at: &[on(0)],
        ask: quarters,
        seldom: false,
        products: &[
            (0x18E3, Link::Cable, "Chakram"),
            (0x18E5, Link::Radio, "Chakram"),
            (0x195E, Link::Cable, "Keris"),
            (0x1960, Link::Radio, "Keris"),
            (0x1A57, Link::Cable, "Keris EVA"),
            (0x1A59, Link::Radio, "Keris EVA"),
            (0x1906, Link::Cable, "Pugio II"),
            (0x1908, Link::Radio, "Pugio II"),
            (0x1947, Link::Cable, "Strix Impact II"),
            (0x1949, Link::Radio, "Strix Impact II"),
        ],
    },
    Family { maker: ASUS, kind: Device::Mouse, at: &[on(2)], ask: quarters, seldom: false, products: &[(0x18A0, Link::Radio, "Gladius II")] },
    Family { maker: ASUS, kind: Device::Mouse, at: &[on(1)], ask: quarters, seldom: false, products: &[(0x18B4, Link::Radio, "Strix Carry")] },
    Family { maker: ASUS, kind: Device::Mouse, at: &[on(2)], ask: omni_mouse, seldom: false, products: &[(0x1AD0, Link::Shared, "Harpe II Ace")] },
    Family {
        maker: ASUS,
        kind: Device::Headset,
        at: &[At { page: 0xFF00, usage: 0x0001, interface: 3 }],
        ask: headset,
        seldom: false,
        products: &[(0x1B82, Link::Cable, "Pelta"), (0x1B84, Link::Radio, "Pelta"), (0x1AFA, Link::Radio, "Delta II"), (0x1E6B, Link::Radio, "Delta II")],
    },
];
