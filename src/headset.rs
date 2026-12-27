//! The HyperX Cloud Alpha Wireless, through its dongle. Only questions are asked, nothing in it is changed.

use crate::{Reading, line::{Hid, Line, ask}, seen::Seen};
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

pub fn read(api: &HidApi, seen: &mut Seen) -> Reading {
    let mut paths = api.device_list().filter(|d| (d.vendor_id(), d.product_id()) == (HYPERX, CLOUD_ALPHA) && d.usage_page() >= 0xFF00).peekable();
    if paths.peek().is_none() {
        seen.failed("headset: its dongle isn't plugged in".into());
        return Reading::Missing;
    }
    let mut result = Reading::Busy;
    for info in paths {
        match info.open_device(api).map_err(|e| e.to_string()).and_then(|to| battery(&mut Hid { to, also: None })) {
            Ok(Reading::Away) => result = Reading::Away,
            Ok(reading) => return reading,
            Err(why) => seen.failed(format!("headset: usage {:04X}/{:04X}: {why}", info.usage_page(), info.usage())),
        }
    }
    result
}
