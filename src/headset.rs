//! The HyperX Cloud Alpha Wireless, through its dongle. Only questions are asked, nothing in it is changed.

use crate::{Device, Reading, find::{Found, Link}, line::{Hid, Line, ask}, seen::Seen};
use hidapi::HidApi;
use std::time::Duration;

const HYPERX: u16 = 0x03F0;
const CLOUD_ALPHA: u16 = 0x098D;
const WAIT: Duration = Duration::from_millis(500);

const CONNECTED: u8 = 0x03;
const LEVEL: u8 = 0x0B;
const CHARGING: u8 = 0x0C;

fn question(line: &mut dyn Line, what: u8) -> Result<Option<u8>, String> {
    let mut bytes = [0u8; 31];
    bytes[..3].copy_from_slice(&[0x21, 0xBB, what]);
    ask(line, &bytes, WAIT, |r| match r {
        [0x21, 0xBB, w, value, ..] if *w == what => Some(*value),
        _ => None,
    })
}

pub fn battery(line: &mut dyn Line) -> Result<Reading, String> {
    match question(line, CONNECTED)? {
        None | Some(1) => return Ok(Reading::Away),
        Some(_) => {}
    }
    if question(line, CHARGING)? == Some(1) {
        return Ok(Reading::Filling);
    }
    Ok(match question(line, LEVEL)? {
        Some(percent @ 0..=100) => Reading::Level { percent, charging: false },
        _ => Reading::Away,
    })
}

/// Nothing if its dongle isn't plugged in.
pub fn read(api: &HidApi, seen: &mut Seen, skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let via = format!("{HYPERX:04X}:{CLOUD_ALPHA:04X}");
    let mut paths = api.device_list().filter(|d| (d.vendor_id(), d.product_id()) == (HYPERX, CLOUD_ALPHA) && d.usage_page() >= 0xFF00).peekable();
    if paths.peek().is_none() || skip(&via) {
        return Vec::new();
    }
    let mut result = Reading::Busy;
    for info in paths {
        match Hid::open(api, info).and_then(|mut line| battery(&mut line)) {
            Ok(Reading::Away) => result = Reading::Away,
            Ok(reading) => {
                result = reading;
                break;
            }
            Err(why) => seen.failed(format!("{via}: {:04X}/{:04X}: {why}", info.usage_page(), info.usage())),
        }
    }
    vec![Found { via, kind: Device::Headset, name: "Cloud Alpha Wireless".into(), link: Link::Radio, sure: true, reading: result }]
}
