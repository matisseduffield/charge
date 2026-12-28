//! Logitech's HID++ 2.0, as far as the battery goes. Only questions are asked, nothing in the mouse is changed.

use crate::{Reading, line::{Hid, Line, ask, listen}, seen::Seen};
use hidapi::HidApi;
use std::time::Duration;

const LOGITECH: u16 = 0x046D;
/// Lightspeed receivers. The mouse is number 1 behind them.
const RECEIVERS: [u16; 4] = [0xC539, 0xC53A, 0xC547, 0xC54D];
/// The Superlight and Superlight 2 by cable.
const CABLES: [u16; 2] = [0xC094, 0xC09B];
/// In the low half of the fourth byte, to tell our answers from those for G HUB.
const OURS: u8 = 0x0A;
const WAIT: Duration = Duration::from_millis(500);

const UNIFIED: u16 = 0x1004;
const STATUS: u16 = 0x1000;
const VOLTAGE: u16 = 0x1001;

#[derive(Debug, PartialEq)]
pub enum Fault {
    /// No answer, or the receiver says it can't reach the mouse.
    Silent,
    /// The mouse answered, but has nothing here that we know.
    Unknown,
    Broken(String),
}

enum Answer {
    Said([u8; 16]),
    Refused,
    Unreachable,
}

fn question(line: &mut dyn Line, device: u8, feature: u8, function: u8, with: &[u8]) -> Result<[u8; 16], Fault> {
    let call = function << 4 | OURS;
    let mut bytes = [0u8; 20];
    bytes[..4].copy_from_slice(&[0x11, device, feature, call]);
    bytes[4..4 + with.len()].copy_from_slice(with);
    let pick = |r: &[u8]| match r {
        [0x11, d, f, c, rest @ ..] if (*d, *f, *c) == (device, feature, call) && rest.len() >= 16 => Some(Answer::Said(rest[..16].try_into().ok()?)),
        [0x11, d, 0xFF, f, c, ..] if (*d, *f, *c) == (device, feature, call) => Some(Answer::Refused),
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
            None => {}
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
        return Ok(Reading::Level { percent: percent.min(100), charging: matches!(state, 1..=4) });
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
    if millivolts >= POINTS[0].0 {
        return 100;
    }
    for pair in POINTS.windows(2) {
        let [(high, more), (low, less)] = [pair[0], pair[1]];
        if millivolts >= low {
            let along = f32::from(millivolts - low) / f32::from(high - low);
            return (f32::from(less) + along * f32::from(more - less)).round() as u8;
        }
    }
    0
}

pub fn read(api: &HidApi, seen: &mut Seen) -> Reading {
    let mut found = None;
    // By cable first: while it charges the receiver may still answer for it with something old.
    for (products, device) in [(&CABLES[..], 0xFF), (&RECEIVERS[..], 1)] {
        let paths = |usage| {
            api.device_list().filter(move |d| d.vendor_id() == LOGITECH && products.contains(&d.product_id()) && d.usage_page() == 0xFF00 && d.usage() == usage)
        };
        for info in paths(2) {
            found = found.or(Some(Reading::Away));
            let to = match info.open_device(api) {
                Ok(to) => to,
                Err(why) => {
                    seen.failed(format!("mouse: opening {:04X} failed: {why}", info.product_id()));
                    found = Some(Reading::Busy);
                    continue;
                }
            };
            let also = paths(1).find(|d| d.product_id() == info.product_id()).and_then(|d| d.open_device(api).ok());
            match battery(&mut Hid { to, also }, device) {
                Ok(reading) => return reading,
                Err(Fault::Silent) => {}
                Err(why) => {
                    seen.failed(format!("mouse: {:04X} answered, but: {why:?}", info.product_id()));
                    found = Some(Reading::Missing);
                }
            }
        }
    }
    found.unwrap_or_else(|| {
        seen.failed("mouse: no receiver or cable that is known here".into());
        Reading::Missing
    })
}
