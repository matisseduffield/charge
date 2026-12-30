//! What the devices say, played back by something made up, and what's made of it.

use charge::{Device, Reading, headset, keep::{Item, Known, News, Kept, Number, Told}, line::Line, logitech::{self, Fault}, prefs::{Follow, Prefs, Style}, ring};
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
    let ask = |feature, says| logitech::battery(&mut Pretend::new(a_mouse(feature, says)), 1);
    assert_eq!(ask(0x1004, [72, 4, 0]), Ok(Reading::Level { percent: 72, charging: false }));
    assert_eq!(ask(0x1004, [72, 4, 1]), Ok(Reading::Level { percent: 72, charging: true }));
    assert_eq!(ask(0x1004, [0, 2, 0]), Ok(Reading::Level { percent: 20, charging: false }));
    assert_eq!(ask(0x1000, [55, 50, 0]), Ok(Reading::Level { percent: 55, charging: false }));
    assert_eq!(ask(0x1001, [0x0E, 0xE3, 0]), Ok(Reading::Level { percent: 50, charging: false }));
    assert_eq!(ask(0x1001, [0x0E, 0xE3, 0x80]), Ok(Reading::Filling));
    assert_eq!(ask(0x2201, [1, 2, 3]), Err(Fault::Unknown));
}

#[test]
fn a_sleeping_mouse_is_silent_not_broken() {
    // What the receiver on this PC really says while the mouse sleeps.
    let mut asleep = Pretend::new(|q: &[u8]| vec![vec![0x10, 1, 0x8F, q[2], q[3], 0x08, 0]]);
    assert_eq!(logitech::battery(&mut asleep, 1), Err(Fault::Silent));
    assert_eq!(asleep.asked, 1);
    // Nothing at all: it gets a second chance to wake up.
    let mut nothing = Pretend::new(|_: &[u8]| vec![]);
    assert_eq!(logitech::battery(&mut nothing, 1), Err(Fault::Silent));
    assert_eq!(nothing.asked, 2);
}

#[test]
fn voltage_becomes_a_sensible_percentage() {
    assert_eq!([4300, 4186, 3811, 3579, 3000].map(logitech::from_voltage), [100, 100, 50, 2, 0]);
    let all: Vec<u8> = (3400..4300).map(logitech::from_voltage).collect();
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

/// The two devices of the first versions.
fn both() -> Kept {
    let item = |id, kind, name, via| Item { id, ..Item::new(kind, name, via, Known::default()) };
    Kept { devices: vec![item(1, Device::Mouse, "G Pro X Superlight", "046D:C54D/1"), item(2, Device::Headset, "Cloud Alpha Wireless", "03F0:098D")], anchor: None }
}

fn level(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

#[test]
fn one_message_for_each_discharge() {
    let mut kept = both();
    let mut hear = |r| kept.devices[0].known.hear(r, 1000, &Prefs::default()).is_some();
    assert_eq!([16, 15, 14, 16, 15, 3].map(|p| hear(level(p))), [false, true, false, false, false, false]);
    assert!(!hear(Reading::Away));
    assert!(!hear(level(3)));
    assert!(!hear(Reading::Level { percent: 5, charging: true }));
    assert!(hear(level(12)));
    assert!(!hear(level(80)));
    assert!(hear(level(15)));
}

/// The file with the levels couldn't be opened at the start, and there was a message before it could.
#[test]
fn a_message_from_before_the_levels_were_read_does_not_come_twice() {
    let mut before = both();
    before.devices[0].known.hear(level(40), 1000, &Prefs::default());
    let mut meanwhile = both();
    assert!(meanwhile.devices[0].known.hear(level(14), 2000, &Prefs::default()).is_some());
    let mut kept = before.after(&meanwhile);
    assert_eq!(kept.devices[0].known.hear(level(14), 2300, &Prefs::default()), None);
}

#[test]
fn what_was_last_known_stays_in_sight() {
    let mut kept = both();
    kept.devices[1].known.hear(level(38), 1000, &Prefs::default());
    kept.devices[1].known.hear(Reading::Away, 1000, &Prefs::default());
    let face = kept.devices[1].face("Headset");
    assert_eq!((face.ring, face.number, face.line.as_str()), (None, Number::Word("Off"), "Headset"));
    kept.devices[1].known.hear(Reading::Filling, 1000, &Prefs::default());
    let face = kept.devices[1].face("Headset");
    assert_eq!((face.number, face.bolt, face.line.as_str()), (Number::None, true, "Charging"));
}

#[test]
fn the_icon_follows_the_lower_one_that_is_on() {
    let mut kept = both();
    assert_eq!(kept.level(&Prefs::default()), None);
    kept.devices[0].known.hear(level(72), 1000, &Prefs::default());
    kept.devices[1].known.hear(level(38), 1000, &Prefs::default());
    assert_eq!(kept.level(&Prefs::default()), Some(38));
    kept.devices[1].known.hear(Reading::Away, 1000, &Prefs::default());
    assert_eq!(kept.level(&Prefs::default()), Some(72));
    assert_eq!(kept.words(&Prefs::default()), "Mouse 72%\nHeadset off, last 38%");
    // Asleep, so the icon doesn't jump. A headset that's off doesn't count while there's a mouse.
    kept.devices[0].known.hear(Reading::Away, 1000, &Prefs::default());
    assert_eq!(kept.level(&Prefs::default()), Some(72));
    kept.devices[0].known.hear(Reading::Missing, 1000, &Prefs::default());
    assert_eq!(kept.level(&Prefs::default()), Some(38));
}

#[test]
fn it_is_all_still_there_next_time() {
    let folder = std::env::temp_dir().join(format!("charge-kept-{}", std::process::id()));
    let file = folder.join("charge.json");
    let mut kept = Kept { anchor: Some((10, 20)), ..both() };
    kept.devices[0].known.hear(level(12), 1000, &Prefs::default());
    kept.save(&file).unwrap();
    let mut again = Kept::load(&file);
    assert_eq!((again.devices[0].known.last, again.anchor), (Some(12), Some((10, 20))));
    // Warned about already, so a restart doesn't bring the message back.
    assert!(again.devices[0].known.hear(level(12), 1000, &Prefs::default()).is_none());
    // A later version's file, half of which means nothing here, and one that's broken.
    std::fs::write(&file, r#"{"mouse":{"last":{"left":5}},"headset":{"last":44,"new":1},"anchor":"top","more":[]}"#).unwrap();
    let later = Kept::load(&file);
    assert_eq!((later.devices.len(), later.devices[0].kind, later.devices[0].known.last, later.anchor), (1, Device::Headset, Some(44), None));
    std::fs::write(&file, "{").unwrap();
    assert_eq!(Kept::load(&file), Kept::default());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_tiny_ring_fills_clockwise_from_the_top() {
    let size = 32;
    let dots = ring::ring(size, Some(25), 0.05, 0.17, ring::USUAL);
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&dots[(y * size + x) * 4..][..4]).unwrap();
    let tone = |percent| ring::tone(percent, ring::USUAL);
    let edge = 4; // the middle of the line
    assert_eq!(at(size - 1 - edge, size / 2 - 5)[..3], tone(25));
    assert_eq!(at(size - 1 - edge, size / 2 - 5)[3], 255);
    assert!(at(edge, size / 2)[3] < 100, "the rest is only a hint");
    assert_eq!(at(size / 2, size / 2)[3], 0);
    assert_eq!([50, 49, 20, 19].map(tone), [tone(100), tone(38), tone(38), tone(1)]);
}

#[test]
fn a_sleeping_mouse_keeps_its_level() {
    let mut kept = both();
    kept.devices[0].known.hear(Reading::Away, 1000, &Prefs::default());
    let face = kept.devices[0].face("Mouse");
    assert_eq!((face.ring, face.number, face.line.as_str()), (None, Number::Word("Asleep"), "Mouse"));
    kept.devices[0].known.hear(level(74), 1000, &Prefs::default());
    kept.devices[0].known.hear(Reading::Away, 1300, &Prefs::default());
    let face = kept.devices[0].face("Mouse");
    assert_eq!((face.ring, face.number, face.awake, face.line.as_str()), (Some(74), Number::Percent(74), false, "Asleep"));
    let ago = |seconds: u64| kept.devices[0].known.more(Device::Mouse, 1000 + seconds).unwrap();
    assert_eq!([5, 300, 7300, 90_000, 200_000].map(ago), ["Just now", "5 min ago", "2 h ago", "1 day ago", "2 days ago"]);
}

#[test]
fn time_left_counts_only_time_in_use() {
    let mut kept = both();
    let headset = &mut kept.devices[1].known;
    let mut when = 1000;
    // An hour a day for four days, a point each: 1 point an hour, however long the nights are.
    for day in 0..4u8 {
        for _ in 0..13 {
            headset.hear(level(50 - day), when, &Prefs::default());
            when += 300;
        }
        headset.hear(Reading::Away, when, &Prefs::default());
        when += 23 * 3600;
        assert_eq!(headset.hours(), None);
    }
    headset.hear(level(46), when, &Prefs::default());
    assert_eq!(headset.hours(), Some(46));
    // Wavering up by one changes little; charging starts it over.
    headset.hear(level(47), when + 300, &Prefs::default());
    assert!(headset.hours().is_some());
    headset.hear(Reading::Level { percent: 60, charging: true }, when + 600, &Prefs::default());
    headset.hear(level(90), when + 900, &Prefs::default());
    assert_eq!((headset.hours(), headset.more(Device::Headset, when + 900)), (None, None));
}

#[test]
fn messages_follow_what_was_chosen() {
    let hear = |known: &mut Known, prefs: &Prefs, percent, charging| known.hear(Reading::Level { percent, charging }, 1000, prefs);
    let mut known = Known::default();
    let mut prefs = Prefs { low_at: 30, again: true, ..Default::default() };
    assert_eq!([31, 30, 29, 5, 4, 1].map(|p| hear(&mut known, &prefs, p, false)), [None, Some(News::Low), None, Some(News::Low), None, None]);
    // One that's nearly empty the first time it's heard gets one message, not two.
    let mut known = Known::default();
    assert_eq!([4, 3].map(|p| hear(&mut known, &prefs, p, false)), [Some(News::Low), None]);
    // Off, and on again before it was charged.
    let mut known = Known::default();
    prefs.low = false;
    assert_eq!(hear(&mut known, &prefs, 20, false), None);
    prefs.low = true;
    assert_eq!(hear(&mut known, &prefs, 20, false), Some(News::Low));
    // Full: once for each charge, and only for whoever wants it.
    assert_eq!(hear(&mut known, &prefs, 100, true), None);
    prefs.full = true;
    assert_eq!([(100, true), (99, true), (100, false), (100, true), (60, false), (97, true), (98, true)].map(|(p, c)| hear(&mut known, &prefs, p, c)), [Some(News::Full), None, None, None, None, None, Some(News::Full)]);
}

#[test]
fn the_icon_follows_what_was_chosen() {
    let mut kept = both();
    kept.devices[0].known.hear(level(72), 1000, &Prefs::default());
    kept.devices[1].known.hear(level(38), 1000, &Prefs::default());
    let mut prefs = Prefs::default();
    assert_eq!(kept.level(&prefs), Some(38));
    prefs.follow = Follow::Mouse;
    assert_eq!(kept.level(&prefs), Some(72));
    kept.flip(1, &mut prefs);
    assert_eq!((kept.level(&prefs), kept.words(&prefs).as_str()), (Some(38), "Headset 38%"));
    kept.flip(2, &mut prefs);
    assert_eq!((prefs.mouse, prefs.headset), (true, false));
    for style in Style::ALL {
        for size in [16, 20, 24, 32] {
            for percent in [None, Some(0), Some(1), Some(100)] {
                kept.devices[0].known.last = percent;
                let dots = ring::tray(size, &kept, &Prefs { style, ..Default::default() });
                assert_eq!(dots.len(), size * size * 4);
                assert!(dots.chunks_exact(4).any(|dot| dot[3] > 60), "{style:?} can't be seen at {percent:?}");
            }
        }
    }
}

#[test]
fn half_of_the_choices_are_better_than_none() {
    let folder = std::env::temp_dir().join(format!("charge-prefs-{}", std::process::id()));
    let file = folder.join("settings.json");
    assert_eq!(Prefs::load(&file), Prefs::default());
    let mine = Prefs { headset: false, every: 1, style: Style::Both, amber: 30, red: 10, sound: true, ..Default::default() };
    mine.save(&file).unwrap();
    assert_eq!(Prefs::load(&file), mine);
    std::fs::write(&file, r#"{"mouse":false,"headset":false,"every":0,"style":"Star","amber":"much","low_at":30,"new":1}"#).unwrap();
    assert_eq!(Prefs::load(&file), Prefs { mouse: false, low_at: 30, ..Default::default() });
    std::fs::write(&file, "{").unwrap();
    assert_eq!(Prefs::load(&file), Prefs::default());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_late_answer_is_not_taken_for_the_next_ones() {
    // It was slow to wake up, so both times it was asked for a feature it doesn't have get an answer, one right after the other.
    let mut first = true;
    let mut speak = a_mouse(0x1000, [55, 50, 0]);
    let mut slow = Pretend::new(move |q: &[u8]| {
        if std::mem::take(&mut first) {
            return vec![];
        }
        let ours = speak(q);
        if q[2] == 0 && [q[4], q[5]] == [0x10, 0x04] { [ours.clone(), ours].concat() } else { ours }
    });
    assert_eq!(logitech::battery(&mut slow, 1), Ok(Reading::Level { percent: 55, charging: false }));
}

#[test]
fn a_short_charge_starts_the_time_left_over() {
    let mut kept = both();
    let headset = &mut kept.devices[1].known;
    let mut when = 1000;
    let mut hour_at = |headset: &mut Known, percent| {
        for _ in 0..12 {
            headset.hear(level(percent), when, &Prefs::default());
            when += 300;
        }
    };
    for percent in (38..=50).rev() {
        hour_at(headset, percent);
    }
    assert!(headset.hours().is_some());
    // The headset doesn't say how far it is meanwhile. Afterwards it's a new discharge, however little went in.
    headset.hear(Reading::Filling, 50_000, &Prefs::default());
    headset.hear(level(40), 50_300, &Prefs::default());
    assert_eq!(headset.hours(), None);
}

/// Opens a file the way a virus scanner may, so that nobody else can touch it, and lets go of it after a moment.
fn hold(file: &std::path::Path) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(held);
    })
}

#[test]
fn a_file_that_cannot_be_understood_is_kept_beside_the_next() {
    let folder = std::env::temp_dir().join(format!("charge-bad-{}", std::process::id()));
    let (choices, bad) = (folder.join("settings.json"), folder.join("settings.bad"));
    std::fs::create_dir_all(&folder).unwrap();
    // Some editors put a mark in front.
    std::fs::write(&choices, "\u{feff}{\"low_at\": 30}").unwrap();
    assert_eq!(Prefs::load(&choices).low_at, 30);
    assert!(!bad.exists());
    std::fs::write(&choices, "{\"low_at\": 30").unwrap();
    assert_eq!(Prefs::load(&choices), Prefs::default());
    assert_eq!(std::fs::read(&bad).unwrap(), std::fs::read(&choices).unwrap());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn levels_that_were_read_late_still_count() {
    let mut old = Kept { anchor: Some((1, 2)), ..both() };
    old.devices[0].known.hear(level(14), 1000, &Prefs::default());
    old.devices[1].known.hear(level(80), 1000, &Prefs::default());
    let mut meanwhile = both();
    meanwhile.devices[0].known.hear(level(13), 2000, &Prefs::default());
    let mut now = old.after(&meanwhile);
    assert_eq!((now.devices[0].known.last, now.devices[1].known.last, now.anchor), (Some(13), Some(80), Some((1, 2))));
    assert_eq!(now.devices[0].known.hear(level(13), 2300, &Prefs::default()), None, "the message was there for this discharge");
}

#[test]
fn a_file_that_is_held_for_a_moment_is_waited_for() {
    let folder = std::env::temp_dir().join(format!("charge-held-{}", std::process::id()));
    let (levels, choices) = (folder.join("charge.json"), folder.join("settings.json"));
    let mut kept = both();
    kept.devices[0].known.last = Some(12);
    let mine = Prefs { low_at: 30, ..Default::default() };
    kept.save(&levels).unwrap();
    mine.save(&choices).unwrap();
    // Otherwise the next thing that's written would be the usual ones, over what was chosen.
    let held = hold(&choices);
    assert_eq!(Prefs::load(&choices), mine);
    held.join().unwrap();
    let held = hold(&levels);
    assert_eq!(Kept::load(&levels), kept);
    held.join().unwrap();
    kept.devices[0].known.last = Some(11);
    let held = hold(&levels);
    kept.save(&levels).unwrap();
    held.join().unwrap();
    assert_eq!(Kept::load(&levels), kept);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_icons_words_say_why_there_is_no_level() {
    let mut kept = both();
    assert!(kept.devices[0].known.hear(Reading::Away, 1000, &Prefs::default()).is_none());
    kept.devices[1].known.hear(level(38), 1000, &Prefs::default());
    kept.devices[1].known.hear(Reading::Missing, 1300, &Prefs::default());
    assert_eq!(kept.words(&Prefs::default()), "Mouse asleep\nHeadset unplugged, last 38%");
    kept.devices[0].known.hear(level(72), 1300, &Prefs::default());
    kept.devices[0].known.hear(Reading::Busy, 1600, &Prefs::default());
    assert_eq!(kept.words(&Prefs::default()), "Mouse in use, last 72%\nHeadset unplugged, last 38%");
}

#[test]
fn full_is_told_for_a_charge_whose_beginning_nobody_saw() {
    let mut known = Known::default();
    let prefs = Prefs { full: true, ..Default::default() };
    let mut hear = |percent, charging| known.hear(Reading::Level { percent, charging }, 1000, &prefs);
    assert_eq!([(100, true), (100, false), (40, true), (100, true)].map(|(p, c)| hear(p, c)), [Some(News::Full), None, None, Some(News::Full)]);
}

#[test]
fn a_mouse_that_only_gives_a_voltage_has_only_a_bolt_while_it_charges() {
    let charging = logitech::battery(&mut Pretend::new(a_mouse(0x1001, [0x10, 0x5A, 0x80])), 1).unwrap();
    let news = Known::default().hear(charging, 1000, &Prefs { full: true, ..Default::default() });
    assert_eq!((charging, news), (Reading::Filling, None));
}

#[test]
fn what_was_seen_is_only_written_when_it_has_changed() {
    use charge::seen::note;
    use std::{fs, time::UNIX_EPOCH};
    let file = std::env::temp_dir().join(format!("charge-seen-{}", std::process::id())).join("seen.txt");
    note(&file, "no mouse");
    assert_eq!(fs::read_to_string(&file).unwrap(), "no mouse");
    let long_ago = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options().write(true).open(&file).unwrap().set_modified(long_ago).unwrap();
    let written = || fs::metadata(&file).unwrap().modified().unwrap() != long_ago;
    note(&file, "no mouse");
    assert!(!written(), "it said so already");
    note(&file, "no headset");
    assert_eq!((written(), fs::read_to_string(&file).unwrap().as_str()), (true, "no headset"));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_mouse_that_says_nought_while_it_charges_is_not_empty() {
    // Its percentage only counts while it's in use. Then it's charging, slowly charging, full, or too warm to go on.
    let ask = |state| logitech::battery(&mut Pretend::new(a_mouse(0x1000, [0, 0, state])), 1);
    assert_eq!([1, 2, 4].map(ask), [Ok(Reading::Filling), Ok(Reading::Filling), Ok(Reading::Filling)]);
    assert_eq!([3, 6, 0].map(ask), [Ok(Reading::Level { percent: 100, charging: true }), Ok(Reading::On), Ok(level(0))]);
}

#[test]
fn a_mouse_that_is_busy_is_asked_again() {
    // It says so with an error of its own, such as while G HUB is talking to it.
    let busy = |q: &[u8]| long(&[0x11, 1, 0xFF, q[2], q[3], 0x08]);
    let (mut speak, mut asked) = (a_mouse(0x1004, [72, 4, 0]), 0);
    let mut once = Pretend::new(|q: &[u8]| {
        asked += 1;
        if asked == 2 { vec![busy(q)] } else { speak(q) }
    });
    assert_eq!(logitech::battery(&mut once, 1), Ok(level(72)));
    // Still busy: it's there, and didn't say.
    assert_eq!(logitech::battery(&mut Pretend::new(|q: &[u8]| vec![busy(q)]), 1), Err(Fault::Silent));
}

#[test]
fn a_message_that_had_to_wait_says_how_it_is_by_then() {
    let mut kept = Kept::default();
    kept.devices.push(Item { id: 7, ..Item::new(Device::Mouse, "", "", Known::default()) });
    let prefs = Prefs { full: true, ..Default::default() };
    let told = Told { id: 7, kind: Device::Mouse, label: "Mouse".into(), percent: 15, step: None, what: News::Low };
    let full = Told { percent: 100, what: News::Full, ..told.clone() };
    let mut after = |reading, told: &Told| {
        kept.devices[0].known.hear(reading, 1000, &prefs);
        kept.still(told, &prefs).map(|told| told.percent)
    };
    let cable = |percent| Reading::Level { percent, charging: true };
    assert_eq!([Reading::Level { percent: 15, charging: false }, Reading::Level { percent: 11, charging: false }, Reading::Level { percent: 90, charging: false }, cable(11), Reading::Filling].map(|now| after(now, &told)), [Some(15), Some(11), None, None, None]);
    assert_eq!([Reading::Away, Reading::Missing].map(|now| after(now, &told)), [Some(15); 2], "it's as it was");
    assert_eq!([cable(100), Reading::Level { percent: 100, charging: false }].map(|now| after(now, &full)), [Some(100), None]);
    let off = Prefs { low: false, full: false, ..Default::default() };
    assert_eq!([kept.still(&told, &off), kept.still(&full, &off)], [None, None], "nobody wants it any more");
}
