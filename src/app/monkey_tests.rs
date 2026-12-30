//! Someone who presses anything, in any order, while devices come, go and say anything. Nothing may fall over, what's written down has to
//! be what's shown, and everything has to come to rest again. `MONKEYS=500 cargo test monkey -- --nocapture` for a long one.

use super::tests::{Screen, found_one};
use super::*;
use charge::{Reading, Step};
use eframe::egui::Event as E;
use settings::Section;

/// Small, and the same for the same start.
struct Dice(u64);

impl Dice {
    fn of(start: u64) -> Self {
        Self(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn roll(&mut self, below: usize) -> usize {
        (self.0 ^= self.0 << 13, self.0 ^= self.0 >> 7, self.0 ^= self.0 << 17);
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % below.max(1)
    }

    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.roll(of.len())]
    }
}

/// Says what was done if it ends badly.
struct Diary(u64, Vec<String>);

impl Drop for Diary {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("start {}: {}", self.0, self.1.join(" | "));
        }
    }
}

fn button(at: Pos2, pressed: bool) -> E {
    E::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

fn press(screen: &mut Screen, at: Pos2) {
    screen.frame(vec![E::PointerMoved(at)]);
    screen.frame(vec![E::PointerMoved(at), button(at, true)]);
    screen.frame(vec![button(at, false)]);
}

const DEVICES: [(Device, &str); 6] = [(Device::Mouse, "G Pro X Superlight"), (Device::Mouse, "Viper V3 Pro"), (Device::Headset, "Cloud Alpha Wireless"), (Device::Headset, ""), (Device::Controller, "Xbox Controller"), (Device::Controller, "A very long name that goes on and on and on, 夜")];

/// What a check may find: anything, one after the other further on in time.
fn check(screen: &mut Screen, dice: &mut Dice, clock: &mut u64) -> String {
    *clock += *dice.one(&[20, 300, 3600, 90_000, 40 * 86_400]);
    let mut found = Vec::new();
    for (at, (kind, name)) in DEVICES.into_iter().enumerate() {
        let percent = dice.roll(101) as u8;
        let charging = dice.roll(3) == 0;
        let reading = match dice.roll(9) {
            0..=3 => Reading::Level { percent, charging },
            4 => Reading::Rough { step: *dice.one(&[Step::Empty, Step::Low, Step::Medium, Step::Full]), charging },
            5 => *dice.one(&[Reading::Filling, Reading::On, Reading::Busy]),
            6 => Reading::Away,
            _ => continue,
        };
        found.push(found_one(at, (kind, name, reading)));
    }
    let prefs = screen.prefs();
    let mut kept = screen.app.reader.kept.lock().unwrap();
    let news = kept.hear(found, *clock, &prefs);
    for told in &news {
        assert!(!told.label.is_empty() && told.percent <= 100);
        assert!(if told.what == charge::keep::News::Low { prefs.low } else { prefs.full }, "nobody asked for that");
        assert!(kept.still(told, &prefs).is_some(), "it's so right now: {told:?}");
    }
    format!("a check with {news:?}")
}

/// One of many things someone may do.
fn act(screen: &mut Screen, dice: &mut Dice, clock: &mut u64) -> String {
    let size = screen.size();
    let anywhere = pos2(dice.roll(size.x as usize) as f32, dice.roll(size.y as usize) as f32);
    let texts: Vec<String> = screen.words().iter().map(|word| word.to_string()).collect();
    match dice.roll(20) {
        0..=8 if !texts.is_empty() => {
            let word = dice.one(&texts);
            press(screen, screen.place(word));
            format!("press {word:?}")
        }
        0..=10 => {
            press(screen, anywhere);
            format!("press {anywhere:?}")
        }
        11 => {
            screen.frame(vec![E::PointerMoved(anywhere)]);
            format!("point {anywhere:?}")
        }
        12..=13 => {
            let key = *dice.one(&[Key::Tab, Key::Tab, Key::Enter, Key::Space, Key::Escape, Key::ArrowDown, Key::ArrowUp, Key::ArrowLeft, Key::ArrowRight]);
            for pressed in [true, false] {
                screen.frame(vec![E::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }]);
            }
            format!("key {key:?}")
        }
        14 => {
            let menu = dice.roll(3) == 0;
            screen.tell.send(Event::Opened { menu }).unwrap();
            screen.frame(Vec::new());
            screen.tell.send(Event::Shown).unwrap();
            format!("open, menu {menu}")
        }
        15 => {
            screen.tell.send(*dice.one(&[Event::Beside, Event::Closed, Event::Locked, Event::Due, Event::Middle])).unwrap();
            "an event".into()
        }
        16..=17 => {
            let section = *dice.one(&[Section::Devices, Section::Icon, Section::Messages, Section::General, Section::About]);
            screen.app.open_settings(section);
            "the settings".into()
        }
        _ => check(screen, dice, clock),
    }
}

fn run(start: u64, long: usize) {
    let mut dice = Dice::of(start);
    let mut diary = Diary(start, Vec::new());
    let few: Vec<_> = DEVICES[..dice.roll(DEVICES.len() + 1)].iter().map(|(kind, name)| (*kind, *name, tests::level(50))).collect();
    let mut screen = Screen::of(&few, *dice.one(&[1.0, 1.25, 1.5, 2.0]));
    let mut clock = reader::clock();
    screen.open(false);
    for _ in 0..long {
        let did = act(&mut screen, &mut dice, &mut clock);
        diary.1.push(did);
        screen.wait(dice.roll(20) as f32 / 60.0);
        let prefs = screen.prefs();
        let kept = screen.app.reader.kept.lock().unwrap();
        let last = diary.1.last();
        let mut ids: Vec<u32> = kept.devices.iter().map(|item| item.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), kept.devices.len(), "two devices are one after {last:?}");
        assert!(prefs.mouse || prefs.headset || prefs.controller, "nothing is shown any more after {last:?}");
        assert!(prefs.red < prefs.amber, "red comes before amber after {last:?}");
        assert!(ring::tray(32, &kept, &prefs).len() == 32 * 32 * 4 && !kept.words(&prefs).is_empty());
    }
    screen.frame(vec![E::PointerGone]);
    // The words at the bottom of the settings go by themselves, and looking for devices comes to its end.
    screen.app.reader.answered();
    std::thread::sleep(Duration::from_millis(700));
    screen.app.toast = None;
    screen.wait(3.0);
    if screen.delay < Duration::from_secs(1) {
        diary.1.push(format!("shows {:?}, again because of {:?}", screen.words(), screen.ctx.repaint_causes()));
        panic!("it never rests");
    }
    let file = screen.folder.join("settings.json");
    if file.exists() {
        assert_eq!(Prefs::load(&file), screen.prefs(), "what's written down is what's shown");
    }
    let kept = screen.app.reader.kept.lock().unwrap().clone();
    kept.save(&screen.app.reader.file).unwrap();
    assert_eq!(Kept::load(&screen.app.reader.file).devices.len(), kept.devices.len());
}

#[test]
fn a_monkey_breaks_nothing() {
    let many = std::env::var("MONKEYS").ok().and_then(|n| n.parse().ok()).unwrap_or(8u64);
    let first = std::env::var("MONKEY").ok().and_then(|n| n.parse().ok()).unwrap_or(1u64);
    let next = std::sync::atomic::AtomicU64::new(first);
    let fell = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|all| {
        for _ in 0..4 {
            all.spawn(|| {
                loop {
                    let start = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if start >= first + many {
                        return;
                    }
                    if std::panic::catch_unwind(|| run(start, 80)).is_err() {
                        fell.lock().unwrap().push(start);
                    }
                }
            });
        }
    });
    let fell = fell.into_inner().unwrap();
    assert!(fell.is_empty(), "these fell, try each with MONKEY=<start> MONKEYS=1: {fell:?}");
}

/// Any place in it, somewhere deep.
fn spoil(value: &mut serde_json::Value, dice: &mut Dice) {
    use serde_json::{Value, json};
    let deeper = dice.roll(5) > 0;
    match value {
        Value::Array(all) if deeper && !all.is_empty() => {
            let at = dice.roll(all.len());
            spoil(&mut all[at], dice);
        }
        Value::Object(all) if deeper && !all.is_empty() => {
            let at = dice.roll(all.len());
            spoil(all.values_mut().nth(at).unwrap(), dice);
        }
        _ => *value = dice.one(&[json!(null), json!(-1), json!(1e300), json!(65535), json!(255), json!(101), json!(0), json!(1), json!("x"), json!(""), json!([]), json!({}), json!(true), json!([1, 2]), json!("Mouse"), json!(u32::MAX), json!(u64::MAX), json!(i64::MIN), json!("\u{0}/..\\:*")]).clone(),
    }
}

/// Someone wrote in the files, or half of one is from another version.
#[test]
fn files_with_nonsense_in_them_never_stop_it() {
    let whole = Screen::of(&tests::HOUSE[..4], 1.0);
    tests::lived(&whole);
    let folder = std::env::temp_dir().join(format!("charge-nonsense-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (levels, choices) = (folder.join("charge.json"), folder.join("settings.json"));
    whole.app.reader.kept.lock().unwrap().save(&levels).unwrap();
    Prefs { sound: true, ..Default::default() }.save(&choices).unwrap();
    let read = |file: &std::path::Path| serde_json::from_slice::<serde_json::Value>(&std::fs::read(file).unwrap()).unwrap();
    let (kept, prefs) = (read(&levels), read(&choices));
    let many = std::env::var("MONKEYS").ok().and_then(|n| n.parse().ok()).unwrap_or(12u64);
    for start in 1..=many {
        let dice = &mut Dice::of(start);
        let (mut kept, mut prefs) = (kept.clone(), prefs.clone());
        for _ in 0..=dice.roll(4) {
            spoil(&mut kept, dice);
            spoil(&mut prefs, dice);
        }
        let mut diary = Diary(start, vec![format!("{kept}"), format!("{prefs}")]);
        std::fs::write(&levels, kept.to_string()).unwrap();
        std::fs::write(&choices, prefs.to_string()).unwrap();
        let mut screen = Screen::of(&[], 1.0);
        *screen.app.reader.kept.lock().unwrap() = Kept::load(&levels);
        *screen.app.reader.prefs.lock().unwrap() = Prefs::load(&choices);
        let mut clock = reader::clock();
        for _ in 0..12 {
            screen.open(false);
            let did = act(&mut screen, dice, &mut clock);
            diary.1.push(did);
            diary.1.push(check(&mut screen, dice, &mut clock));
            for section in [Section::Devices, Section::Icon, Section::Messages, Section::General] {
                screen.app.open_settings(section);
                screen.wait(0.1);
            }
            screen.app.close();
        }
        let ids: Vec<u32> = screen.app.reader.kept.lock().unwrap().devices.iter().map(|item| item.id).collect();
        for id in ids {
            screen.open(false);
            screen.app.show_week(id);
            screen.wait(0.1);
        }
        let now = screen.app.reader.kept.lock().unwrap().clone();
        now.save(&levels).unwrap();
        assert_eq!(Kept::load(&levels).devices.len(), now.devices.len());
    }
    std::fs::remove_dir_all(folder).unwrap();
}
