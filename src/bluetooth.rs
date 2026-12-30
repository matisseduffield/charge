//! Mice, headphones and controllers of any maker that are connected by Bluetooth. Windows asks those itself, for its own settings, so this only
//! looks up what it was told.

use crate::{Device, Reading, find::{Found, Link, plain}};
use std::collections::BTreeMap;

/// One entry in Windows' list of devices. A Bluetooth device has several.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub percent: Option<u8>,
    pub connected: Option<bool>,
    /// What it says it is, in the numbers that Bluetooth has for that.
    pub class: Option<u32>,
    /// The same in Windows' words.
    pub category: String,
}

/// The twelve digits every Bluetooth device has of its own, out of what Windows calls it.
pub fn address(id: &str) -> Option<String> {
    let id = id.to_ascii_uppercase();
    let digits = |from: &str| from.get(..12).filter(|a| a.bytes().all(|b| b.is_ascii_hexdigit()) && *a != "000000000000").map(str::to_owned);
    if let Some(at) = id.find("DEV_").and_then(|at| digits(&id[at + 4..])) {
        return Some(at);
    }
    // Such as BTHENUM\{0000111E-…}_LOCALMFG&0002\7&2D6C0B3F&0&F84E17A1B2C3_C00000000, or …&dev_vid… for the newer kind.
    id.split(['&', '_', '\\', '#']).filter(|part| part.len() == 12).filter_map(digits).next_back()
}

/// The maker's and the product's number, out of what Windows calls it: …_VID&0002045e_PID&0b13… or …_VID&02045e_PID&0b13….
pub fn product(id: &str) -> Option<(u16, u16)> {
    let id = id.to_ascii_uppercase();
    let number = |what: &str| {
        let digits = id[id.find(what)? + what.len()..].split(|c: char| !c.is_ascii_hexdigit()).next()?;
        u16::from_str_radix(digits.get(digits.len().checked_sub(4)?..)?, 16).ok()
    };
    Some((number("VID&")?, number("PID&")?))
}

fn kind(nodes: &[&Node], is_mouse: bool, is_keyboard: bool, is_controller: bool) -> Option<Device> {
    let name = nodes.iter().map(|node| node.name.to_lowercase()).collect::<Vec<_>>().join(" ");
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    // Xbox controllers have a few keys as well, and some keyboards can be played on.
    let says_so = |node: &&Node| node.category.starts_with("Input.Gam") || node.class.is_some_and(|class| class >> 8 & 0x1F == 5 && matches!(class >> 2 & 0xF, 1 | 2));
    if nodes.iter().any(says_so) || (is_controller && !is_mouse || has(&["xbox", "gamepad"])) && !has(&["keyboard", "headset"]) {
        return Some(Device::Controller);
    }
    if is_keyboard {
        return None;
    }
    for node in nodes {
        match node.category.as_str() {
            "Input.Mouse" => return Some(Device::Mouse),
            "Audio.Headphones" => return Some(Device::Headset),
            c if c.starts_with("Communication.Headset") => return Some(Device::Headset),
            _ => {}
        }
        // The larger group is in bits 8 to 12, and what it is within that in bits 2 to 7.
        match node.class.map(|class| (class >> 8 & 0x1F, class >> 2 & 0x3F)) {
            Some((4, 1 | 2 | 6)) => return Some(Device::Headset),
            Some((5, minor)) if minor >> 4 == 2 => return Some(Device::Mouse),
            // Speakers, phones and the like.
            Some((4, 3..) | (1..=3 | 5..=9, _)) => return None,
            _ => {}
        }
    }
    if is_mouse {
        return Some(Device::Mouse);
    }
    if has(&["speaker", "keyboard", "controller", "gamepad", "watch"]) {
        None
    } else if has(&["headset", "headphone", "earbud", "buds", "airpods"]) {
        Some(Device::Headset)
    } else {
        has(&["mouse"]).then_some(Device::Mouse)
    }
}

/// `moves`, `types` and `plays` say whether Windows takes the one with this address for a mouse, a keyboard or a controller.
pub fn gather(nodes: &[Node], moves: impl Fn(&str) -> bool, types: impl Fn(&str) -> bool, plays: impl Fn(&str) -> bool) -> Vec<Found> {
    let mut devices: BTreeMap<String, Vec<&Node>> = BTreeMap::new();
    for node in nodes {
        if let Some(address) = address(&node.id) {
            devices.entry(address).or_default().push(node);
        }
    }
    let one = |(address, nodes): (String, Vec<&Node>)| {
        let percent = nodes.iter().find_map(|node| node.percent)?;
        let kind = kind(&nodes, moves(&address), types(&address), plays(&address))?;
        // The device itself, and not one of the things it can do, each of which has an entry with a longer name.
        let itself = nodes.iter().filter(|node| node.id.to_ascii_uppercase().contains("\\DEV_"));
        let name = itself.clone().map(|node| &node.name).find(|name| !name.is_empty()).or_else(|| nodes.iter().map(|node| &node.name).find(|name| !name.is_empty()))?;
        // Some come up twice, once for each kind of Bluetooth, and use only one of the two.
        let said: Vec<bool> = itself.filter_map(|node| node.connected).collect();
        let on = said.is_empty() || said.contains(&true);
        let reading = if on { Reading::Level { percent, charging: false } } else { Reading::Away };
        Some(Found { via: format!("bt/{address}"), kind, name: plain(name), link: Link::Bluetooth, sure: false, reading })
    };
    devices.into_iter().filter_map(one).collect()
}
