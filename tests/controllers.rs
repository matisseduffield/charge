//! Game controllers: what they say, and how they go along with mice and headsets. All of it is made up.

use charge::{
    Device, Reading, Step,
    bluetooth::{self, Node},
    controller::{MICROSOFT, NINTENDO, SONY, Slot, heard, listen, xbox},
    find::{Found, Link},
    keep::{Kept, News, Number},
    line::Line,
    prefs::Prefs,
};
use std::time::Duration;

fn level(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

fn charging(percent: u8) -> Reading {
    Reading::Level { percent, charging: true }
}

fn rough(step: Step) -> Reading {
    Reading::Rough { step, charging: false }
}

fn one(via: &str, kind: Device, name: &str, link: Link, reading: Reading) -> Found {
    Found { via: via.into(), kind, name: name.into(), link, sure: false, reading }
}

fn desk() -> Vec<Found> {
    vec![one("046D:C54D/1", Device::Mouse, "G Pro X Superlight", Link::Radio, level(72)), one("03F0:098D", Device::Headset, "Cloud Alpha Wireless", Link::Radio, level(38))]
}

fn pad(reading: Reading) -> Found {
    one("bt/A1B2C3D4E5F6", Device::Controller, "DualSense", Link::Bluetooth, reading)
}

/// A report of this length with this number, and one more byte that isn't nought.
fn report(long: usize, number: u8, at: usize, byte: u8) -> Vec<u8> {
    let mut all = vec![0; long];
    (all[0], all[at]) = (number, byte);
    all
}

#[test]
fn playstation() {
    let cable = |byte| heard(SONY, 0x0CE6, false, &report(64, 0x01, 53, byte));
    assert_eq!([0x00, 0x07, 0x0A, 0x14, 0x2A, 0xB3].map(cable), [Some(level(5)), Some(level(75)), Some(level(100)), Some(charging(45)), Some(charging(100)), Some(Reading::On)]);
    assert_eq!(heard(SONY, 0x0DF2, true, &report(78, 0x31, 54, 0x06)), Some(level(65)));
    // The short form by Bluetooth is as long as Windows makes it, and has nothing about the battery.
    assert_eq!(heard(SONY, 0x0CE6, true, &report(78, 0x01, 53, 0x06)), None);
    assert_eq!(heard(SONY, 0x0CE6, false, &[1, 2, 3]), None);
    let older = |byte| heard(SONY, 0x09CC, false, &report(64, 0x01, 30, byte));
    assert_eq!([0x05, 0x15, 0x1B, 0x1F, 0x0A].map(older), [Some(level(55)), Some(charging(55)), Some(charging(100)), Some(Reading::On), Some(level(100))]);
    assert_eq!(heard(SONY, 0x05C4, true, &report(547, 0x11, 32, 0x03)), Some(level(35)));
    // Sony's receiver speaks for a controller that isn't there.
    assert_eq!(heard(SONY, 0x0BA0, false, &report(64, 0x01, 31, 4)), Some(Reading::Away));
    assert_eq!(heard(SONY, 0x0BA0, false, &report(64, 0x01, 30, 8)), Some(level(85)));
}

#[test]
fn switch() {
    let says = |byte| heard(NINTENDO, 0x2009, true, &report(49, 0x30, 2, byte));
    assert_eq!([0x8E, 0x60, 0x40, 0x20, 0x00, 0xF0].map(says), [Some(rough(Step::Full)), Some(rough(Step::Medium)), Some(rough(Step::Low)), Some(rough(Step::Empty)), Some(rough(Step::Empty)), None]);
    assert_eq!(says(0x50), Some(Reading::Rough { step: Step::Low, charging: true }));
    assert_eq!(heard(NINTENDO, 0x2009, true, &report(12, 0x3F, 2, 0x80)), None);
}

/// Whatever is sent to it fails the test.
struct Speaks(Vec<Vec<u8>>);

impl Line for Speaks {
    fn send(&mut self, _: &[u8]) -> Result<(), String> {
        panic!("controllers aren't asked anything")
    }
    fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
        Ok((!self.0.is_empty()).then(|| self.0.remove(0)))
    }
}

#[test]
fn listening_asks_nothing_and_ends() {
    let short = || report(78, 0x01, 1, 9);
    let hear = |all, by_bluetooth| listen(&mut Speaks(all), SONY, 0x0CE6, by_bluetooth).unwrap();
    assert_eq!(hear(vec![short(), report(78, 0x31, 54, 0x04)], true), level(45));
    assert_eq!(hear(vec![short(); 1000], true), Reading::On);
    assert_eq!((hear(vec![], true), hear(vec![], false)), (Reading::On, Reading::Away));
}

#[test]
fn xbox_controllers_are_rough_and_never_twice() {
    let slot = |maker, product, kind, level| Slot { maker, product, kind, level };
    let short = |found: Vec<Found>| found.into_iter().map(|f| (f.via, f.name, f.reading)).collect::<Vec<_>>();
    let all = vec![slot(MICROSOFT, 0x0B12, 2, 2), slot(MICROSOFT, 0x0B12, 3, 0), slot(0x2DC8, 0x3106, 1, 3), slot(0x1532, 0x0A3F, 3, 0)];
    let wanted = [("045E:0B12", "Xbox Controller", rough(Step::Medium)), ("045E:0B12#2", "Xbox Controller", rough(Step::Empty)), ("2DC8:3106", "8BitDo controller", Reading::On)];
    assert_eq!(short(xbox(all, &[])), wanted.map(|(a, b, c)| (a.to_owned(), b.to_owned(), c)));
    // Bluetooth knows it better, whatever number Windows gives it here.
    for product in [0x0B13, 0x02FF] {
        assert!(xbox(vec![slot(MICROSOFT, product, 3, 3)], &[(MICROSOFT, 0x0B13)]).is_empty());
    }
    let both = vec![slot(MICROSOFT, 0x0B12, 2, 1), slot(MICROSOFT, 0x0B13, 3, 3)];
    assert_eq!(short(xbox(both, &[(MICROSOFT, 0x0B13)])), [("045E:0B12".into(), "Xbox Controller".into(), rough(Step::Low))]);
}

#[test]
fn one_on_a_cable_without_a_battery_never_comes_up() {
    let mut kept = Kept::default();
    let mut found = desk();
    found.extend(xbox(vec![Slot { maker: MICROSOFT, product: 0x028E, kind: 1, level: 3 }], &[]));
    kept.hear(found, 1000, &Prefs::default());
    assert_eq!(kept.devices.len(), 2);
}

#[test]
fn bluetooth_controllers() {
    let node = |id: &str, name: &str, percent, class, category: &str| Node { id: id.into(), name: name.into(), percent, connected: Some(true), class, category: category.into() };
    let nodes = [
        node(r"BTHLE\Dev_AABBCCDDEEFF\8&2&0&aabbccddeeff", "Xbox Wireless Controller", Some(80), None, ""),
        node(r"BTHLEDEVICE\{00001812-0000-1000-8000-00805F9B34FB}_DEV_VID&02045E_PID&0B13_REV&0509_AABBCCDDEEFF\9&1&0&0010", "HID", None, None, ""),
        node(r"BTHENUM\Dev_111111111111\1", "Something", Some(40), Some(0x002508), ""),
        node(r"BTHLE\Dev_222222222222\1", "Pad", Some(55), None, "Input.Gaming"),
        // A keyboard that can be played on, a phone, and a mouse that has a stick.
        node(r"BTHLE\Dev_333333333333\1", "Analog Keyboard", Some(60), None, ""),
        node(r"BTHENUM\Dev_444444444444\1", "Phone", Some(1), Some(0x5A020C), ""),
        node(r"BTHLE\Dev_555555555555\1", "MX Ergo", Some(70), None, ""),
    ];
    let found = bluetooth::gather(&nodes, |at| at.starts_with('5'), |at| at.starts_with(['3', 'A']), |at| at.starts_with(['3', '5', 'A']));
    let short: Vec<_> = found.iter().map(|f| (f.name.as_str(), f.kind, f.reading)).collect();
    assert_eq!(short, [("Something", Device::Controller, level(40)), ("Pad", Device::Controller, level(55)), ("MX Ergo", Device::Mouse, level(70)), ("Xbox Controller", Device::Controller, level(80))]);
    assert_eq!(bluetooth::product(&nodes[1].id), Some((0x045E, 0x0B13)));
    assert_eq!(bluetooth::product(r"BTHENUM\{00001124-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0CE6\8&1"), Some((0x054C, 0x0CE6)));
    assert_eq!(bluetooth::product(&nodes[0].id), None);
}

#[test]
fn it_stands_below_the_other_two() {
    let (mut kept, prefs) = (Kept::default(), Prefs::default());
    kept.hear([vec![pad(rough(Step::Medium))], desk()].concat(), 1000, &prefs);
    let kinds = |kept: &Kept| {
        let (large, rest) = kept.arranged(&prefs);
        [large, rest].map(|some| some.iter().map(|item| item.kind).collect::<Vec<_>>())
    };
    assert_eq!(kinds(&kept), [vec![Device::Mouse, Device::Headset], vec![Device::Controller]]);
    assert_eq!(kept.words(&prefs), "Mouse 72%\nHeadset 38%\nController medium");
    assert_eq!(kept.level(&prefs), Some(38));
    // Off, its level doesn't count for the icon, but what it was is still known.
    kept.hear(desk(), 1300, &prefs);
    assert_eq!(kept.words(&prefs), "Mouse 72%\nHeadset 38%\nController off, last medium");
    let gone = &kept.devices[0];
    assert_eq!((gone.face("Controller").number, gone.known.more(gone.kind, 1000 + 7200).unwrap().as_str()), (Number::Word("Off"), "Medium, 2 h ago"));
    // With only a mouse it's the second large one.
    let mut kept = Kept::default();
    kept.hear(vec![pad(level(65)), desk().remove(0)], 1000, &prefs);
    assert_eq!(kinds(&kept), [vec![Device::Mouse, Device::Controller], vec![]]);
}

#[test]
fn it_can_be_switched_off_like_the_others() {
    let (mut kept, mut prefs) = (Kept::default(), Prefs::default());
    kept.hear([vec![pad(level(65))], desk()].concat(), 1000, &prefs);
    let id = |kept: &Kept, kind| kept.devices.iter().find(|item| item.kind == kind).unwrap().id;
    kept.flip(id(&kept, Device::Controller), &mut prefs);
    assert_eq!((prefs.controller, kept.words(&prefs).as_str()), (false, "Mouse 72%\nHeadset 38%"));
    kept.flip(id(&kept, Device::Mouse), &mut prefs);
    kept.flip(id(&kept, Device::Headset), &mut prefs);
    assert!(prefs.headset, "one always stays");
    // Only the controller is a choice as well, and stays one.
    let folder = std::env::temp_dir().join(format!("charge-controller-{}", std::process::id()));
    let alone = Prefs { mouse: false, headset: false, ..Default::default() };
    alone.save(&folder.join("settings.json")).unwrap();
    assert_eq!(Prefs::load(&folder.join("settings.json")), alone);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_rough_level_brings_one_message() {
    let mut prefs = Prefs::default();
    let told = |kept: &mut Kept, step, when, prefs: &Prefs| kept.hear(vec![pad(rough(step))], when, prefs).into_iter().map(|told| (told.step, told.what)).collect::<Vec<_>>();
    let mut kept = Kept::default();
    // At fifteen percent low is still too early, and nothing comes twice while it wavers.
    let steps = [Step::Full, Step::Medium, Step::Low, Step::Empty, Step::Low, Step::Empty];
    let all: Vec<_> = steps.iter().zip(1..).flat_map(|(step, at)| told(&mut kept, *step, at * 300, &prefs)).collect();
    assert_eq!(all, [(Some(Step::Empty), News::Low)]);
    told(&mut kept, Step::Full, 3000, &prefs);
    prefs.low_at = 30;
    let all: Vec<_> = steps.iter().zip(11..).flat_map(|(step, at)| told(&mut kept, *step, at * 300, &prefs)).collect();
    assert_eq!(all, [(Some(Step::Low), News::Low)]);
}

#[test]
fn the_time_left_waits_for_two_of_its_large_steps() {
    let mut kept = Kept::default();
    let mut left = Vec::new();
    // An hour and a half for each ten.
    for check in 0..60u64 {
        let percent = 85 - (check / 18) as u8 * 10;
        kept.hear(vec![pad(level(percent))], 1000 + check * 300, &Prefs::default());
        left.push(kept.devices[0].hours());
    }
    assert_eq!((left[35], left[36]), (None, Some(10)));
    // A rough one never says.
    let mut kept = Kept::default();
    (0..60u64).for_each(|check| _ = kept.hear(vec![pad(rough(if check < 30 { Step::Full } else { Step::Low }))], 1000 + check * 300, &Prefs::default()));
    assert_eq!(kept.devices[0].hours(), None);
}

#[test]
fn it_is_all_still_there_next_time() {
    let folder = std::env::temp_dir().join(format!("charge-pads-{}", std::process::id()));
    let file = folder.join("charge.json");
    let mut kept = Kept::default();
    kept.hear([vec![pad(rough(Step::Low))], desk()].concat(), 1_798_596_000, &Prefs::default());
    kept.hear([vec![pad(rough(Step::Empty))], desk()].concat(), 1_798_606_000, &Prefs::default());
    kept.save(&file).unwrap();
    let back = Kept::load(&file);
    assert_eq!(back.devices[0].known.said().unwrap(), "Empty");
    assert_eq!(back.devices.iter().map(|item| &item.known.week).collect::<Vec<_>>(), kept.devices.iter().map(|item| &item.known.week).collect::<Vec<_>>());
    // From a version without the line: it begins with the last level.
    std::fs::write(&file, r#"{"devices":[{"kind":"Mouse","name":"A","id":1,"last":69,"at":1798596000}]}"#).unwrap();
    assert_eq!(Kept::load(&file).devices[0].known.week.line(1_798_599_600, 0).len(), 2);
    std::fs::remove_dir_all(folder).unwrap();
}

/// On whatever this runs on: it must neither fall over nor find anything that isn't there.
#[test]
fn looking_for_real_ones_is_harmless() {
    assert!(charge::windows::slots().len() <= 4);
    let east = charge::windows::east();
    assert!(east.abs() <= 14 * 3600 && east % 900 == 0, "{east}");
}

#[test]
fn a_rough_level_that_wavers_is_told_once() {
    let mut known = charge::keep::Known::default();
    let prefs = Prefs { low_at: 30, ..Default::default() };
    let mut heard = |step, charging| known.hear(Reading::Rough { step, charging }, 1000, &prefs).is_some();
    let steps = [Step::Full, Step::Medium, Step::Low, Step::Medium, Step::Low, Step::Medium, Step::Medium, Step::Low];
    assert_eq!(steps.map(|step| heard(step, false)), [false, false, true, false, false, false, false, false]);
    // Charged, or with another battery in it, the next time counts.
    assert_eq!([(Step::Low, true), (Step::Low, false), (Step::Full, false), (Step::Low, false)].map(|(step, charging)| heard(step, charging)), [false, true, false, true]);
}
