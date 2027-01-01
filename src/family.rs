//! Devices that all answer the same question the same way, and how to find them. Each maker has a file with its families.

use crate::{Device, Reading, find::{Found, Link, Memory}, line::{Hid, Line}, seen::Seen};
use hidapi::{DeviceInfo, HidApi};
use std::time::{Duration, Instant};

pub type Told = Result<Reading, String>;

/// Which of its paths a device answers on. Nought, or less than nought for the interface, is any.
#[derive(Clone, Copy, Debug)]
pub struct At {
    /// Any means any of those that makers can use as they like, or on a certain interface everything but the pointer and the keys.
    pub page: u16,
    pub usage: u16,
    pub interface: i8,
}

pub const ANY: At = At { page: 0, usage: 0, interface: -1 };

pub const fn at(page: u16, usage: u16) -> At {
    At { page, usage, interface: -1 }
}

/// Any path on this interface.
pub const fn on(interface: i8) -> At {
    At { page: 0, usage: 0, interface }
}

impl At {
    pub fn fits(&self, info: &DeviceInfo) -> bool {
        self.takes(info.usage_page(), info.usage(), info.interface_number())
    }

    pub fn takes(&self, page: u16, usage: u16, interface: i32) -> bool {
        let any = page >= 0xFF00 || self.interface >= 0 && page != 1;
        (if self.page == 0 { any } else { page == self.page })
            && (self.usage == 0 || usage == self.usage)
            // Whatever has only one interface isn't given a number for it.
            && (self.interface < 0 || interface == i32::from(self.interface) || (self.interface == 0 && interface < 0))
    }
}

pub struct Family {
    pub maker: u16,
    pub kind: Device,
    /// Tried one after the other.
    pub at: &'static [At],
    /// Told which product it is, as some differ a little.
    pub ask: fn(&mut dyn Line, u16) -> Told,
    /// It loses its connection or its nerve when it's asked often.
    pub seldom: bool,
    pub products: &'static [(u16, Link, &'static str)],
}

/// How long one of those is left alone, and how long if it wasn't on or another program had it.
pub const SELDOM: Duration = Duration::from_secs(5 * 60 - 10);
pub const SOONER: Duration = Duration::from_secs(50);

pub fn every() -> impl Iterator<Item = &'static Family> {
    [crate::razer::FAMILIES, crate::steelseries::FAMILIES, crate::corsair::FAMILIES, crate::hyperx::FAMILIES, crate::asus::FAMILIES, crate::compx::FAMILIES, crate::glorious::FAMILIES, crate::others::FAMILIES, crate::logitech::FAMILIES, crate::centurion::FAMILIES]
        .into_iter()
        .flatten()
}

/// It's only the maker's name for all that work with this receiver.
pub fn says_little(via: &str, name: &str) -> bool {
    every().any(|family| family.products.iter().any(|(product, link, called)| *link == Link::Shared && *called == name && *via == format!("{:04X}:{product:04X}", family.maker)))
}

/// Those with a battery for good that never say whether it's charging: a level that goes up is all there is to go by. Not on the list are
/// those whose battery comes out, as a full one may have been put in.
pub fn hides_charging(via: &str) -> bool {
    const THEY: [&str; 19] = [
        // SteelSeries: Arctis 1, 7X, 7P, 7, the wired base of the Pro, GameBuds and Rival Pro.
        "1038:12B3", "1038:12B6", "1038:12D7", "1038:12D5", "1038:1260", "1038:12AD", "1038:1252", "1038:1280", "1038:230A", "1038:2317", "1038:1880",
        // HyperX Cloud II with Kingston's number, Endgame Gear, and the Maxwell through its receiver.
        "0951:1718", "3367:1970", "3329:4B19", "3329:4B18", "3329:4B29", "3329:4B28", "3329:4BA9", "3329:4BA8",
    ];
    THEY.contains(&via)
}

impl Family {
    pub fn product(&self, id: u16) -> Option<&'static (u16, Link, &'static str)> {
        self.products.iter().find(|product| product.0 == id)
    }

    /// Asks each of them that's plugged in and isn't to be left alone.
    pub fn read(&self, api: &HidApi, memory: &mut Memory, seen: &mut Seen, skip: &dyn Fn(&str) -> bool) -> Vec<Found> {
        let mut found = Vec::new();
        for (product, link, name) in self.products {
            let mine = || api.device_list().filter(|d| (d.vendor_id(), d.product_id()) == (self.maker, *product));
            if mine().next().is_none() {
                continue;
            }
            let via = format!("{:04X}:{product:04X}", self.maker);
            if skip(&via) {
                continue;
            }
            let reading = match memory.seldom.get(&via) {
                Some((since, reading)) if self.seldom && since.elapsed() < if matches!(reading, Reading::Away | Reading::Busy) { SOONER } else { SELDOM } => *reading,
                _ => {
                    let reading = self.ask_all(api, &via, mine, *product, seen);
                    if self.seldom {
                        memory.seldom.insert(via.clone(), (Instant::now(), reading));
                    }
                    reading
                }
            };
            // A receiver that many models come with doesn't say whose it is, and what's on a cable would say something.
            found.push(Found { via, kind: self.kind, name: (*name).into(), link: *link, sure: *link == Link::Radio, reading });
        }
        found
    }

    fn ask_all<'a, I: Iterator<Item = &'a DeviceInfo>>(&self, api: &HidApi, via: &str, mine: impl Fn() -> I, product: u16, seen: &mut Seen) -> Reading {
        let mut result = Reading::Away;
        let mut faults = Vec::new();
        for at in self.at {
            for info in mine().filter(|d| at.fits(d)) {
                let mut line = match Hid::open(api, info) {
                    Ok(line) => line,
                    Err(why) => {
                        faults.push(format!("{via}: opening failed: {why}"));
                        result = Reading::Busy;
                        continue;
                    }
                };
                match (self.ask)(&mut line, product) {
                    Ok(Reading::Away) => result = Reading::Away,
                    Ok(reading) => return reading,
                    Err(why) => faults.push(format!("{via}: {:04X}/{:04X}: {why}", info.usage_page(), info.usage())),
                }
            }
        }
        // Several paths may fit, and only one of them be the right one. That counts only if none was.
        faults.into_iter().for_each(|fault| seen.failed(fault));
        result
    }
}

pub fn level(percent: u8, charging: bool) -> Reading {
    Reading::Level { percent: percent.min(100), charging }
}

/// A level in steps, from `least` to `most`.
pub fn steps(value: u8, least: u8, most: u8) -> u8 {
    let part = f32::from(value.clamp(least, most) - least) / f32::from(most - least);
    (part * 100.0).round() as u8
}

/// Straight lines between measured points, the fullest first.
pub fn between(millivolts: u16, points: &[(u16, u8)]) -> u8 {
    let Some(first) = points.first() else { return 0 };
    if millivolts >= first.0 {
        return first.1;
    }
    for pair in points.windows(2) {
        let [(high, more), (low, less)] = [pair[0], pair[1]];
        if millivolts >= low {
            let along = f32::from(millivolts - low) / f32::from(high - low);
            return (f32::from(less) + along * f32::from(more - less)).round() as u8;
        }
    }
    0
}
