//! The cable lifts a battery's voltage at once, and most devices take that for a level. What's shown goes up only as fast as a battery fills.

use charge::{
    Device, Reading, family,
    find::{Found, Link},
    keep::{Kept, News, Number},
    prefs::Prefs,
};

const MINUTE: u64 = 60;
const NOW: u64 = 1_798_596_000;

fn level(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

fn charging(percent: u8) -> Reading {
    Reading::Level { percent, charging: true }
}

fn one(via: &str, kind: Device, link: Link, reading: Reading) -> Found {
    Found { via: via.into(), kind, name: "It".into(), link, sure: true, reading }
}

/// A mouse behind its receiver, a headset that says whether it charges, and one that never does.
fn mouse(reading: Reading) -> Vec<Found> {
    vec![one("1532:00C1", Device::Mouse, Link::Radio, reading)]
}

fn headset(reading: Reading) -> Vec<Found> {
    vec![one("046D:0AB5", Device::Headset, Link::Radio, reading)]
}

fn arctis(reading: Reading) -> Vec<Found> {
    vec![one("1038:12AD", Device::Headset, Link::Radio, reading)]
}

/// The same mouse on its cable, with its receiver still there.
fn on_cable(cable: Reading, radio: Reading) -> Vec<Found> {
    vec![one("1532:00C0", Device::Mouse, Link::Cable, cable), one("1532:00C1", Device::Mouse, Link::Radio, radio)]
}

/// What's shown after each of these: how many minutes in, and what was found.
fn play(kept: &mut Kept, story: Vec<(u64, Vec<Found>)>) -> Vec<Option<u8>> {
    let shown = story.into_iter().map(|(minute, found)| {
        kept.hear(found, NOW + minute * MINUTE, &Prefs::default());
        assert_eq!(kept.devices.len(), 1);
        kept.devices[0].known.now.and_then(Reading::level).map(|(percent, _)| percent)
    });
    shown.collect()
}

fn shown(story: Vec<(u64, Vec<Found>)>) -> Vec<Option<u8>> {
    play(&mut Kept::default(), story)
}

/// As someone wrote it on 31 December 2026: 76%, on the cable 91%, and 87% after that.
#[test]
fn the_cable_does_not_fill_a_mouse_at_once() {
    let story = |plug: fn(u8) -> Vec<Found>| {
        shown(vec![(0, mouse(level(77))), (5, mouse(level(76))), (6, plug(91)), (11, plug(92)), (12, mouse(level(87))), (13, plug(91)), (15, mouse(level(86))), (25, mouse(level(80))), (36, mouse(level(79)))])
    };
    let wanted = [77, 76, 76, 81, 82, 82, 84, 80, 79].map(Some);
    assert_eq!(story(|p| mouse(charging(p))), wanted);
    assert_eq!(story(|p| on_cable(charging(p), Reading::Away)), wanted);
    // Its receiver still says something old, or it couldn't say whether it charges: it's on its cable all the same.
    assert_eq!(story(|p| on_cable(charging(p), level(76))), wanted);
    assert_eq!(story(|p| on_cable(level(p), Reading::Away)), wanted);
}

#[test]
fn it_still_gets_full_and_says_so_only_then() {
    let mut kept = Kept::default();
    let prefs = Prefs { full: true, ..Default::default() };
    kept.hear(mouse(level(76)), NOW, &prefs);
    let told: Vec<(u64, u8)> = (0..=60u64).flat_map(|minute| kept.hear(mouse(charging(100)), NOW + minute * MINUTE, &prefs).into_iter().map(move |told| (minute, told.percent, told.what))).map(|(minute, percent, what)| {
        assert_eq!(what, News::Full);
        (minute, percent)
    }).collect();
    assert_eq!(told, [(22, 98)]);
    assert_eq!(kept.devices[0].face("Mouse").number, Number::Percent(100));
}

/// Someone looks every second. It counts as much as looking once.
#[test]
fn looking_often_changes_nothing() {
    let mut kept = Kept::default();
    kept.hear(mouse(level(40)), NOW, &Prefs::default());
    for second in 0..=600 {
        kept.hear(mouse(charging(70)), NOW + second, &Prefs::default());
    }
    assert_eq!(kept.devices[0].known.last, Some(50));
}

/// It only knows its voltage, so there's no number while it charges. It must not come off the cable with one that's too high.
#[test]
fn a_headset_that_says_nothing_while_it_charges() {
    assert_eq!(shown(vec![(0, headset(level(40))), (5, headset(Reading::Filling)), (15, headset(Reading::Filling)), (16, headset(level(70))), (30, headset(level(52))), (40, headset(level(52)))]), [Some(40), None, None, Some(51), Some(51), Some(52)]);
}

#[test]
fn a_headset_that_never_says_it_charges() {
    assert_eq!(shown(vec![(0, arctis(level(40))), (5, arctis(level(55))), (10, arctis(level(56))), (15, arctis(level(44))), (20, arctis(level(43)))]), [40, 40, 45, 44, 43].map(Some));
    // Wavering is no charging.
    assert_eq!(shown(vec![(0, arctis(level(40))), (5, arctis(level(42))), (10, arctis(level(41)))]), [40, 42, 41].map(Some));
}

/// What happened while nobody looked is believed.
#[test]
fn a_charge_that_nobody_saw_counts_at_once() {
    let night = 10 * 60;
    // The PC was asleep, or off.
    assert_eq!(shown(vec![(0, mouse(level(20))), (night, mouse(charging(100)))]), [Some(20), Some(100)]);
    let mut kept = Kept::default();
    play(&mut kept, vec![(0, mouse(level(20)))]);
    kept.devices[0].known.now = None;
    assert_eq!(play(&mut kept, vec![(night, mouse(charging(100)))]), [Some(100)]);
    // Charged while it was off, and still on the cable.
    let mut story = vec![(0, headset(level(20)))];
    story.extend((1..=24).map(|check| (check * 5, headset(Reading::Away))));
    story.push((125, headset(charging(100))));
    assert_eq!(shown(story).last(), Some(&Some(100)));
    // Another battery was put in, or it was charged elsewhere.
    assert_eq!(shown(vec![(0, mouse(level(5))), (5, mouse(level(95)))]), [Some(5), Some(95)]);
    // Nothing is known from before.
    assert_eq!(shown(vec![(0, mouse(charging(91)))]), [Some(91)]);
}

/// A mouse that slept for an hour wasn't charged meanwhile.
#[test]
fn a_mouse_asleep_does_not_jump_either() {
    let mut story = vec![(0, mouse(level(76)))];
    story.extend((1..=12).map(|check| (check * 5, mouse(Reading::Away))));
    story.push((61, mouse(charging(91))));
    assert_eq!(shown(story).last(), Some(&Some(76)));
}

#[test]
fn a_level_that_falls_is_believed() {
    assert_eq!(shown(vec![(0, mouse(level(76))), (5, mouse(charging(70))), (10, mouse(level(69)))]), [76, 70, 69].map(Some));
}

/// A jump isn't a charge in the week either.
#[test]
fn a_moment_on_the_cable_is_no_charge() {
    let mut kept = Kept::default();
    play(&mut kept, vec![(0, mouse(level(76))), (5, mouse(charging(91))), (6, mouse(level(87))), (40, mouse(level(76)))]);
    assert_eq!(kept.devices[0].known.week.charged(), None);
}

#[test]
fn those_that_hide_it_are_on_the_lists() {
    let all: Vec<String> = family::every().flat_map(|family| family.products.iter().map(|product| format!("{:04X}:{:04X}", family.maker, product.0))).filter(|via| family::hides_charging(via)).collect();
    assert_eq!(all.len(), 19, "{all:?}");
}

/// A new version may start at any time, also right after the cable is out.
#[test]
fn starting_again_does_not_let_it_jump() {
    let folder = std::env::temp_dir().join(format!("charge-cable-{}", std::process::id()));
    let file = folder.join("charge.json");
    let mut kept = Kept::default();
    let story = [(0, level(76), 76), (5, charging(91), 76), (7, charging(91), 78), (8, level(87), 79), (9, level(87), 79), (30, level(80), 80)];
    for (minute, reading, wanted) in story {
        assert_eq!(play(&mut kept, vec![(minute, mouse(reading))]), [Some(wanted)]);
        kept.save(&file).unwrap();
        kept = Kept::load(&file);
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_clock_that_was_wrong_does_not_hold_it_down() {
    let mut kept = Kept::default();
    play(&mut kept, vec![(9000, mouse(level(40))), (9001, mouse(charging(60))), (9002, mouse(level(55)))]);
    assert_eq!(play(&mut kept, vec![(0, mouse(level(55))), (30, mouse(level(54)))]), [55, 54].map(Some));
}
