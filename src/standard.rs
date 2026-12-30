//! The battery field that the USB standard has. Few devices use it, but it works for any maker's.

use crate::{Device, Reading, find::{Found, Link, plain}};
use hidapi::HidApi;

/// A level in the device's own steps, as a percentage. A field that's there but never filled in says nought.
pub fn scaled(value: u32, least: i32, most: i32) -> Option<u8> {
    let (value, least, most) = (i64::from(value), i64::from(least), i64::from(most));
    (value > 0 && most > least && (least..=most).contains(&value)).then(|| ((value - least) * 100 / (most - least)) as u8).filter(|percent| *percent > 0)
}

/// Whatever hasn't been asked in its own language already. `known` says which have.
pub fn read(api: &HidApi, wanted: &dyn Fn(Device) -> bool, known: &dyn Fn(u16, u16) -> bool) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let has = |id: (u16, u16), page, usage| api.device_list().any(|d| (d.vendor_id(), d.product_id(), d.usage_page(), d.usage()) == (id.0, id.1, page, usage));
    for info in api.device_list() {
        let id = (info.vendor_id(), info.product_id());
        let path = info.path().to_string_lossy();
        let via = crate::bluetooth::address(&path).filter(|_| path.contains("{0000")).map_or_else(|| format!("{:04X}:{:04X}", id.0, id.1), |address| format!("bt/{address}"));
        // Chargers and emergency power supplies have the same field.
        if id.0 == 0 || matches!(info.usage_page(), 0x84 | 0x85) || known(id.0, id.1) || found.iter().any(|f| f.via == via) {
            continue;
        }
        // A keyboard's receiver may move the pointer as well, and a drawing tablet does.
        let kind = if has(id, 1, 6) || info.usage_page() == 0x0D || has(id, 0x0D, 1) || has(id, 0x0D, 2) {
            continue;
        } else if has(id, 1, 2) {
            Device::Mouse
        } else if has(id, 0x0B, 5) {
            Device::Headset
        } else if has(id, 1, 4) || has(id, 1, 5) {
            Device::Controller
        } else {
            continue;
        };
        if !wanted(kind) {
            continue;
        }
        if let Some(reading @ Reading::Level { .. }) = crate::windows::described(&path) {
            let link = if via.starts_with("bt/") { Link::Bluetooth } else { Link::Radio };
            found.push(Found { via, kind, name: plain(info.product_string().unwrap_or_default()), link, sure: false, reading });
        }
    }
    found
}
