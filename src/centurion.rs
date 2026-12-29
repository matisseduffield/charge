//! Logitech's newer headsets and the ASTRO ones, which have a language of their own. Only questions are asked. Their answers were
//! worked out by the people behind Solaar, HeadsetControl and BatteryHub.

use crate::{
    Device, Reading,
    family::{ANY, Family, Told, at, level},
    find::Link,
    line::{Line, ask, padded},
    logitech::LOGITECH,
};
use std::time::Duration;

const WAIT: Duration = Duration::from_millis(1200);
const PRO_X2: u16 = 0x0AF7;

/// What each frame begins with.
fn mark(product: u16) -> &'static [u8] {
    if product == PRO_X2 { &[0x51] } else { &[0x50, 0x23] }
}

fn frame(mark: &[u8], words: &[u8]) -> Vec<u8> {
    padded(&[mark, &[words.len() as u8 + 1, 0], words].concat(), 64)
}

fn words<'a>(mark: &[u8], frame: &'a [u8]) -> Option<&'a [u8]> {
    let rest = frame.strip_prefix(mark)?;
    let long = usize::from(*rest.first()?);
    rest.get(2..=long).filter(|words| !words.is_empty())
}

/// A question for the headset, passed on by the receiver. `Ok(None)` if it isn't on, or doesn't have what's asked about.
fn passed_on(line: &mut dyn Line, mark: &[u8], bridge: u8, feature: u8, with: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let long = with.len() as u8 + 3;
    let question = [&[bridge, 0x11, 0, long, 0, feature, 0x01], with].concat();
    let answer = ask(line, &frame(mark, &question), WAIT, |r| match words(mark, r)? {
        // The receiver itself refuses, or says that the headset has gone.
        [0xFF, b, 0x11, ..] if *b == bridge => Some(None),
        [b, 0x00, _, 0x00, ..] if *b == bridge => Some(None),
        // The headset refuses.
        [b, 0x10, _, _, 0x00, 0xFF, f, ..] if (*b, *f) == (bridge, feature) => Some(None),
        [b, 0x10, _, _, 0x00, f, _, rest @ ..] if (*b, *f) == (bridge, feature) => Some(Some(rest.to_vec())),
        _ => None,
    })?;
    Ok(answer.flatten())
}

pub fn battery(line: &mut dyn Line, product: u16) -> Told {
    let mark = mark(product);
    // Where the receiver keeps what passes questions on.
    let bridge = ask(line, &frame(mark, &[0x00, 0x01, 0x00, 0x03]), WAIT, |r| match words(mark, r)? {
        [0x00, 0x01, bridge, ..] => Some(*bridge),
        _ => None,
    })?;
    let Some(bridge) = bridge.filter(|bridge| *bridge != 0) else { return Ok(Reading::Away) };
    let Some(at) = passed_on(line, mark, bridge, 0x00, &[0x01, 0x04])? else { return Ok(Reading::Away) };
    match at.first() {
        Some(at) if *at != 0 => Ok(match passed_on(line, mark, bridge, *at, &[])?.as_deref() {
            Some([percent @ 0..=100, _, state, ..]) => level(*percent, matches!(state, 1..=3)),
            _ => Reading::Away,
        }),
        _ if product == PRO_X2 => first_pro_x2(line),
        _ => Err("it has no battery that is known here".into()),
    }
}

/// What the Pro X 2 answered before it got its first update.
fn first_pro_x2(line: &mut dyn Line) -> Told {
    let question = padded(&[0x51, 0x08, 0x00, 0x03, 0x1A, 0x00, 0x03, 0x00, 0x04, 0x0A], 64);
    let answer = ask(line, &question, WAIT, |r| match r {
        [0x51, 0x05, _, _, _, _, 0x00, ..] => Some(Reading::Away),
        [0x51, 0x0B, _, _, _, _, _, _, 0x04, _, percent @ 0..=100, _, state, ..] => Some(level(*percent, *state == 2)),
        _ => None,
    })?;
    Ok(answer.unwrap_or(Reading::Away))
}

/// The A50 X and the A50 of the fifth generation.
fn a50(line: &mut dyn Line, _: u16) -> Told {
    let answer = ask(line, &padded(&[0x02, 0x0C, 0x03, 0x00, 0x06, 0x0C], 64), WAIT, |r| match r {
        [0x02, 0x0C, 6..=0xFF, 0x00, 0x06, 0x00 | 0x0C, percent @ 0..=100, _, charging, ..] => Some(level(*percent, *charging != 0)),
        _ => None,
    })?;
    Ok(answer.unwrap_or(Reading::Away))
}

/// The ASTRO headsets from before Logitech bought it.
fn astro(line: &mut dyn Line, _: u16) -> Told {
    let mut question = |what: u8| {
        ask(line, &padded(&[0x02, what], 64), Duration::from_millis(500), |r| match r {
            [0x02, 0x02, 1..=0xFF, value, ..] => Some(Some(*value)),
            [0x02, 0x01, ..] => Some(None),
            _ => None,
        })
        .map(Option::flatten)
    };
    // In its stand it's charging, linked or not.
    if question(0x54)?.is_none_or(|state| state & 0x03 == 0) {
        return Ok(Reading::Away);
    }
    Ok(match question(0x7C)? {
        Some(value) if value & 0x7F <= 100 => level(value & 0x7F, value & 0x80 != 0),
        _ => Reading::Away,
    })
}

pub const FAMILIES: &[Family] = &[
    Family {
        maker: LOGITECH,
        kind: Device::Headset,
        at: &[at(0xFFA0, 0x0001)],
        ask: battery,
        seldom: false,
        products: &[
            (PRO_X2, Link::Radio, "G Pro X 2"),
            (0x0B18, Link::Radio, "G522"),
            (0x0B21, Link::Radio, "G325"),
            (0x0B35, Link::Radio, "ASTRO A20 X"),
            (0x0B45, Link::Radio, "G Pro X 3"),
        ],
    },
    Family { maker: LOGITECH, kind: Device::Headset, at: &[at(0xFF32, 0x0074)], ask: a50, seldom: false, products: &[(0x0B0B, Link::Radio, "ASTRO A50 X"), (0x0B1C, Link::Radio, "ASTRO A50")] },
    Family {
        maker: 0x9886,
        kind: Device::Headset,
        at: &[ANY],
        ask: astro,
        seldom: false,
        products: &[
            (0x002C, Link::Radio, "ASTRO A50"),
            (0x002D, Link::Radio, "ASTRO A50"),
            (0x002A, Link::Radio, "ASTRO A50"),
            (0x0037, Link::Radio, "ASTRO A20"),
            (0x0038, Link::Radio, "ASTRO A20"),
            (0x0039, Link::Radio, "ASTRO A20"),
            (0x0043, Link::Radio, "ASTRO A20"),
            (0x0044, Link::Radio, "ASTRO A20"),
            (0x0045, Link::Radio, "ASTRO A20"),
        ],
    },
];
