//! HyperX, but for the Cloud Alpha Wireless, which has a file of its own. What each model says was worked out by HeadsetControl's
//! and BatteryHub's people, and by santeri3700 for the Pulsefire Dart. Only questions are asked.

use crate::{
    Device, Reading,
    family::{ANY, At, Family, Told, at, between, level},
    find::Link,
    line::{Line, ask, ask_feature, padded},
};
use std::time::Duration;

const HP: u16 = 0x03F0;
const KINGSTON: u16 = 0x0951;
const WAIT: Duration = Duration::from_millis(1000);

/// The byte at `place` of the answer that starts like this.
fn value(line: &mut dyn Line, question: &[u8], long: usize, start: &[u8], place: usize) -> Result<Option<u8>, String> {
    ask(line, &padded(question, long), WAIT, |r| r.starts_with(start).then(|| r.get(place).copied())?)
}

/// The Cloud III, the Cloud II Core and the Cloud Flight 2.
fn cloud_3(line: &mut dyn Line, _: u16) -> Told {
    let mut question = |what: u8, place| value(line, &[0x66, what], 62, &[0x66, what], place);
    if question(0x82, 2)?.is_none_or(|on| on == 0) {
        return Ok(Reading::Away);
    }
    let charging = question(0x8A, 2)? == Some(1);
    Ok(match question(0x89, 4)? {
        Some(percent @ 0..=100) => level(percent, charging),
        _ => Reading::Away,
    })
}

fn cloud_3s(line: &mut dyn Line, _: u16) -> Told {
    let mut question = |what: u8| {
        ask(line, &padded(&[0x0C, 0x02, 0x03, 0x01, 0x00, what], 64), WAIT, |r| match r {
            [0x0C, _, _, _, _, w, value, ..] if *w == what && *value != 0xFF => Some(*value),
            _ => None,
        })
    };
    if question(0x02)? != Some(2) {
        return Ok(Reading::Away);
    }
    let Some(percent @ 0..=100) = question(0x06)? else { return Ok(Reading::Away) };
    Ok(level(percent, matches!(question(0x48)?, Some(1 | 2))))
}

/// The Cloud II Wireless with HP's number, and the Cloud Stinger 2, which has to be asked whether it's on first.
fn cloud_2(line: &mut dyn Line, product: u16) -> Told {
    let mut question = |what: u8, place| value(line, &[0x06, 0xFF, 0xBB, what], 62, &[0x06, 0xFF, 0xBB, what], place);
    if product == 0x0D93 && question(0x01, 4)? != Some(1) {
        return Ok(Reading::Away);
    }
    let Some(percent @ 0..=100) = question(0x02, 7)? else { return Ok(Reading::Away) };
    Ok(level(percent, matches!(question(0x03, 4)?, Some(1 | 2))))
}

/// The Cloud II Wireless and the Cloud Flight S with Kingston's number.
fn cloud_2_kingston(line: &mut dyn Line, product: u16) -> Told {
    let mut question = |what: u8, place: usize| {
        if product == 0x1718 {
            // Its dongle takes no question before something was fetched from it.
            let _ = line.fetch(0x06, 62);
        }
        let question = padded(&[0x06, 0x00, 0x02, 0x00, 0x9A, 0x00, 0x00, 0x68, 0x4A, 0x8E, 0x0A, 0x00, 0x00, 0x00, 0xBB, what, 0x00], 62);
        ask(line, &question, WAIT, |r| match r {
            [0x0B, _, 0xBB, w, ..] if *w == what => r.get(place).copied(),
            _ => None,
        })
    };
    let Some(percent @ 0..=100) = question(0x02, 7)? else { return Ok(Reading::Away) };
    Ok(level(percent, product != 0x1718 && question(0x03, 4)? == Some(1)))
}

/// The Cloud Alpha 2, and the newer Pulsefire mice, which speak the same language.
fn newer(line: &mut dyn Line, product: u16) -> Told {
    let mouse = product != 0x08BE;
    let linked = value(line, &[0x52, 0x01], 64, &[0x53, 0x01], 2)?;
    // By cable a mouse has no link to speak of, and some never say.
    if linked == Some(0) && product != 0x0D97 || linked.is_none() && !mouse {
        return Ok(Reading::Away);
    }
    for _ in 0..4 {
        let answer = ask(line, &padded(&[0x50, 0x02], 64), WAIT, |r| match r {
            [0x51, 0x02, percent, state, ..] => Some(Some((*percent, *state))),
            // It's waking up.
            [0xFF, ..] => Some(None),
            _ => None,
        })?;
        match answer {
            Some(Some((percent @ 0..=100, state))) => return Ok(level(percent, state == 1 || mouse && state == 2)),
            Some(None) => std::thread::sleep(Duration::from_millis(30)),
            _ => return Ok(Reading::Away),
        }
    }
    Ok(Reading::Away)
}

/// The first Pulsefire Haste Wireless, and the Pulsefire Dart.
fn pulsefire(line: &mut dyn Line, product: u16) -> Told {
    let dart = product == 0x16E1;
    let answer = ask(line, &padded(&[0x00, 0x51], 65), WAIT, |r| match r {
        [0x51, a, b, c, percent, state, ..] => Some(((*a, *b, *c), *percent, *state)),
        _ => None,
    })?;
    Ok(match answer {
        // The Dart sends this while it has nothing to say, with something else in the same place.
        Some((start, ..)) if dart && start != (0, 0, 3) => Reading::Away,
        Some((_, percent @ 1..=100, state)) => level(percent, state == 1 || !dart && state == 2),
        _ => Reading::Away,
    })
}

/// It only says its battery's voltage. The curve is HeadsetControl's.
fn cloud_flight(line: &mut dyn Line, _: u16) -> Told {
    let answer = ask(line, &padded(&[0x21, 0xFF, 0x05], 20), WAIT, |r| match r {
        [_, _, _, high, low, ..] => Some(u16::from_be_bytes([*high, *low])),
        _ => None,
    })?;
    Ok(match answer {
        None | Some(0) => Reading::Away,
        Some(0x100C..) => Reading::Filling,
        Some(3976..) => level(100, false),
        Some(..=3648) => level(4, false),
        Some(v) => {
            let v = f64::from(v);
            let percent = 0.00000002547505 * v.powi(4) - 0.0003900299 * v.powi(3) + 2.238321 * v * v - 5706.256 * v + 5452299.0;
            level(percent.round().clamp(0.0, 100.0) as u8, false)
        }
    })
}

fn stinger_core(line: &mut dyn Line, _: u16) -> Told {
    const ON: [u8; 20] = [0xFF, 0x07, 0x00, 0xFD, 0x04, 0x00, 0x00, 0x02, 0x82, 0x03, 0x05, 0x29, 0x0F, 0x00, 0x00, 0x03, 0x68, 0x10, 0x00, 0x00];
    const BATTERY: [u8; 12] = [0xFF, 0x07, 0x00, 0xFD, 0x04, 0x0C, 0xF1, 0x02, 0x01, 0x04, 0xF0, 0x0C];
    const DOWN: [(u16, u8); 11] = [(4121, 100), (4042, 90), (3954, 80), (3905, 70), (3838, 60), (3785, 50), (3763, 40), (3738, 30), (3700, 20), (3651, 10), (3517, 0)];
    const UP: [(u16, u8); 11] = [(4130, 100), (4090, 90), (4050, 80), (4000, 70), (3967, 60), (3946, 50), (3930, 40), (3916, 30), (3871, 20), (3831, 10), (3400, 0)];
    // What it held before starts like the answer to nothing, or to the other question.
    let on = ask_feature(line, &padded(&ON, 32), 32, (10, 20), |r| (!matches!((r[1], r[2]), (0x01, 0x00) | (0x12, 0x05))).then(|| r[11]))?;
    if on != Some(1) {
        return Ok(Reading::Away);
    }
    let answer = ask_feature(line, &padded(&BATTERY, 32), 32, (10, 20), |r| (r[..3] == [0xFF, 0x12, 0x05]).then(|| (r[9], u16::from_le_bytes([r[11], r[12]]))))?;
    Ok(match answer {
        Some((3, millivolts)) => level(between(millivolts, &DOWN), false),
        Some((5, millivolts)) => level(between(millivolts, &UP), true),
        Some((6, _)) => level(100, true),
        _ => Reading::Away,
    })
}

const STINGER: &[At] = &[at(0xFF00, 0x0001)];

pub const FAMILIES: &[Family] = &[
    Family {
        maker: HP,
        kind: Device::Headset,
        at: &[ANY],
        ask: cloud_3,
        seldom: false,
        products: &[
            (0x0FCC, Link::Radio, "Cloud III"),
            (0x05B7, Link::Radio, "Cloud III"),
            (0x0C9D, Link::Radio, "Cloud III"),
            (0x0AC1, Link::Radio, "Cloud Flight 2"),
            (0x069F, Link::Radio, "Cloud II Core"),
            (0x0995, Link::Radio, "Cloud II Core"),
            (0x0795, Link::Radio, "Cloud II Core"),
        ],
    },
    Family {
        maker: HP,
        kind: Device::Headset,
        at: &[at(0x01C0, 0x0001), ANY],
        ask: cloud_3s,
        seldom: false,
        products: &[(0x06BE, Link::Radio, "Cloud III S"), (0x02CC, Link::Radio, "Cloud III S"), (0x03C6, Link::Radio, "Cloud Stinger 3")],
    },
    Family {
        maker: HP,
        kind: Device::Headset,
        at: &[at(0xFF90, 0x0303)],
        ask: cloud_2,
        seldom: false,
        products: &[(0x0696, Link::Radio, "Cloud II"), (0x018B, Link::Radio, "Cloud II"), (0x0C8C, Link::Radio, "Cloud Flight")],
    },
    Family { maker: HP, kind: Device::Headset, at: &[at(0xFF90, 0x0303)], ask: cloud_2, seldom: true, products: &[(0x0D93, Link::Radio, "Cloud Stinger 2")] },
    Family {
        maker: KINGSTON,
        kind: Device::Headset,
        at: &[at(0xFF13, 0x0001)],
        ask: cloud_2_kingston,
        seldom: false,
        products: &[(0x1718, Link::Radio, "Cloud II"), (0x16EA, Link::Radio, "Cloud Flight S"), (0x16EB, Link::Radio, "Cloud Flight S")],
    },
    Family { maker: HP, kind: Device::Headset, at: &[at(0xFF13, 0xFF00)], ask: newer, seldom: false, products: &[(0x08BE, Link::Radio, "Cloud Alpha 2")] },
    Family {
        maker: KINGSTON,
        kind: Device::Headset,
        at: &[ANY],
        ask: cloud_flight,
        seldom: false,
        products: &[(0x16C4, Link::Radio, "Cloud Flight"), (0x1723, Link::Radio, "Cloud Flight"), (0x1749, Link::Radio, "Cloud Flight")],
    },
    Family { maker: HP, kind: Device::Headset, at: &[ANY], ask: cloud_flight, seldom: false, products: &[(0x0E90, Link::Radio, "Cloud Flight")] },
    Family {
        maker: HP,
        kind: Device::Headset,
        at: STINGER,
        ask: stinger_core,
        seldom: false,
        products: &[(0x0A93, Link::Radio, "Cloud Stinger Core"), (0x0A8E, Link::Radio, "Cloud Stinger Core"), (0x0B93, Link::Radio, "Cloud Stinger Core")],
    },
    Family {
        maker: KINGSTON,
        kind: Device::Headset,
        at: STINGER,
        ask: stinger_core,
        seldom: false,
        products: &[(0x170B, Link::Radio, "Cloud Stinger Core"), (0x1713, Link::Radio, "Cloud Stinger Core"), (0x173F, Link::Radio, "Cloud Core")],
    },
    Family {
        maker: HP,
        kind: Device::Mouse,
        at: &[ANY],
        ask: newer,
        seldom: false,
        products: &[
            (0x0D97, Link::Cable, "Pulsefire Haste 2"),
            (0x0F98, Link::Radio, "Pulsefire Haste 2"),
            (0x0AB5, Link::Radio, "Pulsefire Haste 2 Core"),
            (0x0DA0, Link::Radio, "Pulsefire Haste 2 Mini"),
            (0x0CBD, Link::Radio, "Pulsefire Haste 2 Pro"),
            (0x06BF, Link::Radio, "Pulsefire Saga Pro"),
        ],
    },
    Family { maker: HP, kind: Device::Mouse, at: STINGER, ask: pulsefire, seldom: false, products: &[(0x048E, Link::Cable, "Pulsefire Haste"), (0x028E, Link::Radio, "Pulsefire Haste")] },
    Family { maker: KINGSTON, kind: Device::Mouse, at: &[at(0xFF00, 0)], ask: pulsefire, seldom: false, products: &[(0x16E1, Link::Radio, "Pulsefire Dart")] },
];
