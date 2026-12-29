//! SteelSeries. What each model says is from rivalcfg (mice) and HeadsetControl (headsets). Only questions are asked.

use crate::{
    Device, Reading,
    family::{Family, Told, at, level, on, steps},
    find::Link,
    line::{Line, ask, listen, padded},
};
use std::time::{Duration, Instant};

const STEELSERIES: u16 = 0x1038;
const WAIT: Duration = Duration::from_millis(1000);

/// The first answer with at least this many bytes.
fn first(line: &mut dyn Line, question: &[u8], least: usize) -> Result<Option<Vec<u8>>, String> {
    ask(line, &padded(question, 64), WAIT, |r| (r.len() >= least).then(|| r.to_vec()))
}

fn arctis_1(line: &mut dyn Line, _: u16) -> Told {
    Ok(match first(line, &[0x06, 0x12], 4)?.as_deref() {
        Some([_, _, state, percent, ..]) if *state != 1 => level(*percent, false),
        _ => Reading::Away,
    })
}

fn arctis_7(line: &mut dyn Line, _: u16) -> Told {
    Ok(match first(line, &[0x06, 0x18], 3)?.as_deref() {
        Some([_, _, percent @ 1..=0xFF, ..]) => level(*percent, false),
        _ => Reading::Away,
    })
}

fn arctis_9(line: &mut dyn Line, _: u16) -> Told {
    Ok(match first(line, &[0x00, 0x20], 5)?.as_deref() {
        Some([_, _, _, raw @ 1..=0xFF, state, ..]) => level(steps(*raw, 0x64, 0x9A), *state == 1),
        _ => Reading::Away,
    })
}

fn arctis_pro(line: &mut dyn Line, _: u16) -> Told {
    if first(line, &[0x00, 0x41, 0xAA], 1)?.is_none_or(|r| r[0] == 2) {
        return Ok(Reading::Away);
    }
    Ok(match first(line, &[0x00, 0x40, 0xAA], 1)?.as_deref() {
        Some([step @ 0..=4, ..]) => level(steps(*step, 0, 4), false),
        _ => Reading::Away,
    })
}

fn nova_pro(line: &mut dyn Line, product: u16) -> Told {
    let omni = product == 0x2290;
    let answer = first(line, &[if omni { 0x01 } else { 0x06 }, 0xB0], 16)?;
    let Some(r) = answer.filter(|r| r[15] != 1) else { return Ok(Reading::Away) };
    Ok(level(if omni { r[6] } else { steps(r[6], 0, 8) }, r[15] == 2))
}

/// Everything since the Arctis 7+ but the ones for professionals.
fn nova(line: &mut dyn Line, product: u16) -> Told {
    let Some(r) = first(line, &[0x00, 0xB0], 7)? else { return Ok(Reading::Away) };
    Ok(match product {
        0x220E | 0x2212 | 0x2216 | 0x2236 if r[1] != 1 => level(steps(r[2], 0, 4), r[3] == 1),
        0x2269 | 0x226D | 0x2232 | 0x2253 | 0x2255 | 0x2264 if r[1] != 2 => level(r[3], r[4] == 1),
        // Two buds, and the one that runs out first counts. In their case they say nothing.
        0x230A | 0x2317 => match [(r[3], r[5]), (r[4], r[6])].into_iter().filter(|(state, _)| *state == 3).map(|(_, percent)| percent).min() {
            Some(percent) => level(percent, false),
            None => Reading::Away,
        },
        0x220E | 0x2212 | 0x2216 | 0x2236 | 0x2269 | 0x226D | 0x2232 | 0x2253 | 0x2255 | 0x2264 => Reading::Away,
        _ if r[3] == 0 => Reading::Away,
        0x2202 | 0x2206 | 0x220A | 0x223A | 0x227A | 0x22A4 => level(steps(r[2], 0, 4), r[3] <= 2),
        _ => level(r[2], r[3] <= 2),
    })
}

/// The Aerox and Prime mice. SteelSeries' own program talks to them all the time, and only the last question gets an answer.
fn aerox(line: &mut dyn Line, product: u16) -> Told {
    let cable = matches!(product, 0x183A | 0x187A | 0x1892 | 0x1854 | 0x185E | 0x1862 | 0x185A | 0x1842 | 0x184A);
    let newer = matches!(product, 0x1890 | 0x1892);
    let what = if cable { 0x92 } else { 0xD2 };
    let pick = |r: &[u8]| match r {
        [w, state, percent, ..] if *w == what => Some(Some((*state, *percent))),
        [w, state] if *w == what => Some(Some((*state, 0))),
        // What the receiver says when it can't reach the mouse.
        [0x40, 0xFF, ..] => Some(None),
        _ => None,
    };
    let since = Instant::now();
    let mut answer = None;
    while answer.is_none() && since.elapsed() < WAIT {
        line.send(&padded(&[0x00, what], 64))?;
        answer = listen(line, Duration::from_millis(100), pick)?;
        if answer.is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(match answer.flatten() {
        Some((0, 0)) if newer && !cable => Reading::Away,
        Some((state @ 0..=2, percent @ 0..=100)) if newer => level(percent, state != 0),
        // One to twenty-one, in steps of five.
        Some((state, _)) if !newer && matches!(state & 0x7F, 1..=21) => level((state & 0x7F) * 5 - 5, state & 0x80 != 0),
        _ => Reading::Away,
    })
}

fn rival(line: &mut dyn Line, _: u16) -> Told {
    Ok(match first(line, &[0x00, 0xAA, 0x01], 3)?.as_deref() {
        Some([percent @ 1..=100, _, charging, ..]) => level(*percent, *charging != 0),
        _ => Reading::Away,
    })
}

fn rival_pro(line: &mut dyn Line, _: u16) -> Told {
    let answer = ask(line, &padded(&[0x00, 0x92], 64), Duration::from_millis(500), |r| match r {
        [0x92, 0x00, percent @ 0..=100, ..] => Some(*percent),
        _ => None,
    })?;
    Ok(answer.map_or(Reading::Away, |percent| level(percent, false)))
}

pub const FAMILIES: &[Family] = &[
    Family {
        maker: STEELSERIES,
        kind: Device::Mouse,
        at: &[on(3)],
        ask: aerox,
        seldom: false,
        products: &[
            (0x183A, Link::Cable, "Aerox 3"),
            (0x1838, Link::Radio, "Aerox 3"),
            (0x187A, Link::Cable, "Aerox 3 CS2"),
            (0x1878, Link::Radio, "Aerox 3 CS2"),
            (0x1892, Link::Cable, "Aerox 3 Gen 2"),
            (0x1890, Link::Radio, "Aerox 3 Gen 2"),
            (0x1854, Link::Cable, "Aerox 5"),
            (0x1852, Link::Radio, "Aerox 5"),
            (0x185E, Link::Cable, "Aerox 5 Destiny 2"),
            (0x185C, Link::Radio, "Aerox 5 Destiny 2"),
            (0x1862, Link::Cable, "Aerox 5 Diablo IV"),
            (0x1860, Link::Radio, "Aerox 5 Diablo IV"),
            (0x185A, Link::Cable, "Aerox 9"),
            (0x1858, Link::Radio, "Aerox 9"),
            (0x1874, Link::Radio, "Aerox 9 WoW"),
            (0x1842, Link::Cable, "Prime"),
            (0x1840, Link::Radio, "Prime"),
            (0x184A, Link::Cable, "Prime Mini"),
            (0x1848, Link::Radio, "Prime Mini"),
        ],
    },
    Family { maker: STEELSERIES, kind: Device::Mouse, at: &[on(3)], ask: rival, seldom: false, products: &[(0x1830, Link::Radio, "Rival 3"), (0x1872, Link::Radio, "Rival 3 Gen 2")] },
    Family { maker: STEELSERIES, kind: Device::Mouse, at: &[on(0)], ask: rival, seldom: false, products: &[(0x172B, Link::Cable, "Rival 650"), (0x1726, Link::Radio, "Rival 650")] },
    Family { maker: STEELSERIES, kind: Device::Mouse, at: &[on(2)], ask: rival_pro, seldom: false, products: &[(0x1880, Link::Radio, "Rival Pro")] },
    Family {
        maker: STEELSERIES,
        kind: Device::Headset,
        at: &[at(0xFF43, 0x0202)],
        ask: arctis_1,
        seldom: false,
        products: &[(0x12B3, Link::Radio, "Arctis 1"), (0x12B6, Link::Radio, "Arctis 1"), (0x12D7, Link::Radio, "Arctis 7X"), (0x12D5, Link::Radio, "Arctis 7P")],
    },
    Family {
        maker: STEELSERIES,
        kind: Device::Headset,
        at: &[at(0xFF43, 0x0202)],
        ask: arctis_7,
        seldom: false,
        products: &[(0x1260, Link::Radio, "Arctis 7"), (0x12AD, Link::Radio, "Arctis 7"), (0x1252, Link::Radio, "Arctis Pro"), (0x1280, Link::Radio, "Arctis Pro")],
    },
    Family { maker: STEELSERIES, kind: Device::Headset, at: &[on(0)], ask: arctis_9, seldom: false, products: &[(0x12C2, Link::Radio, "Arctis 9"), (0x12C4, Link::Radio, "Arctis 9X")] },
    Family { maker: STEELSERIES, kind: Device::Headset, at: &[on(0)], ask: arctis_pro, seldom: false, products: &[(0x1290, Link::Radio, "Arctis Pro")] },
    Family {
        maker: STEELSERIES,
        kind: Device::Headset,
        at: &[on(4)],
        ask: nova_pro,
        seldom: false,
        products: &[(0x12E0, Link::Radio, "Arctis Nova Pro"), (0x12E5, Link::Radio, "Arctis Nova Pro"), (0x225D, Link::Radio, "Arctis Nova Pro"), (0x2290, Link::Radio, "Arctis Nova Pro Omni")],
    },
    Family {
        maker: STEELSERIES,
        kind: Device::Headset,
        at: &[at(0xFFC0, 0x0001)],
        ask: nova,
        seldom: false,
        products: &[
            (0x220E, Link::Radio, "Arctis 7+"),
            (0x2212, Link::Radio, "Arctis 7P+"),
            (0x2216, Link::Radio, "Arctis 7X+"),
            (0x2236, Link::Radio, "Arctis 7+"),
            (0x2269, Link::Radio, "Arctis Nova 3P"),
            (0x226D, Link::Radio, "Arctis Nova 3X"),
            (0x2232, Link::Radio, "Arctis Nova 5"),
            (0x2253, Link::Radio, "Arctis Nova 5X"),
            (0x2255, Link::Radio, "Arctis Nova 5X"),
            (0x2264, Link::Radio, "Arctis Nova 5X"),
            (0x230A, Link::Radio, "Arctis GameBuds"),
            (0x2317, Link::Radio, "Arctis GameBuds X"),
            (0x2202, Link::Radio, "Arctis Nova 7"),
            (0x2206, Link::Radio, "Arctis Nova 7X"),
            (0x220A, Link::Radio, "Arctis Nova 7P"),
            (0x223A, Link::Radio, "Arctis Nova 7"),
            (0x227A, Link::Radio, "Arctis Nova 7"),
            (0x22A4, Link::Radio, "Arctis Nova 7X"),
            (0x22A1, Link::Radio, "Arctis Nova 7"),
            (0x227E, Link::Radio, "Arctis Nova 7"),
            (0x2258, Link::Radio, "Arctis Nova 7X"),
            (0x229E, Link::Radio, "Arctis Nova 7X"),
            (0x22AD, Link::Radio, "Arctis Nova 7"),
            (0x22A9, Link::Radio, "Arctis Nova 7"),
            (0x22A5, Link::Radio, "Arctis Nova 7X"),
            (0x22A7, Link::Radio, "Arctis Nova 7P"),
            (0x2298, Link::Radio, "Arctis Nova 7"),
            (0x22AB, Link::Radio, "Arctis Nova 7"),
        ],
    },
];
