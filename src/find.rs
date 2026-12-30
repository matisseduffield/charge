//! Looks for every mouse, headset and controller that Charge can ask, and asks them.

use crate::{Device, Reading, bluetooth, controller, family, headset, logitech, seen::Seen, standard};
use hidapi::HidApi;
use std::{collections::HashMap, time::Instant};

/// How it's connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Cable,
    Radio,
    /// Through a receiver that says nothing about which model is behind it.
    Shared,
    Bluetooth,
}

/// A device that was asked just now.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The path to it: the maker's and the product's number, and which one it is behind a receiver.
    pub via: String,
    pub kind: Device,
    /// Empty if it wasn't awake to say.
    pub name: String,
    pub link: Link,
    /// It's certainly there, whether or not it answers.
    pub sure: bool,
    pub reading: Reading,
}

impl Found {
    pub fn is_live(&self) -> bool {
        matches!(self.reading, Reading::Level { .. } | Reading::Rough { .. } | Reading::Filling)
    }
}

/// What's remembered from one time of asking to the next, as long as Charge runs.
#[derive(Default)]
pub struct Memory {
    /// What's behind a receiver or on a cable, by Windows' path to that: its kind and name, or nothing if it's a keyboard or so.
    pub names: HashMap<String, Option<(Device, String)>>,
    /// When those that mustn't be asked often were asked, and what they said.
    pub seldom: HashMap<String, (Instant, Reading)>,
}

/// `wanted` says whether that kind is shown at all, and `skip` whether this one is to be left alone.
pub fn scan(api: &HidApi, memory: &mut Memory, seen: &mut Seen, wanted: &dyn Fn(Device) -> bool, skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut found = logitech::read(api, memory, seen, wanted, skip);
    if wanted(Device::Headset) {
        found.extend(headset::read(api, seen, skip));
    }
    for family in family::every().filter(|family| wanted(family.kind)) {
        found.extend(family.read(api, memory, seen, skip));
    }
    found.extend(crate::corsair::read(api, seen, wanted, skip));
    found.extend(crate::asus::read(api, seen, wanted, skip));
    let places = |address: &str, usage: u16| {
        api.device_list().any(|d| (d.usage_page(), d.usage()) == (1, usage) && bluetooth::address(&d.path().to_string_lossy()).as_deref() == Some(address))
    };
    let nodes = crate::windows::bluetooth();
    let by_bluetooth = bluetooth::gather(&nodes, |at| places(at, 2), |at| places(at, 6), |at| places(at, 4) || places(at, 5));
    found.extend(by_bluetooth.into_iter().filter(|f| wanted(f.kind) && !skip(&f.via)));
    if wanted(Device::Controller) {
        found.extend(controller::read(api, &nodes, skip));
    }
    let known = |maker, product| controller::listened(maker, product).is_some() || maker == logitech::LOGITECH || family::every().any(|f| f.maker == maker && f.product(product).is_some());
    found.extend(standard::read(api, wanted, &known).into_iter().filter(|f| !skip(&f.via)));
    once(found)
}

/// Each path once. The first counts, unless a later one knows more.
fn once(found: Vec<Found>) -> Vec<Found> {
    let mut all: Vec<Found> = Vec::new();
    for new in found {
        match all.iter_mut().find(|old| old.via == new.via) {
            Some(old) if !old.is_live() && new.is_live() => *old = new,
            Some(_) => {}
            None => all.push(new),
        }
    }
    all
}

/// A device's own name without what goes without saying, short enough to stand below a ring.
pub fn plain(name: &str) -> String {
    const IDLE: [&str; 21] = [
        "logitech", "logi", "razer", "steelseries", "corsair", "hyperx", "asus", "wireless", "gaming", "mouse", "headset", "lightspeed", "receiver", "dongle", "usb", "2.4g", "2.4ghz", "optical", "ergonomic", "rechargeable", "bluetooth",
    ];
    let clean: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let words: Vec<&str> = clean.split_whitespace().filter(|word| !IDLE.contains(&word.to_lowercase().trim_matches(['(', ')', ','])) ).collect();
    // Nothing but such words: then they're all there is to tell it by.
    let words = if words.is_empty() { clean.split_whitespace().collect() } else { words };
    words.join(" ").chars().take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_never_empty() {
        let names = ["Wireless Mouse MX Master 3", "G502 LIGHTSPEED Wireless Gaming Mouse", "USB Receiver", " Pro  X\t2 ", ""];
        assert_eq!(names.map(plain), ["MX Master 3", "G502", "USB Receiver", "Pro X 2", ""]);
    }

    #[test]
    fn the_one_that_knows_more_counts() {
        let one = |via: &str, reading| Found { via: via.into(), kind: Device::Mouse, name: "A".into(), link: Link::Radio, sure: true, reading };
        let live = Reading::Level { percent: 5, charging: false };
        assert_eq!(once(vec![one("a", Reading::Away), one("a", live), one("b", live), one("b", Reading::Away)]), vec![one("a", live), one("b", live)]);
    }
}
