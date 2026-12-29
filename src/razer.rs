//! Razer's mice and headsets. Which model answers to which number is from openrazer's list, as gathered by razer-battery-report
//! (MIT, xzeldon), and what the headsets say was worked out by BatteryHub's people. Only questions are asked.

use crate::{
    Device, Reading,
    family::{At, Family, Told, at, level},
    find::Link,
    line::{Line, ask, ask_feature, padded},
};
use std::time::Duration;

const RAZER: u16 = 0x1532;
const ANSWERED: u8 = 0x02;
const LEVEL: u8 = 0x80;
const CHARGING: u8 = 0x84;

fn is_older(product: u16) -> bool {
    matches!(product, 0x001F | 0x0024 | 0x0025 | 0x0032 | 0x003E | 0x003F | 0x0044 | 0x0045 | 0x007A | 0x007B | 0x0083)
}

/// Those with a battery that comes out can't charge, and don't know the question.
fn never_charges(product: u16) -> bool {
    matches!(product, 0x0062 | 0x0083 | 0x0094 | 0x0095 | 0x009C | 0x00B4 | 0x00B8 | 0x00B9 | 0x00D3 | 0x00D4)
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum ^ byte)
}

/// `None` if the mouse can't be reached.
fn question(line: &mut dyn Line, product: u16, what: u8) -> Result<Option<u8>, String> {
    let to = if is_older(product) { 0xFF } else if matches!(product, 0x0059 | 0x005A | 0x0072 | 0x0073 | 0x007C | 0x007D) { 0x3F } else { 0x1F };
    let mut report = [0u8; 91];
    // Behind the report's own number, which is nought.
    (report[2], report[6], report[7], report[8]) = (to, 0x02, 0x07, what);
    report[89] = sum(&report[3..89]);
    // The ones that sleep between two movements take longer to say something.
    let pause = if matches!(product, 0x0062 | 0x0094 | 0x0095) { 400 } else { 60 };
    for _ in 0..4 {
        let answer = ask_feature(line, &report, 91, (2, pause), |r| (r[7] == 0x07 && r[8] == what && r[1] > 0x01 && sum(&r[3..89]) == r[89]).then(|| (r[1], r[10])))?;
        match answer {
            Some((ANSWERED, value)) => return Ok(Some(value)),
            Some((0x03 | 0x05, _)) => return Err("it doesn't know that question".into()),
            // Asleep, or busy with what another program asked.
            _ => {}
        }
    }
    Ok(None)
}

pub fn mouse(line: &mut dyn Line, product: u16) -> Told {
    let percent = match question(line, product, LEVEL)? {
        // One that's really empty would be off.
        None | Some(0) => return Ok(Reading::Away),
        Some(part) => (f32::from(part) / 2.55).round() as u8,
    };
    let charging = !never_charges(product) && question(line, product, CHARGING).is_ok_and(|answer| answer == Some(1));
    Ok(level(percent, charging))
}

const HEADSET_LEVEL: u8 = 0x21;
const HEADSET_CHARGING: u8 = 0x2A;

/// A question for a headset, with what comes behind the value as well. `to` is 0x80 through its dongle, and nought by cable.
fn ask_headset(line: &mut dyn Line, to: u8, what: u8, strict: bool) -> Result<Option<(u8, u8)>, String> {
    // Each question has a number of its own, so that an answer to another program's isn't taken for ours.
    let number = if strict { 0x60 } else { 0x60 | (what & 0x1F) };
    let mut report = [0u8; 64];
    (report[0], report[2], report[6], report[9], report[10]) = (0x02, number, 0x04, to, what);
    report[62] = sum(&report[..62]);
    ask(line, &report, Duration::from_millis(650), |r| {
        let right = r.len() >= 63 && r[0] == 0x02 && r[2] & 0x1F == number & 0x1F && r[10] == what && r[12] >= 1;
        // Whether the first byte counts differs from one to the next.
        let whole = right && (r[62] == sum(&r[1..62]) || r[62] == sum(&r[..62]));
        whole.then(|| (r[13], r[14]))
    })
}

fn headset(line: &mut dyn Line, product: u16) -> Told {
    let to = if product == 0x056E { 0x00 } else { 0x80 };
    let Some((percent @ 1..=100, _)) = ask_headset(line, to, HEADSET_LEVEL, false)? else { return Ok(Reading::Away) };
    Ok(level(percent, ask_headset(line, to, HEADSET_CHARGING, false)?.is_some_and(|(on, _)| on == 1)))
}

fn barracuda(line: &mut dyn Line, _: u16) -> Told {
    let Some((percent @ 1..=100, _)) = ask_headset(line, 0x80, HEADSET_LEVEL, true)? else { return Ok(Reading::Away) };
    Ok(level(percent, ask_headset(line, 0x80, HEADSET_CHARGING, true)?.is_some_and(|(on, _)| on == 1)))
}

/// These say both in one answer.
fn blackshark_v3(line: &mut dyn Line, _: u16) -> Told {
    Ok(match ask_blackshark_v3(line)? {
        Some((percent @ 1..=100, charging)) => level(percent, charging == 1),
        _ => Reading::Away,
    })
}

fn ask_blackshark_v3(line: &mut dyn Line) -> Result<Option<(u8, u8)>, String> {
    let mut report = [0u8; 64];
    (report[0], report[2], report[6], report[9], report[10]) = (0x02, 0x60, 0x04, 0x80, HEADSET_LEVEL);
    report[62] = sum(&report[..62]);
    ask(line, &report, Duration::from_millis(600), |r| match r {
        [0x02, _, 0x60, _, _, _, _, _, _, _, HEADSET_LEVEL, _, _, percent, charging, ..] => Some((*percent, *charging)),
        _ => None,
    })
}

/// The BlackShark V2 Pro of 2020 and the Barracuda X of 2021.
fn earlier_headset(line: &mut dyn Line, _: u16) -> Told {
    let question = padded(&[0xFF, 0x0A, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x02, 0x05], 64);
    let answer = ask_feature(line, &question, 64, (5, 100), |r| {
        // What it held before starts with something else.
        (r[..9] == [0xFF, 0x0F, 0x05, 0xFE, 0x12, 0x04, 0x1F, 0x08, 0x05]).then(|| match (r[12], r[13], r[11]) {
            (0, 0, _) => Reading::Away,
            (_, _, 0x09) => Reading::Filling,
            (_, _, 0x06) => level(100, true),
            _ if r[14] <= 100 => level(r[14], false),
            _ => Reading::Away,
        })
    })?;
    Ok(answer.unwrap_or(Reading::Away))
}

pub const FAMILIES: &[Family] = &[
    Family {
        maker: RAZER,
        kind: Device::Mouse,
        at: &[At { page: 0x0001, usage: 0x0002, interface: 0 }],
        ask: mouse,
        seldom: false,
        products: &[
            (0x001F, Link::Cable, "Naga Epic"),
            (0x0024, Link::Cable, "Mamba 2012"),
            (0x0025, Link::Radio, "Mamba 2012"),
            (0x0032, Link::Cable, "Ouroboros"),
            (0x003E, Link::Cable, "Naga Epic Chroma"),
            (0x003F, Link::Radio, "Naga Epic Chroma"),
            (0x0044, Link::Cable, "Mamba Chroma"),
            (0x0045, Link::Radio, "Mamba Chroma"),
            (0x0059, Link::Cable, "Lancehead"),
            (0x005A, Link::Radio, "Lancehead"),
            (0x0062, Link::Radio, "Atheris"),
            (0x006F, Link::Radio, "Lancehead"),
            (0x0070, Link::Cable, "Lancehead"),
            (0x0072, Link::Radio, "Mamba Wireless"),
            (0x0073, Link::Cable, "Mamba Wireless"),
            (0x0077, Link::Radio, "Pro Click"),
            (0x007A, Link::Cable, "Viper Ultimate"),
            (0x007B, Link::Radio, "Viper Ultimate"),
            (0x007C, Link::Cable, "DeathAdder V2 Pro"),
            (0x007D, Link::Radio, "DeathAdder V2 Pro"),
            (0x0080, Link::Cable, "Pro Click"),
            (0x0083, Link::Radio, "Basilisk X HyperSpeed"),
            (0x0086, Link::Cable, "Basilisk Ultimate"),
            (0x0088, Link::Radio, "Basilisk Ultimate"),
            (0x008F, Link::Cable, "Naga Pro"),
            (0x0090, Link::Radio, "Naga Pro"),
            (0x0094, Link::Radio, "Orochi V2"),
            (0x0095, Link::Bluetooth, "Orochi V2"),
            (0x009A, Link::Radio, "Pro Click Mini"),
            (0x009C, Link::Radio, "DeathAdder V2 X HyperSpeed"),
            (0x009E, Link::Cable, "Viper Mini SE"),
            (0x009F, Link::Radio, "Viper Mini SE"),
            (0x00A5, Link::Cable, "Viper V2 Pro"),
            (0x00A6, Link::Radio, "Viper V2 Pro"),
            (0x00A7, Link::Cable, "Naga V2 Pro"),
            (0x00A8, Link::Radio, "Naga V2 Pro"),
            (0x00AA, Link::Cable, "Basilisk V3 Pro"),
            (0x00AB, Link::Radio, "Basilisk V3 Pro"),
            (0x00AF, Link::Cable, "Cobra Pro"),
            (0x00B0, Link::Radio, "Cobra Pro"),
            (0x00B3, Link::Shared, "Razer mouse"),
            (0x00B4, Link::Radio, "Naga V2 HyperSpeed"),
            (0x00B6, Link::Cable, "DeathAdder V3 Pro"),
            (0x00B7, Link::Radio, "DeathAdder V3 Pro"),
            (0x00B8, Link::Radio, "Viper V3 HyperSpeed"),
            (0x00B9, Link::Radio, "Basilisk V3 X HyperSpeed"),
            (0x00BE, Link::Cable, "DeathAdder V4 Pro"),
            (0x00BF, Link::Radio, "DeathAdder V4 Pro"),
            (0x00C0, Link::Cable, "Viper V3 Pro"),
            (0x00C1, Link::Radio, "Viper V3 Pro"),
            (0x00C2, Link::Cable, "DeathAdder V3 Pro"),
            (0x00C3, Link::Radio, "DeathAdder V3 Pro"),
            (0x00C4, Link::Cable, "DeathAdder V3 HyperSpeed"),
            (0x00C5, Link::Radio, "DeathAdder V3 HyperSpeed"),
            (0x00C7, Link::Cable, "Pro Click V2 Vertical"),
            (0x00C8, Link::Radio, "Pro Click V2 Vertical"),
            (0x00CC, Link::Cable, "Basilisk V3 Pro 35K"),
            (0x00CD, Link::Radio, "Basilisk V3 Pro 35K"),
            (0x00D0, Link::Cable, "Pro Click V2"),
            (0x00D1, Link::Radio, "Pro Click V2"),
            (0x00D3, Link::Cable, "Basilisk Mobile"),
            (0x00D4, Link::Radio, "Basilisk Mobile"),
            (0x00D6, Link::Cable, "Basilisk V3 Pro 35K"),
            (0x00D7, Link::Radio, "Basilisk V3 Pro 35K"),
            (0x00DA, Link::Cable, "Cobra HyperSpeed"),
            (0x00DB, Link::Radio, "Cobra HyperSpeed"),
            (0x00DE, Link::Cable, "Viper V3 Pro SE"),
            (0x00DF, Link::Radio, "Viper V3 Pro SE"),
            (0x00E7, Link::Cable, "Naga V3 Pro"),
        ],
    },
    Family {
        maker: RAZER,
        kind: Device::Mouse,
        at: &[At { page: 0x0001, usage: 0x0002, interface: 3 }],
        ask: mouse,
        seldom: false,
        products: &[
            (0x00E2, Link::Cable, "Basilisk V4 Pro"),
            (0x00E3, Link::Radio, "Basilisk V4 Pro"),
            (0x00E5, Link::Cable, "Viper V4 Pro"),
            (0x00E6, Link::Radio, "Viper V4 Pro"),
            (0x00E8, Link::Radio, "Naga V3 Pro"),
        ],
    },
    Family { maker: RAZER, kind: Device::Headset, at: &[at(0xFF14, 0x0001), at(0xFF00, 0x0001)], ask: headset, seldom: false, products: &[(0x0565, Link::Radio, "BlackShark V2 HyperSpeed")] },
    Family {
        maker: RAZER,
        kind: Device::Headset,
        at: &[at(0xFF14, 0x0001), at(0xFF00, 0x0001)],
        ask: headset,
        seldom: true,
        products: &[
            (0x056E, Link::Cable, "BlackShark V2 HyperSpeed"),
            (0x056C, Link::Radio, "Kraken V4"),
            (0x0568, Link::Radio, "Kraken V4 Pro"),
            (0x0588, Link::Radio, "Kraken Kitty V3 Pro"),
        ],
    },
    Family { maker: RAZER, kind: Device::Headset, at: &[At { page: 0xFF14, usage: 0x0001, interface: 3 }], ask: barracuda, seldom: false, products: &[(0x0574, Link::Radio, "Barracuda X Chroma")] },
    Family {
        maker: RAZER,
        kind: Device::Headset,
        at: &[At { page: 0, usage: 0, interface: 5 }],
        ask: blackshark_v3,
        seldom: true,
        products: &[
            (0x0576, Link::Cable, "BlackShark V3 Pro"),
            (0x0577, Link::Radio, "BlackShark V3 Pro"),
            (0x0A4E, Link::Cable, "BlackShark V3 Pro"),
            (0x0A55, Link::Radio, "BlackShark V3 Pro"),
            (0x101C, Link::Cable, "BlackShark V3 Pro"),
            (0x101B, Link::Radio, "BlackShark V3 Pro"),
            (0x0579, Link::Cable, "BlackShark V3"),
            (0x057A, Link::Radio, "BlackShark V3"),
            (0x0A51, Link::Cable, "BlackShark V3"),
            (0x0A58, Link::Radio, "BlackShark V3"),
            (0x101E, Link::Radio, "BlackShark V3"),
        ],
    },
    Family {
        maker: RAZER,
        kind: Device::Headset,
        at: &[At { page: 0xFF00, usage: 0x0001, interface: 3 }],
        ask: earlier_headset,
        seldom: false,
        products: &[(0x0528, Link::Radio, "BlackShark V2 Pro"), (0x0536, Link::Radio, "Barracuda X")],
    },
];
