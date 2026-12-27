//! What the devices say, played back by something made up, and what's made of it.

use charge::{Device, Reading, headset, keep::{Kept, Number}, line::Line, mouse::{self, Fault}, ring};
use std::{collections::VecDeque, time::Duration};

/// Answers each question through a function; other programs' traffic comes first.
struct Pretend<F: FnMut(&[u8]) -> Vec<Vec<u8>>> {
    answer: F,
    waiting: VecDeque<Vec<u8>>,
    asked: usize,
}

impl<F: FnMut(&[u8]) -> Vec<Vec<u8>>> Pretend<F> {
    fn new(answer: F) -> Self {
        Self { answer, waiting: VecDeque::new(), asked: 0 }
    }
}

impl<F: FnMut(&[u8]) -> Vec<Vec<u8>>> Line for Pretend<F> {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.asked += 1;
        self.waiting.extend((self.answer)(bytes));
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
        Ok(self.waiting.pop_front())
    }
}

fn long(start: &[u8]) -> Vec<u8> {
    let mut all = start.to_vec();
    all.resize(20, 0);
    all
}

/// A mouse with one battery feature, kept at place 6.
fn a_mouse(feature: u16, says: [u8; 3]) -> impl FnMut(&[u8]) -> Vec<Vec<u8>> {
    move |q| {
        assert_eq!((q.len(), q[0], q[1]), (20, 0x11, 1));
        // First something meant for G HUB: the same question under another id, with another answer.
        let theirs = long(&[0x11, 1, q[2], q[3] & 0xF0 | 0x01, 99, 99, 99]);
        let ours = if q[2] == 0 {
            let at = if [q[4], q[5]] == feature.to_be_bytes() { 6 } else { 0 };
            long(&[0x11, 1, 0, q[3], at])
        } else {
            assert_eq!(q[2], 6);
            assert_eq!(q[3] >> 4, u8::from(feature == 0x1004), "the wrong function");
            long(&[0x11, 1, 6, q[3], says[0], says[1], says[2]])
        };
        vec![theirs, ours]
    }
}

#[test]
fn a_mouse_of_each_kind_is_understood() {
    let ask = |feature, says| mouse::battery(&mut Pretend::new(a_mouse(feature, says)), 1);
    assert_eq!(ask(0x1004, [72, 4, 0]), Ok(Reading::Level { percent: 72, charging: false }));
    assert_eq!(ask(0x1004, [72, 4, 1]), Ok(Reading::Level { percent: 72, charging: true }));
    assert_eq!(ask(0x1004, [0, 2, 0]), Ok(Reading::Level { percent: 20, charging: false }));
    assert_eq!(ask(0x1000, [55, 50, 0]), Ok(Reading::Level { percent: 55, charging: false }));
    assert_eq!(ask(0x1001, [0x0F, 0x01, 0]), Ok(Reading::Level { percent: 50, charging: false }));
    assert_eq!(ask(0x1001, [0x0F, 0x01, 0x80]), Ok(Reading::Filling));
    assert_eq!(ask(0x2201, [1, 2, 3]), Err(Fault::Unknown));
}

#[test]
fn a_sleeping_mouse_is_silent_not_broken() {
    // What the receiver on this PC really says while the mouse sleeps.
    let mut asleep = Pretend::new(|q: &[u8]| vec![vec![0x10, 1, 0x8F, q[2], q[3], 0x08, 0]]);
    assert_eq!(mouse::battery(&mut asleep, 1), Err(Fault::Silent));
    assert_eq!(asleep.asked, 1);
    // Nothing at all: it gets a second chance to wake up.
    let mut nothing = Pretend::new(|_: &[u8]| vec![]);
    assert_eq!(mouse::battery(&mut nothing, 1), Err(Fault::Silent));
    assert_eq!(nothing.asked, 2);
}

#[test]
fn voltage_becomes_a_sensible_percentage() {
    assert_eq!([4300, 4200, 3841, 3742, 3614, 3499, 3000].map(mouse::from_voltage), [100, 100, 50, 23, 5, 0, 0]);
    let all: Vec<u8> = (3400..4300).map(mouse::from_voltage).collect();
    assert!(all.is_sorted());
}

#[test]
fn the_headset_is_understood() {
    let ask = |connected, charging, level| {
        let mut line = Pretend::new(move |q: &[u8]| {
            assert_eq!((q.len(), &q[..2]), (31, &[0x21, 0xBB][..]));
            let value = match q[2] {
                0x03 => connected,
                0x0C => charging,
                0x0B => level,
                other => panic!("asked for {other:02X}"),
            };
            vec![long(&[0x21, 0xBB, 0x55, 7]), long(&[0x21, 0xBB, q[2], value])]
        });
        headset::battery(&mut line).unwrap()
    };
    assert_eq!(ask(2, 0, 38), Reading::Level { percent: 38, charging: false });
    assert_eq!(ask(2, 1, 0), Reading::Filling);
    assert_eq!(ask(1, 0, 38), Reading::Away);
    assert_eq!(ask(2, 0, 200), Reading::Away);
    assert_eq!(headset::battery(&mut Pretend::new(|_: &[u8]| vec![])).unwrap(), Reading::Away);
}

fn level(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

#[test]
fn one_message_for_each_discharge() {
    let mut kept = Kept::default();
    let mut hear = |r| kept.mouse.hear(r, 1000);
    assert_eq!([16, 15, 14, 16, 15, 3].map(|p| hear(level(p))), [false, true, false, false, false, false]);
    assert!(!hear(Reading::Away));
    assert!(!hear(level(3)));
    assert!(!hear(Reading::Level { percent: 5, charging: true }));
    assert!(hear(level(12)));
    assert!(!hear(level(80)));
    assert!(hear(level(15)));
}

#[test]
fn what_was_last_known_stays_in_sight() {
    let mut kept = Kept::default();
    kept.headset.hear(level(38), 1000);
    kept.headset.hear(Reading::Away, 1000);
    let face = kept.headset.face(Device::Headset);
    assert_eq!((face.ring, face.number, face.line.as_str()), (None, Number::Dash, "Last 38%"));
    kept.headset.hear(Reading::Filling, 1000);
    let face = kept.headset.face(Device::Headset);
    assert_eq!((face.number, face.bolt, face.line.as_str()), (Number::None, true, "Charging"));
}

#[test]
fn the_icon_follows_the_lower_one_that_is_on() {
    let mut kept = Kept::default();
    assert_eq!(kept.lowest(), None);
    kept.mouse.hear(level(72), 1000);
    kept.headset.hear(level(38), 1000);
    assert_eq!(kept.lowest(), Some(38));
    kept.headset.hear(Reading::Away, 1000);
    assert_eq!(kept.lowest(), Some(72));
    assert_eq!(kept.words(), "Mouse 72%\nHeadset off, last 38%");
    // Asleep, so the icon doesn't jump. A headset that's off doesn't count while there's a mouse.
    kept.mouse.hear(Reading::Away, 1000);
    assert_eq!(kept.lowest(), Some(72));
    kept.mouse.hear(Reading::Missing, 1000);
    assert_eq!(kept.lowest(), Some(38));
}

#[test]
fn it_is_all_still_there_next_time() {
    let folder = std::env::temp_dir().join(format!("charge-kept-{}", std::process::id()));
    let file = folder.join("charge.json");
    let mut kept = Kept { anchor: Some((10, 20)), ..Default::default() };
    kept.mouse.hear(level(12), 1000);
    kept.save(&file).unwrap();
    let mut again = Kept::load(&file);
    assert_eq!((again.mouse.last, again.anchor), (Some(12), Some((10, 20))));
    // Warned about already, so a restart doesn't bring the message back.
    assert!(!again.mouse.hear(level(12), 1000));
    // A later version's file, half of which means nothing here, and one that's broken.
    std::fs::write(&file, r#"{"mouse":{"last":{"left":5}},"headset":{"last":44,"new":1},"anchor":"top","more":[]}"#).unwrap();
    let later = Kept::load(&file);
    assert_eq!((later.mouse.last, later.headset.last, later.anchor), (None, Some(44), None));
    std::fs::write(&file, "{").unwrap();
    assert_eq!(Kept::load(&file), Kept::default());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_tiny_ring_fills_clockwise_from_the_top() {
    let size = 32;
    let dots = ring::tray(size, Some(25));
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&dots[(y * size + x) * 4..][..4]).unwrap();
    let edge = 4; // the middle of the line
    assert_eq!(at(size - 1 - edge, size / 2 - 5)[..3], ring::tone(25));
    assert_eq!(at(size - 1 - edge, size / 2 - 5)[3], 255);
    assert!(at(edge, size / 2)[3] < 100, "the rest is only a hint");
    assert_eq!(at(size / 2, size / 2)[3], 0);
    assert_eq!([50, 49, 20, 19].map(ring::tone), [ring::tone(100), ring::tone(38), ring::tone(38), ring::tone(1)]);
}

#[test]
fn a_sleeping_mouse_keeps_its_level() {
    let mut kept = Kept::default();
    kept.mouse.hear(Reading::Away, 1000);
    let face = kept.mouse.face(Device::Mouse);
    assert_eq!((face.ring, face.number, face.line.as_str()), (None, Number::Dash, "Asleep"));
    kept.mouse.hear(level(74), 1000);
    kept.mouse.hear(Reading::Away, 1300);
    let face = kept.mouse.face(Device::Mouse);
    assert_eq!((face.ring, face.number, face.awake, face.line.as_str()), (Some(74), Number::Percent(74), false, "Asleep"));
    let ago = |seconds: u64| kept.mouse.more(1000 + seconds).unwrap();
    assert_eq!([5, 300, 7300, 90_000, 200_000].map(ago), ["Just now", "5 min ago", "2 h ago", "1 day ago", "2 days ago"]);
}

#[test]
fn time_left_counts_only_time_in_use() {
    let mut kept = Kept::default();
    let headset = &mut kept.headset;
    let mut when = 1000;
    // An hour a day for four days, a point each: 1 point an hour, however long the nights are.
    for day in 0..4u8 {
        for _ in 0..13 {
            headset.hear(level(50 - day), when);
            when += 300;
        }
        headset.hear(Reading::Away, when);
        when += 23 * 3600;
        assert_eq!(headset.hours(), None);
    }
    headset.hear(level(46), when);
    assert_eq!(headset.hours(), Some(46));
    // Wavering up by one changes little; charging starts it over.
    headset.hear(level(47), when + 300);
    assert!(headset.hours().is_some());
    headset.hear(Reading::Level { percent: 60, charging: true }, when + 600);
    headset.hear(level(90), when + 900);
    assert_eq!((headset.hours(), headset.more(when + 900)), (None, None));
}
