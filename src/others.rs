//! Makers with a few models each. What they say was worked out by BatteryHub's people, by HeadsetControl's, and by OpenMouse's.
//! Only questions are asked.

use crate::{
    Device, Reading,
    family::{At, Family, Told, at, between, level},
    find::Link,
    line::{Line, ask, ask_feature, padded},
};
use std::time::Duration;

const WAIT: Duration = Duration::from_millis(1000);

/// Endgame Gear's 4K receiver.
fn endgame(line: &mut dyn Line, _: u16) -> Told {
    // 03 is busy: it's looked at again. 08 and 11 are asleep.
    let answer = ask_feature(line, &padded(&[0xA1, 0xB4, 0x00], 64), 64, (3, 150), |r| (r[0] == 0xA1 && r[1] != 0x03).then(|| (r[1], r[16])))?;
    Ok(match answer {
        Some((0x01, percent @ 0..=100)) => level(percent, false),
        _ => Reading::Away,
    })
}

fn cooler_master(line: &mut dyn Line, _: u16) -> Told {
    let answer = ask(line, &padded(&[0x00, 0x46, 0x81, 0x00], 65), WAIT, |r| (r.len() > 11 && r[..2] == [0x47, 0x81]).then(|| (r[10], r[11])))?;
    Ok(match answer {
        Some((percent @ 1..=100, charging)) => level(percent, charging != 0),
        _ => Reading::Away,
    })
}

fn vaxee(line: &mut dyn Line, _: u16) -> Told {
    let mut question = |what: u8| {
        // The first 01 means that it's to say it, not to change it.
        ask_feature(line, &padded(&[0x0E, 0xA5, what, 0x01, 0x01], 64), 64, (2, 100), |r| (r[..3] == [0x0E, 0xA5, what] && r[4] == 1).then(|| r[5]))
    };
    let Some(twentieths @ 0..=20) = question(0x0B)? else { return Ok(Reading::Away) };
    Ok(level(twentieths * 5, question(0x10)?.is_some_and(|on| on != 0)))
}

/// The Sora V2.
fn ninjutso(line: &mut dyn Line, product: u16) -> Told {
    let answer = ask_feature(line, &padded(&[0x05, 0x15, 0x00, 0x00, 0x01], 32), 32, (4, 60), |r| (r[..2] == [0x05, 0x15] && r[9] <= 100 && (r[12] != 0 || r[10] != 0 || product == 0xAE11)).then(|| (r[9], r[10])))?;
    Ok(match answer {
        // It says nought when it's full.
        Some((0, charging)) => level(100, charging != 0),
        Some((percent, charging)) => level(percent, charging != 0),
        None => Reading::Away,
    })
}

/// The Ten and the Sora V3.
fn ninjutso_newer(line: &mut dyn Line, product: u16) -> Told {
    let mut question = |what: u8| ask_feature(line, &padded(&[0x06, what, 0x00, 0x00, 0x01], 16), 16, (3, 30), |r| (r[..2] == [0x06, what]).then(|| r[8]));
    if product != 0xE010 && question(0x13)? != Some(1) {
        return Ok(Reading::Away);
    }
    let Some(percent @ 0..=100) = question(0x12)? else { return Ok(Reading::Away) };
    Ok(level(percent, question(0x11)?.is_some_and(|on| on != 0)))
}

fn zowie(line: &mut dyn Line, product: u16) -> Told {
    const CURVE: [(u16, u8); 6] = [(4200, 100), (4000, 75), (3890, 50), (3760, 25), (3680, 10), (3500, 0)];
    let answer = ask(line, &padded(&[0x00, 0xA5, 0x03], 65), WAIT, |r| match r {
        [low, high, percent, ..] => Some((u16::from_le_bytes([*low, *high]), *percent)),
        _ => None,
    })?;
    Ok(match answer {
        // Anything else isn't a battery's voltage.
        Some((_, percent)) if !matches!(answer, Some((3000..=4500, _))) || percent > 100 => Reading::Away,
        Some((millivolts, 0)) => level(between(millivolts, &CURVE), product == 0x8005),
        Some((_, percent)) => level(percent, product == 0x8005),
        None => Reading::Away,
    })
}

fn maxwell(line: &mut dyn Line, product: u16) -> Told {
    line.send(&padded(&[0x06, 0x07, 0x80, 0x05, 0x5A, 0x03, 0x00, 0xD6, 0x0C], 62))?;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(60));
        let report = line.fetch(0x07, 62)?;
        let marked = report.windows(5).enumerate().find(|(at, five)| {
            five[..4] == [0xD6, 0x0C, 0x00, 0x00] && five[4] <= 100
                // That it understood the question looks nearly the same.
                && !report[..*at].ends_with(&[0x5B, 0x03, 0x00])
        });
        match marked {
            // What it says for a moment after it's switched on.
            Some((_, five)) if five[4] == 0 => return Ok(Reading::Away),
            Some((_, five)) => return Ok(level(five[4], matches!(product, 0x4B1A | 0x4B1E))),
            None => {}
        }
    }
    Ok(Reading::Away)
}

/// Several makers' headsets with the same part inside.
fn shared_headset(line: &mut dyn Line, _: u16) -> Told {
    let answer = ask(line, &padded(&[0x55, 0x65, 0x01], 64), Duration::from_millis(1500), |r| match r {
        [0x55, 0x0A, ..] | [0x55, 0x65, _, 0x1A, ..] => Some(None),
        [0x55, 0x65, percent @ 0..=100, state @ 2..=4, ..] => Some(Some((*percent, *state))),
        _ => None,
    })?;
    Ok(match answer.flatten() {
        Some((0, 4)) => level(100, true),
        Some((percent, state)) => level(percent, state > 2),
        None => Reading::Away,
    })
}

const HEADSETS: &[At] = &[at(0xFF90, 0x0001)];

const fn headsets(maker: u16, products: &'static [(u16, Link, &'static str)]) -> Family {
    Family { maker, kind: Device::Headset, at: HEADSETS, ask: shared_headset, seldom: false, products }
}

pub const FAMILIES: &[Family] = &[
    Family { maker: 0x3367, kind: Device::Mouse, at: &[at(0xFF01, 0x0002)], ask: endgame, seldom: false, products: &[(0x1970, Link::Shared, "Endgame Gear")] },
    Family {
        maker: 0x2516,
        kind: Device::Mouse,
        at: &[At { page: 0xFF0A, usage: 0, interface: 3 }],
        ask: cooler_master,
        seldom: false,
        products: &[(0x01B7, Link::Shared, "Cooler Master"), (0x0169, Link::Cable, "MM712"), (0x0167, Link::Cable, "MM731")],
    },
    Family {
        maker: 0x3057,
        kind: Device::Mouse,
        at: &[at(0xFF05, 0x0001)],
        ask: vaxee,
        seldom: false,
        products: &[
            (0x1002, Link::Shared, "Vaxee"),
            (0x1007, Link::Shared, "Vaxee"),
            (0x2001, Link::Shared, "Vaxee"),
            (0x2002, Link::Shared, "Vaxee"),
            (0x1011, Link::Cable, "Vaxee"),
            (0x1013, Link::Cable, "Vaxee"),
            (0x1014, Link::Cable, "Vaxee"),
            (0x1015, Link::Cable, "Vaxee"),
        ],
    },
    // Nordic's number, which anyone who uses its parts may have: the path is what tells these apart.
    Family {
        maker: 0x1915,
        kind: Device::Mouse,
        at: &[at(0xFFA0, 0x0001)],
        ask: ninjutso,
        seldom: false,
        products: &[
            (0xAE1C, Link::Shared, "Sora V2"),
            (0xAE11, Link::Cable, "Sora V2"),
            (0xAE8A, Link::Shared, "Sora V2"),
            (0xAE8C, Link::Shared, "Sora V2"),
            (0xAE12, Link::Shared, "Sora V2"),
            (0xAE14, Link::Shared, "Sora V2"),
            (0xAE16, Link::Shared, "Sora V2"),
        ],
    },
    // The same with PixArt's.
    Family {
        maker: 0x093A,
        kind: Device::Mouse,
        at: &[at(0xFF01, 0x0001)],
        ask: ninjutso_newer,
        seldom: false,
        products: &[(0xEB01, Link::Shared, "Ninjutso Ten"), (0xE020, Link::Cable, "Ninjutso Ten"), (0xEB02, Link::Shared, "Sora V3"), (0xE010, Link::Cable, "Sora V3")],
    },
    Family { maker: 0x04A5, kind: Device::Mouse, at: &[crate::family::ANY, at(0x00FF, 0)], ask: zowie, seldom: false, products: &[(0x8006, Link::Radio, "Zowie EC-CW"), (0x8005, Link::Cable, "Zowie EC-CW")] },
    Family {
        maker: 0x3329,
        kind: Device::Headset,
        at: &[at(0xFF13, 0x0001)],
        ask: maxwell,
        seldom: false,
        products: &[
            (0x4B1A, Link::Cable, "Maxwell"),
            (0x4B1E, Link::Cable, "Maxwell"),
            (0x4B19, Link::Radio, "Maxwell"),
            (0x4B18, Link::Radio, "Maxwell"),
            (0x4B29, Link::Radio, "Maxwell 2"),
            (0x4B28, Link::Radio, "Maxwell 2"),
            (0x4BA9, Link::Radio, "Maxwell 2"),
            (0x4BA8, Link::Radio, "Maxwell 2"),
        ],
    },
    headsets(0x3837, &[(0x6045, Link::Radio, "MCHOSE X9"), (0x600A, Link::Radio, "MCHOSE V9 Turbo+")]),
    headsets(0x373B, &[(0x1262, Link::Radio, "ATK N9 Ultimate"), (0x12D4, Link::Radio, "ATK N9 Pro"), (0x12D6, Link::Radio, "ATK N9 Ultra")]),
    headsets(0x3142, &[(0x00C3, Link::Radio, "FIFINE HT6")]),
    headsets(0x38A6, &[(0x0001, Link::Radio, "AULA A7 Pro")]),
];
