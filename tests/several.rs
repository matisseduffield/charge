//! Any number of devices: which is which from one time to the next, what's shown, and what's kept.

use charge::{Device, Reading, find::{Found, Link}, keep::{Item, Kept, News}, prefs::{Follow, Prefs}};

fn level(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

fn charging(percent: u8) -> Reading {
    Reading::Level { percent, charging: true }
}

fn one(via: &str, kind: Device, name: &str, link: Link, reading: Reading) -> Found {
    Found { via: via.into(), kind, name: name.into(), link, sure: false, reading }
}

fn superlight(reading: Reading) -> Found {
    // While it's asleep it doesn't say its name either.
    one("046D:C54D/1", Device::Mouse, if reading == Reading::Away { "" } else { "G Pro X Superlight" }, Link::Radio, reading)
}

fn cloud(reading: Reading) -> Found {
    Found { sure: true, ..one("03F0:098D", Device::Headset, "Cloud Alpha Wireless", Link::Radio, reading) }
}

fn seen(kept: &Kept, prefs: &Prefs) -> Vec<(String, Option<Reading>)> {
    let shown = kept.shown(prefs);
    shown.iter().map(|item| (Kept::label(item, &shown), item.known.now)).collect()
}

fn folder(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("charge-{name}-{}", std::process::id()))
}

/// What the last version wrote on the PC of someone with the two devices it knew, and what becomes of it.
#[test]
fn the_two_from_before_go_on_as_they_were() {
    let (folder, usual) = (folder("before"), Prefs::default());
    let file = folder.join("charge.json");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(&file, r#"{"mouse":{"last":14,"warned":true,"last_call":false,"told_full":false,"at":1000,"from":60,"on":20000},"headset":{"last":38,"warned":false,"last_call":false,"told_full":false,"at":1000,"from":80,"on":9000},"anchor":[10,20]}"#).unwrap();
    let mut kept = Kept::load(&file);
    assert_eq!((kept.words(&usual).as_str(), kept.anchor), ("Mouse 14%\nHeadset 38%", Some((10, 20))));
    // The mouse is asleep the first time, and the headset is off.
    assert_eq!(kept.hear(vec![superlight(Reading::Away), cloud(Reading::Away)], 1300, &usual), []);
    assert_eq!(kept.words(&usual), "Mouse 14%\nHeadset off, last 38%");
    // Awake again: the same mouse, whose message was already there.
    assert_eq!(kept.hear(vec![superlight(level(13)), cloud(level(37))], 1600, &usual), []);
    assert_eq!(kept.words(&usual), "Mouse 13%\nHeadset 37%");
    let names: Vec<_> = kept.devices.iter().map(|item| (item.name.as_str(), item.known.hours().is_some())).collect();
    assert_eq!(names, [("G Pro X Superlight", true), ("Cloud Alpha Wireless", true)]);
    kept.save(&file).unwrap();
    let again = Kept::load(&file);
    assert_eq!((again.devices.len(), again.words(&usual).as_str()), (2, "Mouse 13%\nHeadset 37%"));
    // Should the version before be put back, it finds what it needs.
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!((raw["mouse"]["last"].as_u64(), raw["headset"]["last"].as_u64(), raw["mouse"]["warned"].as_bool()), (Some(13), Some(37), Some(true)));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_mouse_on_its_cable_is_still_the_same_mouse() {
    let usual = Prefs::default();
    let cable = |name: &str, reading| one("046D:C094", Device::Mouse, name, Link::Cable, reading);
    let mut kept = Kept::default();
    kept.hear(vec![superlight(level(20)), cloud(level(50))], 1000, &usual);
    let id = kept.devices[0].id;
    // Its receiver says it's away, or still something old, or nothing at all.
    for (radio, when) in [(Some(Reading::Away), 1300), (Some(level(20)), 1600), (None, 1900)] {
        let mut found: Vec<_> = [cable("G Pro X Superlight", charging(25))].into();
        found.extend(radio.map(superlight));
        found.push(cloud(level(50)));
        kept.hear(found, when, &usual);
        assert_eq!(kept.words(&usual), "Mouse 25%, charging\nHeadset 50%");
        assert_eq!((kept.devices.len(), kept.devices[0].id, kept.devices[0].via.as_str()), (2, id, "046D:C54D/1"));
    }
    // One that was never seen by radio, when only the receiver's maker shows that they belong together.
    let mut kept = Kept::default();
    kept.hear(vec![cable("G Pro X Superlight", charging(25)), superlight(Reading::Away)], 1000, &usual);
    kept.hear(vec![superlight(level(26))], 1300, &usual);
    assert_eq!((kept.devices.len(), kept.words(&usual).as_str()), (1, "Mouse 26%"));
    // Another mouse on the cable while the known one sleeps stays another.
    kept.hear(vec![one("046D:C08B", Device::Mouse, "G502", Link::Cable, charging(80)), superlight(Reading::Away)], 1600, &usual);
    assert_eq!(kept.words(&usual), "G502 80%, charging\nG Pro X Superlight 26%");
}

#[test]
fn a_receiver_that_many_share_keeps_the_name_it_learnt() {
    let usual = Prefs::default();
    let radio = |reading| one("373B:1085", Device::Mouse, "VXE R1", Link::Shared, reading);
    let mut kept = Kept::default();
    // Nothing answers yet, so nothing's there.
    kept.hear(vec![radio(Reading::Away)], 1000, &usual);
    assert!(kept.is_bare(&usual));
    kept.hear(vec![radio(level(60))], 1300, &usual);
    kept.hear(vec![one("373B:103F", Device::Mouse, "VXE Mad R", Link::Cable, charging(61)), radio(Reading::Away)], 1600, &usual);
    kept.hear(vec![radio(level(62))], 1900, &usual);
    assert_eq!((kept.devices.len(), kept.devices[0].title()), (1, "VXE Mad R"));
}

#[test]
fn what_is_gone_is_shown_only_if_nothing_else_is_there() {
    let usual = Prefs::default();
    let other = |reading| one("bt/AABBCCDDEEFF", Device::Mouse, "MX Master 3S", Link::Bluetooth, reading);
    let mut kept = Kept::default();
    kept.hear(vec![superlight(level(72)), other(level(40)), cloud(level(38))], 1000, &usual);
    assert_eq!(kept.words(&usual), "G Pro X Superlight 72%\nHeadset 38%\nMX Master 3S 40%");
    kept.hear(vec![other(level(39))], 90_000, &usual);
    assert_eq!(kept.words(&usual), "Mouse 39%\nHeadset unplugged, last 38%");
    kept.hear(vec![], 90_300, &usual);
    assert_eq!(seen(&kept, &usual), [("Mouse".into(), Some(Reading::Missing)), ("Headset".into(), Some(Reading::Missing))]);
    assert_eq!(kept.shown(&usual)[0].name, "MX Master 3S", "the one that was there last");
    // It comes back as the one it was.
    kept.hear(vec![superlight(level(71))], 90_600, &usual);
    assert_eq!((kept.devices.len(), kept.words(&usual).as_str()), (3, "Mouse 71%\nHeadset unplugged, last 38%"));
    // After two months nobody misses it. The one that's there is never forgotten.
    kept.hear(vec![superlight(level(70))], 90_600 + 61 * 86_400, &usual);
    assert_eq!(kept.devices.len(), 1);
}

#[test]
fn each_can_be_switched_off_but_one_stays() {
    let mut prefs = Prefs::default();
    let all = || vec![superlight(level(72)), one("1532:00B9", Device::Mouse, "Basilisk V3", Link::Radio, level(12)), cloud(level(38))];
    let mut kept = Kept::default();
    let news = kept.hear(all(), 1000, &prefs);
    assert_eq!(news.iter().map(|told| (told.label.as_str(), told.percent, told.what)).collect::<Vec<_>>(), [("Basilisk V3", 12, News::Low)]);
    let id = |kept: &Kept, name: &str| kept.devices.iter().find(|item| item.name == name).unwrap().id;
    let (a, b, c) = (id(&kept, "G Pro X Superlight"), id(&kept, "Basilisk V3"), id(&kept, "Cloud Alpha Wireless"));
    kept.flip(b, &mut prefs);
    assert_eq!((kept.words(&prefs).as_str(), kept.skips("1532:00B9"), prefs.mouse), ("Mouse 72%\nHeadset 38%", true, true));
    assert_eq!(kept.listed().len(), 3, "it can be switched on again");
    // It isn't asked, so it isn't found, and that doesn't make it gone.
    kept.hear(vec![superlight(level(72)), cloud(level(38))], 1300, &prefs);
    assert_eq!(kept.listed().len(), 3);
    kept.flip(c, &mut prefs);
    assert_eq!((kept.words(&prefs).as_str(), prefs.headset), ("Mouse 72%", false));
    // The last one can't go.
    kept.flip(a, &mut prefs);
    assert_eq!(kept.words(&prefs), "Mouse 72%");
    kept.flip(c, &mut prefs);
    kept.flip(b, &mut prefs);
    assert_eq!(kept.shown(&prefs).len(), 3);
}

#[test]
fn the_icon_takes_the_lowest_of_what_it_follows() {
    let mut prefs = Prefs::default();
    let mut kept = Kept::default();
    kept.hear(vec![superlight(level(72)), one("a", Device::Mouse, "A", Link::Radio, level(50)), cloud(level(38)), one("b", Device::Headset, "B", Link::Radio, level(44))], 1000, &prefs);
    let mut follow = |follow| {
        prefs.follow = follow;
        kept.level(&prefs)
    };
    assert_eq!([Follow::Lowest, Follow::Mouse, Follow::Headset].map(&mut follow), [Some(38), Some(50), Some(38)]);
}

#[test]
fn a_file_with_a_broken_device_keeps_the_others() {
    let folder = folder("broken");
    let file = folder.join("charge.json");
    let mut kept = Kept::default();
    kept.hear(vec![superlight(level(72)), cloud(level(38))], 1000, &Prefs::default());
    kept.save(&file).unwrap();
    assert_eq!(Kept::load(&file).devices.iter().map(|i| (i.id, i.name.clone(), i.via.clone(), i.known.last)).collect::<Vec<_>>(), kept.devices.iter().map(|i| (i.id, i.name.clone(), i.via.clone(), i.known.last)).collect::<Vec<_>>());
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    raw["devices"][0]["kind"] = "Keyboard".into();
    let twice = raw["devices"][1].clone();
    raw["devices"].as_array_mut().unwrap().push(twice);
    std::fs::write(&file, raw.to_string()).unwrap();
    let kept = Kept::load(&file);
    assert_eq!(kept.devices.len(), 2);
    assert_ne!(kept.devices[0].id, kept.devices[1].id, "each needs a number of its own");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn who_may_be_holding_it() {
    let program = |via: &str| {
        let mut item = Item::new(Device::Mouse, "", via, Default::default());
        item.known.now = Some(Reading::Busy);
        item.face("Mouse").line
    };
    assert_eq!(["046D:C54D/1", "03F0:098D", "1532:00C1", "bt/AABBCCDDEEFF", ""].map(program), ["By G HUB", "By NGENUITY", "By Synapse", "By another app", "By another app"]);
}

fn house() -> Kept {
    let mut kept = Kept::default();
    let found = vec![
        superlight(level(72)),
        one("046D:C548/2", Device::Mouse, "MX Master 3S", Link::Radio, level(30)),
        one("046D:C548/3", Device::Mouse, "M720", Link::Radio, Reading::Away),
        cloud(level(38)),
        one("bt/AC800A1B2C3D", Device::Headset, "WH-1000XM5", Link::Bluetooth, level(90)),
    ];
    // Once awake, or it isn't known what's behind that receiver.
    kept.hear(found.iter().cloned().map(|new| if new.reading == Reading::Away { Found { reading: level(50), ..new } } else { new }).collect(), 1000, &Prefs::default());
    kept.hear(found, 1300, &Prefs::default());
    kept
}

fn large(kept: &Kept) -> Vec<String> {
    kept.arranged(&Prefs::default()).0.iter().map(|item| item.name.clone()).collect()
}

#[test]
fn the_mouse_and_the_headphones_in_use_come_first() {
    let mut kept = house();
    let places = |all: &[&str]| all.iter().map(|place| place.to_string()).collect::<Vec<_>>();
    assert_eq!(large(&kept), ["G Pro X Superlight", "Cloud Alpha Wireless"]);
    // Of the two behind that receiver only one is awake.
    kept.in_use(Device::Mouse, &places(&["046D:C548"]));
    kept.in_use(Device::Headset, &places(&["bt/AC800A1B2C3D"]));
    assert_eq!(large(&kept), ["MX Master 3S", "WH-1000XM5"]);
    let rest: Vec<_> = kept.arranged(&Prefs::default()).1.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(rest, ["G Pro X Superlight", "M720", "Cloud Alpha Wireless"]);
    // The speakers, or something nobody knows: it stays as it was.
    kept.in_use(Device::Headset, &places(&["1234:5678"]));
    kept.in_use(Device::Mouse, &[]);
    assert_eq!(large(&kept), ["MX Master 3S", "WH-1000XM5"]);
    // Something of Sonar's comes first, and the real one after that.
    kept.in_use(Device::Headset, &places(&["1234:5678", "03F0:098D"]));
    assert_eq!(large(&kept)[1], "Cloud Alpha Wireless");
    // A cable has a number of its own, and with three of the same maker's nobody can say whose it is.
    kept.in_use(Device::Mouse, &places(&["046D:C094"]));
    assert_eq!(large(&kept)[0], "MX Master 3S");
    // It's still known the next time.
    let folder = folder("in-use");
    let file = folder.join("charge.json");
    kept.save(&file).unwrap();
    assert_eq!(large(&Kept::load(&file)), ["MX Master 3S", "Cloud Alpha Wireless"]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_headset_that_is_off_makes_room_for_one_that_is_on() {
    let mut kept = house();
    kept.in_use(Device::Headset, &["03F0:098D".into()]);
    kept.in_use(Device::Mouse, &["046D:C54D".into()]);
    // Windows goes on playing to its receiver. The mouse is only asleep.
    kept.hear(vec![superlight(Reading::Away), one("046D:C548/2", Device::Mouse, "MX Master 3S", Link::Radio, level(30)), cloud(Reading::Away), one("bt/AC800A1B2C3D", Device::Headset, "WH-1000XM5", Link::Bluetooth, level(90))], 1600, &Prefs::default());
    assert_eq!(large(&kept), ["G Pro X Superlight", "WH-1000XM5"]);
    // Gone altogether, and then hidden.
    kept.hear(vec![one("046D:C548/2", Device::Mouse, "MX Master 3S", Link::Radio, level(30)), one("bt/AC800A1B2C3D", Device::Headset, "WH-1000XM5", Link::Bluetooth, level(90))], 1900, &Prefs::default());
    assert_eq!((large(&kept), kept.arranged(&Prefs::default()).1.len()), (vec!["MX Master 3S".into(), "WH-1000XM5".into()], 0));
}

#[test]
fn with_only_mice_two_of_them_are_large() {
    let mut kept = Kept::default();
    let mice = |many: usize| (0..many).map(|at| one(&format!("1532:000{at}"), Device::Mouse, &format!("Mouse {at}"), Link::Radio, level(50))).collect::<Vec<_>>();
    kept.hear(mice(3), 1000, &Prefs::default());
    kept.in_use(Device::Mouse, &["1532:0002".into()]);
    assert_eq!(large(&kept), ["Mouse 2", "Mouse 0"]);
    assert_eq!(kept.arranged(&Prefs::default()).1.len(), 1);
    kept.hear(mice(1), 1300, &Prefs::default());
    assert_eq!(large(&kept), ["Mouse 0"]);
}

#[test]
fn a_bluetooth_address_is_one_device_whatever_it_is_called() {
    let usual = Prefs::default();
    let mouse = |name: &str, reading| one("bt/AABBCCDDEEFF", Device::Mouse, name, Link::Bluetooth, reading);
    let mut kept = Kept::default();
    // The mouse itself has another name for it than Windows, which speaks for it while it doesn't answer. Or someone gave it a new one.
    assert_eq!(kept.hear(vec![mouse("M720 Triathlon Multi-Device", level(14))], 1000, &usual).len(), 1);
    assert_eq!(kept.hear(vec![mouse("M720 Triathlon", level(14))], 1300, &usual), [], "the message was there already");
    assert_eq!((kept.devices.len(), kept.devices[0].name.as_str()), (1, "M720 Triathlon"));
}

#[test]
fn one_that_says_no_name_is_the_one_that_was_there_last() {
    let usual = Prefs::default();
    let mut kept = Kept::default();
    kept.hear(vec![superlight(level(40))], 1000, &usual);
    // A new mouse behind the same kind of receiver. After a restart it's asleep.
    kept.hear(vec![one("046D:C54D/1", Device::Mouse, "G Pro X Superlight 2", Link::Radio, level(90))], 90_000, &usual);
    kept.hear(vec![superlight(Reading::Away)], 90_300, &usual);
    assert_eq!(kept.words(&usual), "Mouse 90%");
}
