//! The popup without a window: frames are run by hand, and what's drawn is read back.

use super::*;
use super::{pictures::Paper, settings::{SETTINGS, Section}};
use charge::{sounds::Sound, Reading, keep::Kept, prefs::{Follow, Prefs, Style}};
use renew::Stage;
use eframe::egui::{Event as E, PointerButton, RawInput, Shape};

pub struct Screen {
    pub ctx: egui::Context,
    pub app: App,
    pub tell: mpsc::Sender<Event>,
    asked: mpsc::Receiver<crate::reader::Wake>,
    time: f64,
    texts: Vec<(String, Rect)>,
    /// Everything drawn, as one box.
    ink: Rect,
    pub delay: Duration,
    focused: bool,
    pub paper: Paper,
    /// The screen's dots to a point.
    scale: f32,
    /// How much of the screen the bar leaves for the settings.
    high: f32,
    pub folder: std::path::PathBuf,
}

impl Screen {
    pub fn with(mouse: Reading, headset: Reading) -> Self {
        Self::sized(mouse, headset, 1.0)
    }

    /// A mouse and a headset, as far as they're there.
    pub fn sized(mouse: Reading, headset: Reading, scale: f32) -> Self {
        Self::of(&[(Device::Mouse, "G Pro X Superlight", mouse), (Device::Headset, "Cloud Alpha Wireless", headset)], scale)
    }

    pub fn of(devices: &[(Device, &str, Reading)], scale: f32) -> Self {
        static MANY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!("charge-app-{}-{}", std::process::id(), MANY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let ctx = egui::Context::default();
        look::style(&ctx);
        ctx.enable_accesskit();
        ctx.options_mut(|o| o.warn_on_id_clash = true);
        let mut kept = Kept::default();
        kept.hear(devices.iter().zip(0..).filter(|(one, _)| one.2 != Reading::Missing).map(|(one, at)| found_one(at, *one)).collect(), reader::clock(), &Prefs::default());
        let file = folder.join("charge.json");
        let (reader, asked) = Reader::still(file, kept);
        let (tell, events) = mpsc::channel();
        let window = Window::of(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let mut screen = Self { ctx: ctx.clone(), app: App::with(ctx.clone(), window, reader, events), tell, asked, time: 0.0, texts: Vec::new(), ink: Rect::NOTHING, delay: Duration::MAX, focused: true, paper: Paper::default(), scale, high: f32::INFINITY, folder };
        screen.frame(Vec::new());
        screen
    }

    pub fn open(&mut self, menu: bool) {
        self.tell.send(Event::Opened { menu }).unwrap();
        self.frame(Vec::new());
        self.tell.send(Event::Shown).unwrap();
        self.wait(1.0);
    }

    pub fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            self.frame(Vec::new());
        }
    }

    pub fn frame(&mut self, events: Vec<E>) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size())), time: Some(self.time), events, focused: self.focused, ..Default::default() };
        let view = input.viewports.entry(input.viewport_id).or_default();
        (view.focused, view.native_pixels_per_point) = (Some(self.focused), Some(self.scale));
        self.app.take_events(&self.ctx.clone());
        let out = self.ctx.clone().run_ui(input, |ui| self.app.draw(ui));
        self.delay = out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX);
        (self.texts, self.ink) = (Vec::new(), Rect::NOTHING);
        fn read(shape: &Shape, texts: &mut Vec<(String, Rect)>, ink: &mut Rect) {
            match shape {
                Shape::Vec(all) => all.iter().for_each(|s| read(s, texts, ink)),
                Shape::Text(t) if t.galley.text().is_empty() => {}
                Shape::Text(t) => {
                    texts.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
                    *ink = ink.union(t.visual_bounding_rect());
                }
                Shape::Noop => {}
                other => *ink = ink.union(other.visual_bounding_rect()),
            }
        }
        for shape in &out.shapes {
            read(&shape.shape, &mut self.texts, &mut self.ink);
        }
        self.paper.take(out.textures_delta, out.shapes);
        assert!(!self.texts.iter().any(|(t, _)| t.contains('🔥')), "two things share an id");
    }

    pub fn size(&self) -> Vec2 {
        if self.app.settings.is_some() { SETTINGS.min(vec2(SETTINGS.x, self.high)) } else { self.app.whole() + vec2(0.0, self.app.extra()) }
    }

    pub fn settings(&mut self, section: Section) {
        self.open(false);
        self.app.open_settings(section);
        self.wait(1.0);
    }

    pub fn point(&mut self, words: &str) {
        self.frame(vec![E::PointerMoved(self.place(words))]);
        self.wait(0.5);
    }

    /// The last one that says so: a page is drawn after the sidebar.
    pub fn place(&self, words: &str) -> Pos2 {
        self.texts.iter().rfind(|(t, _)| t == words).unwrap_or_else(|| panic!("{words} isn't in {:?}", self.words())).1.center()
    }

    pub fn press(&mut self, words: &str) {
        self.click(self.place(words));
        self.wait(1.0);
    }

    pub fn prefs(&self) -> Prefs {
        self.app.reader.prefs.lock().unwrap().clone()
    }

    /// The button that the popup has if there's no icon on the bar.
    pub fn menu(&mut self) {
        self.click(self.menu_at());
        self.wait(1.0);
    }

    fn menu_at(&self) -> Pos2 {
        pos2(ROOM + WIDTH - 21.0, ROOM + 21.0)
    }

    pub fn escape(&mut self) {
        self.frame(vec![E::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        self.wait(0.5);
    }

    fn click(&mut self, at: Pos2) {
        for pressed in [true, false] {
            self.frame(vec![E::PointerMoved(at), E::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
    }

    pub fn words(&self) -> Vec<&str> {
        self.texts.iter().map(|(t, _)| t.as_str()).filter(|t| !t.is_empty()).collect()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// One that was just found.
pub fn found_one(at: usize, (kind, name, reading): (Device, &str, Reading)) -> charge::find::Found {
    let maker = match kind {
        Device::Mouse => "046D",
        Device::Headset => "03F0",
        Device::Controller => "045E",
    };
    charge::find::Found { via: format!("{maker}:{at}"), kind, name: name.into(), link: charge::find::Link::Radio, sure: true, reading }
}

pub fn level(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

#[test]
fn shows_what_the_design_shows() {
    let mut s = Screen::with(level(72), level(38));
    s.open(false);
    assert_eq!(s.words(), ["72%", "Mouse", "38%", "Headset"]);
    // Each column's words are centred under its ring.
    for (text, rect) in &s.texts {
        let middle = ROOM + WIDTH / 2.0 + if ["72%", "Mouse"].contains(&text.as_str()) { -69.5 } else { 69.5 };
        assert!((rect.center().x - middle).abs() < 1.0, "{text} is off by {}", rect.center().x - middle);
    }
}

#[test]
fn every_state_has_words_that_fit() {
    for (reading, line) in [(Reading::Away, "Asleep"), (Reading::Busy, "By G HUB"), (Reading::Filling, "Charging")] {
        let mut s = Screen::with(reading, Reading::Busy);
        s.open(false);
        assert!(s.words().contains(&line), "{reading:?}: {:?}", s.words());
        let sheet = Rect::from_min_size(Pos2::ZERO, window_size(Page::Rings)).shrink(ROOM + 8.0);
        for (text, rect) in &s.texts {
            assert!(sheet.contains_rect(*rect), "{text} sticks out");
        }
        let (left, right): (Vec<_>, Vec<_>) = s.texts.iter().partition(|(_, r)| r.center().x < sheet.center().x);
        for (a, b) in left.iter().flat_map(|a| right.iter().map(move |b| (a, b))) {
            assert!(!a.1.intersects(b.1), "{} runs into {}", a.0, b.0);
        }
    }
}

#[test]
fn without_any_it_says_so_and_looks_again() {
    let mut s = Screen::with(Reading::Missing, Reading::Missing);
    s.open(false);
    assert_eq!(s.words(), ["Mouse", "Not found", "Headset", "Not found", "Look again"]);
    assert!(s.delay > Duration::from_secs(3600), "it wants another frame in {:?}", s.delay);
    let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 8.0);
    assert!(s.texts.iter().all(|(_, rect)| sheet.contains_rect(*rect)));
    while s.asked.try_recv().is_ok() {}
    s.press("Look again");
    assert!(s.asked.try_recv().is_ok() && s.words().contains(&"Looking…"));
    // However long that takes, it can't be asked for twice.
    s.press("Looking…");
    assert!(s.asked.try_recv().is_err());
    s.app.reader.answered();
    std::thread::sleep(Duration::from_millis(700));
    s.wait(0.5);
    assert!(s.words().contains(&"Nothing found"), "{:?}", s.words());
    std::thread::sleep(Duration::from_millis(1800));
    s.wait(0.5);
    assert!(s.words().contains(&"Look again"), "{:?}", s.words());
    assert!(s.delay > Duration::from_secs(3600), "it wants another frame in {:?}", s.delay);
    // Plugged in, it's there at once, and the page is the usual one from then on, also when it's unplugged again.
    let hear = |s: &Screen, reading| {
        let found = if reading == Reading::Missing { Vec::new() } else { vec![found_one(0, (Device::Mouse, "MX Master 3S", reading))] };
        s.app.reader.kept.lock().unwrap().hear(found, reader::clock(), &Prefs::default());
    };
    hear(&s, level(72));
    s.wait(1.0);
    assert_eq!(s.words(), ["72%", "Mouse"]);
    assert!((s.place("Mouse").x - (ROOM + WIDTH / 2.0)).abs() < 1.0, "one alone is in the middle");
    assert_eq!(s.size(), window_size(Page::Rings));
    hear(&s, Reading::Missing);
    s.wait(1.0);
    assert_eq!(s.words(), ["Unplugged", "Mouse"]);
}

#[test]
fn nothing_moves_once_it_has_arrived() {
    let mut s = Screen::with(level(72), Reading::Level { percent: 38, charging: true });
    for menu in [false, true] {
        s.open(menu);
        assert!(s.delay > Duration::from_secs(3600), "it wants another frame in {:?}", s.delay);
    }
}

#[test]
fn opening_asks_the_devices_again_and_starts_from_empty() {
    let mut s = Screen::with(level(72), level(38));
    while s.asked.try_recv().is_ok() {}
    s.tell.send(Event::Opened { menu: false }).unwrap();
    s.frame(Vec::new());
    assert!(s.asked.try_recv().is_ok());
    assert!(s.app.unseen);
    s.tell.send(Event::Shown).unwrap();
    s.frame(Vec::new());
    assert!(!s.app.unseen);
}

/// Two that write the same file at once get in each other's way, so only the thread that asks the devices does.
#[test]
fn opening_somewhere_else_leaves_writing_it_down_to_the_reader() {
    let mut s = Screen::with(level(72), level(38));
    s.app.reader.kept.lock().unwrap().anchor = Some((-5, -5));
    while s.asked.try_recv().is_ok() {}
    s.open(false);
    assert_ne!(s.app.reader.kept.lock().unwrap().anchor, Some((-5, -5)));
    assert!(s.asked.try_recv().is_ok(), "it's woken up for it");
    assert!(!s.folder.join("charge.json").exists());
}

#[test]
fn the_menu_has_a_switch_and_a_way_out() {
    let mut s = Screen::with(level(72), level(38));
    s.open(true);
    assert_eq!(s.words(), ["Settings", "Start with Windows", "Quit Charge"]);
}

#[test]
fn escape_and_the_shadow_close_it() {
    let mut s = Screen::with(level(72), level(38));
    s.open(false);
    s.app.had_focus = true;
    s.frame(vec![E::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert!(!s.app.had_focus);
    s.open(false);
    let inside = Pos2::ZERO + window_size(Page::Rings) / 2.0;
    s.click(inside);
    assert!(s.app.had_focus, "a click inside closed it");
    s.frame(vec![E::PointerMoved(pos2(5.0, 5.0)), E::PointerButton { pos: pos2(5.0, 5.0), button: PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
    assert!(!s.app.had_focus);
}

#[test]
fn the_shadow_has_room() {
    let mut s = Screen::with(level(100), level(1));
    s.open(false);
    let window = Rect::from_min_size(Pos2::ZERO, window_size(Page::Rings));
    assert!(window.expand(1.0).contains_rect(s.ink), "{:?} is cut off by {window:?}", s.ink);
}

#[test]
fn pointing_at_a_ring_says_more() {
    let mut s = Screen::with(level(72), level(38));
    {
        // Three hours of use for four points.
        let mut kept = s.app.reader.kept.lock().unwrap();
        for i in 0..=36u64 {
            kept.devices[0].known.hear(level(80 - (i / 9) as u8), 1000 + i * 300, &Prefs::default());
        }
    }
    s.open(false);
    assert_eq!(s.words(), ["76%", "Mouse", "38%", "Headset"]);
    let mouse = pos2(ROOM + WIDTH / 2.0 - 69.5, ROOM + 60.0);
    s.frame(vec![E::PointerMoved(mouse)]);
    s.wait(0.5);
    assert_eq!(s.words(), ["76%", "About 57 h left", "38%", "Headset"]);
    assert!(s.delay > Duration::from_secs(3600));
    // Nothing is known about the headset yet, so it stays as it is.
    s.frame(vec![E::PointerMoved(mouse + vec2(139.0, 0.0))]);
    s.wait(0.5);
    assert_eq!(s.words(), ["76%", "Mouse", "38%", "Headset"]);
}

#[test]
fn settings_open_from_the_menu_and_close_again() {
    let mut s = Screen::with(level(72), level(38));
    s.open(true);
    s.press("Settings");
    assert!(s.app.settings.is_some() && s.words().contains(&"Cloud Alpha Wireless"), "{:?}", s.words());
    s.escape();
    assert!(s.app.settings.is_none());
    s.open(false);
    assert_eq!(s.words(), ["72%", "Mouse", "38%", "Headset"]);
}

#[test]
fn every_page_fits_and_comes_to_rest() {
    for scale in [1.0, 1.25, 1.5] {
        for section in [Section::Devices, Section::Icon, Section::Messages, Section::General, Section::About] {
            let mut s = Screen::sized(Reading::Level { percent: 100, charging: true }, Reading::Away, scale);
            s.settings(section);
            // How long ago it was asked changes once a minute. Nothing else wakes it.
            assert!(s.delay > Duration::from_secs(if section == Section::General { 0 } else { 3600 }), "{section:?} wants another frame in {:?}", s.delay);
            let room = Rect::from_min_size(Pos2::ZERO, SETTINGS).shrink(8.0);
            for (at, (text, rect)) in s.texts.iter().enumerate() {
                assert!(room.contains_rect(*rect), "{section:?}: {text} sticks out");
                for (other, theirs) in &s.texts[at + 1..] {
                    assert!(!rect.shrink(1.0).intersects(theirs.shrink(1.0)), "{section:?}: {text} runs into {other}");
                }
            }
        }
    }
}

#[test]
fn the_settings_fit_on_a_low_screen() {
    // 1366 x 768 at 125%, and 1920 x 1080 at 200%.
    for high in [566.0, 492.0] {
        for section in [Section::Devices, Section::Icon, Section::Messages, Section::General, Section::About] {
            let mut s = Screen::with(level(72), level(38));
            s.high = high;
            s.settings(section);
            // Quitting is in the menu of the icon.
            assert!(s.words().contains(&"About") && !s.words().contains(&"Quit"));
            if section == Section::General {
                s.press("Reset settings");
                s.press("Reset settings");
                assert!(s.words().contains(&"Every setting is reset"));
            }
            let room = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(8.0);
            for (text, rect) in &s.texts {
                assert!(room.contains_rect(*rect), "{section:?}, {high} high: {text} sticks out");
            }
        }
    }
}

#[test]
fn without_an_icon_the_popup_leads_everywhere() {
    let mut s = Screen::with(level(72), level(38));
    s.open(false);
    s.menu();
    assert!(!s.words().contains(&"Quit Charge"), "the icon has it");
    s.settings(Section::Icon);
    s.press("Number");
    s.press("On the taskbar");
    assert!(!s.prefs().icon && s.prefs().style == Style::Number);
    assert!(s.words().contains(&"Open Charge again to get back here") && !s.words().contains(&"Shows"));
    assert_eq!(Prefs::load(&s.folder.join("settings.json")), s.prefs());
    for bare in [false, true] {
        if bare {
            s.app.reader.kept.lock().unwrap().devices.clear();
        }
        // Starting it again opens the popup.
        s.escape();
        s.open(false);
        s.menu();
        assert!(s.words().contains(&"Quit Charge") && s.words().contains(&"Start with Windows"));
        s.press("Settings");
        assert!(s.app.settings.is_some());
        s.escape();
        s.settings(Section::Icon);
    }
    s.press("On the taskbar");
    assert!(s.prefs().icon);
    // Picking a look brings it back as well.
    s.press("On the taskbar");
    s.press("Ring");
    assert!(s.prefs().icon && s.prefs().style == Style::Ring);
}

#[test]
fn what_is_chosen_counts_and_is_kept() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::Icon);
    s.press("Headset");
    s.press("Battery");
    s.press("40%");
    s.press("Messages");
    s.press("20%");
    s.press("Low battery");
    let wanted = Prefs { follow: Follow::Headset, style: Style::Battery, amber: 40, low_at: 20, low: false, ..Default::default() };
    assert_eq!(s.prefs(), wanted);
    assert_eq!(Prefs::load(&s.folder.join("settings.json")), wanted);
    assert!(!s.words().contains(&"Tell me at") && !s.words().contains(&"Remind me again at 5%"));
    assert_eq!(reader::HEARD.get(), None, "nothing is heard until it's asked for");
    s.press("General");
    s.press("Sounds");
    assert_eq!(reader::HEARD.get(), Some(Sound::Full));
    let wanted = Prefs { sound: true, ..wanted };
    s.press("Reset settings");
    assert_eq!(reader::HEARD.get(), Some(Sound::Switch));
    s.escape();
    assert_eq!(s.prefs(), wanted, "it was only asked about");
    s.press("Reset settings");
    s.press("Reset settings");
    assert_eq!(s.prefs(), Prefs::default());
}

#[test]
fn one_of_the_two_always_stays() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::Devices);
    while s.asked.try_recv().is_ok() {}
    s.press("Show the headset");
    assert_eq!((s.prefs().mouse, s.prefs().headset), (true, false));
    assert!(s.asked.try_recv().is_ok(), "what's shown is asked right away");
    s.escape();
    s.open(false);
    assert_eq!(s.words(), ["72%", "Mouse"]);
    assert!((s.place("Mouse").x - (ROOM + WIDTH / 2.0)).abs() < 1.0);
    s.app.open_settings(Section::Devices);
    s.wait(1.0);
    s.press("Show the mouse");
    assert_eq!((s.prefs().mouse, s.prefs().headset), (false, true));
}

#[test]
fn the_time_left_can_always_be_there() {
    let mut s = Screen::with(level(72), level(38));
    for i in 0..=36u64 {
        s.app.reader.kept.lock().unwrap().devices[0].known.hear(level(80 - (i / 9) as u8), 1000 + i * 300, &Prefs::default());
    }
    s.settings(Section::Devices);
    s.press("Always show the time left");
    s.escape();
    s.open(false);
    // Nothing is known about the headset yet.
    assert_eq!(s.words(), ["76%", "About 57 h left", "38%", "Headset"]);
    s.frame(vec![E::PointerMoved(pos2(ROOM + WIDTH / 2.0 - 69.5, ROOM + 60.0))]);
    s.wait(0.5);
    assert_eq!(s.words()[1], "Mouse");
}

/// The rings fill one after the other, and the numbers count along.
#[test]
fn rings_fill_when_they_come_into_view() {
    let mut s = Screen::with(level(72), level(38));
    s.tell.send(Event::Opened { menu: false }).unwrap();
    s.frame(Vec::new());
    s.tell.send(Event::Shown).unwrap();
    let mut seen = Vec::new();
    for _ in 0..45 {
        s.frame(Vec::new());
        if s.words().len() < 4 {
            // It can't be seen yet.
            continue;
        }
        let number = |at: usize| s.words()[at].trim_end_matches('%').parse::<u8>().unwrap();
        seen.push((number(0), number(2)));
    }
    assert!(seen.is_sorted_by(|a, b| a.0 <= b.0 && a.1 <= b.1), "{seen:?}");
    assert!(seen[0].0 < 20 && seen[8].0 > seen[8].1 && seen.last() == Some(&(72, 38)), "{seen:?}");
    assert!(s.delay > Duration::from_secs(3600));
}

#[test]
fn a_popup_without_the_focus_goes_when_someone_clicks_beside_it() {
    let mut s = Screen::with(level(80), level(80));
    s.open(false);
    assert!(s.app.had_focus);
    s.tell.send(Event::Beside).unwrap();
    s.app.take_events(&s.ctx.clone());
    assert!(!s.app.had_focus, "it closed");
    // The settings are an ordinary window, and stay.
    s.settings(settings::Section::General);
    s.tell.send(Event::Beside).unwrap();
    s.wait(0.2);
    assert!(s.app.settings.is_some());
}

/// With Windows' animations off nothing else draws again, and the popup would stay open.
#[test]
fn focus_lost_right_after_opening_is_looked_at_again() {
    let mut s = Screen::with(level(80), level(80));
    s.open(false);
    s.app.opened = Instant::now();
    s.focused = false;
    for _ in 0..3 {
        s.frame(vec![E::WindowFocused(false)]);
    }
    assert!(s.app.had_focus && s.delay < Duration::from_millis(550), "{:?}", s.delay);
    s.app.opened -= Duration::from_secs(1);
    s.frame(Vec::new());
    assert!(!s.app.had_focus, "it closed");
}

/// A new version, as if it had been found.
pub fn found(s: &Screen, stage: Stage) {
    s.app.updates.pretend("9.8.7", &["Knows more mice", "Quicker to open"], stage);
}

#[test]
fn a_new_version_is_told_about_on_the_corner() {
    let mut s = opened();
    let (words, size) = (s.words().len(), s.size());
    found(&s, Stage::Found);
    s.wait(0.5);
    // Only the badge: the popup keeps its size and its words.
    assert_eq!((s.words().len(), s.size()), (words, size));
    assert!(s.delay > Duration::from_secs(3600), "it rests");
    // The half of it that's outside the popup counts as well, and doesn't close it.
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    s.click(sheet.right_top() + vec2(2.0, -2.0));
    s.wait(0.5);
    assert_eq!(s.words(), ["Charge 9.8.7", "Knows more mice", "Quicker to open", "Later", "Update"]);
    s.press("Update");
    assert_eq!(s.app.updates.stage(), Stage::Getting(0));
    for (stage, words) in [
        (Stage::Getting(62), &["Getting 9.8.7", "62%", "Stop"][..]),
        (Stage::Ready, &["Got 9.8.7", "Waits until it’s free", "Stop"]),
        (Stage::Starting, &["Starting 9.8.7", "One moment"]),
        (Stage::Trouble("It didn’t start. The old one is back".into()), &["Didn’t update", "It didn’t start. The old one is back", "Later", "Again"]),
        (Stage::Done, &["Charge is up to date", "This is the new version", "OK"]),
    ] {
        found(&s, stage.clone());
        s.wait(0.5);
        assert_eq!(s.words(), words);
        assert!(s.delay > Duration::from_secs(3600), "{stage:?} wants another frame");
        let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 7.0);
        assert!(s.texts.iter().all(|(_, rect)| sheet.contains_rect(*rect)), "{stage:?} sticks out");
    }
    // Once it's been read that it's up to date, that goes.
    s.press("OK");
    s.wait(0.5);
    assert_ne!(s.app.updates.stage(), Stage::Done);
    assert_eq!((s.app.page, s.size()), (Page::Rings, size));
}

/// The badge goes, and it can still be had from the menu and from the About page.
#[test]
fn later_leaves_it_one_press_away() {
    let mut s = opened();
    let size = s.size();
    found(&s, Stage::Found);
    s.wait(0.5);
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    s.click(sheet.right_top() + vec2(2.0, -2.0));
    s.wait(0.5);
    s.press("Later");
    s.wait(0.5);
    assert_eq!((s.app.updates.stage(), s.app.page, s.size()), (Stage::Quiet, Page::Rings, size));
    assert!(!s.app.updates.dot());
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    assert!(!notice::on_badge(&s.app.updates, sheet, sheet.right_top()));
    s.open(true);
    assert_eq!(s.words()[0], "Update to 9.8.7");
    s.press("Update to 9.8.7");
    s.wait(0.5);
    assert_eq!((s.app.updates.stage(), s.app.page), (Stage::Getting(0), Page::News));
    // Stopped, it's as left alone as before.
    s.press("Stop");
    found(&s, Stage::Quiet);
    s.wait(0.5);
    assert!(s.words().contains(&"Update") && s.words().contains(&"Later"));
    s.settings(Section::About);
    assert!(s.words().contains(&"Charge 9.8.7") && s.words().contains(&"Update"), "{:?}", s.words());
    // Escape goes back to the popup first.
    s.app.close();
    s.open(false);
    s.app.page = Page::News;
    s.wait(0.3);
    s.frame(vec![E::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert_eq!(s.app.page, Page::Rings);
}

fn opened() -> Screen {
    let mut s = Screen::with(level(72), level(38));
    s.open(false);
    s
}

#[test]
fn looking_for_versions_is_off_until_its_switched_on() {
    let mut s = Screen::with(level(72), level(38));
    assert!(!s.app.updates.on() && !s.folder.join("updates.json").exists());
    s.settings(Section::About);
    assert!(s.words().contains(&"Asks GitHub once a day when it’s on"));
    s.press("Tell me about new versions");
    assert!(s.app.updates.on() && std::fs::read_to_string(s.folder.join("updates.json")).unwrap().contains("\"on\": true"));
    found(&s, Stage::Found);
    s.wait(0.5);
    assert!(s.words().contains(&"Quicker to open") && !s.words().iter().any(|words| words.starts_with("New in")));
    // Switched off, what went wrong is forgotten as well.
    found(&s, Stage::Trouble("No internet".into()));
    s.wait(0.5);
    s.press("Tell me about new versions");
    assert!(!s.app.updates.on() && s.app.updates.stage() == Stage::Quiet);
    // Putting everything back switches it off too.
    s.press("Tell me about new versions");
    s.press("General");
    s.press("Reset settings");
    s.press("Reset settings");
    assert!(!s.app.updates.on());
}

/// Every time it opens until there's an answer, and never after.
#[test]
fn it_asks_once_how_someone_wants_new_versions() {
    const ASKS: &str = "Keep Charge up to date?";
    for (answer, on, auto) in [("Automatically", true, true), ("Just tell me", true, false), ("No", false, false)] {
        let mut s = Screen::with(level(72), level(38));
        s.open(false);
        let small = s.size();
        assert!(!s.words().contains(&ASKS));
        s.app.updates.pretend_new();
        for _ in 0..2 {
            s.app.close();
            s.open(false);
            assert_eq!(s.size() - small, vec2(0.0, 114.0));
            // The popup under it does what it always does.
            assert!(s.words().contains(&ASKS) && s.words().contains(&"72%"));
            assert!(!s.app.updates.on() && !s.folder.join("updates.json").exists(), "nothing goes online before that");
        }
        // Beside its buttons nothing happens, and the popup stays.
        s.press(ASKS);
        assert_eq!((s.app.page, s.app.updates.asks()), (Page::Rings, true));
        s.press(answer);
        assert_eq!((s.app.updates.on(), s.app.updates.auto()), (on, auto));
        assert!(!s.words().contains(&ASKS) && s.words().contains(&"72%"));
        s.app.close();
        s.open(false);
        assert!(!s.words().contains(&ASKS));
        assert_eq!(s.size(), small);
        s.settings(Section::About);
        s.press("Update automatically");
        assert_eq!((s.app.updates.on(), s.app.updates.auto()), (on, !auto));
    }
}

#[test]
fn a_look_that_didnt_get_through_isnt_looking_for_ever() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::About);
    s.press("Tell me about new versions");
    assert!(s.words().contains(&"Looking"));
    s.app.updates.pretend_failed();
    s.wait(0.1);
    let words = "Couldn’t reach GitHub. Tries again every hour";
    let (_, rect) = s.texts.iter().find(|(text, _)| text == words).unwrap_or_else(|| panic!("{:?}", s.words()));
    assert!(rect.width() < 290.0 && !s.words().contains(&"Looking"), "cut off at {}", rect.width());
}

/// The bar and Alt + F4 can ask for it, also when nothing is drawn.
#[test]
fn closing_a_window_leaves_charge_running() {
    let mut s = Screen::with(level(72), level(38));
    for settings in [false, true] {
        if settings {
            s.settings(Section::General);
        }
        let mut input = RawInput::default();
        input.viewports.entry(input.viewport_id).or_default().events.push(egui::ViewportEvent::Close);
        let out = s.ctx.clone().run_logic(&input, |ctx| s.app.asked_to_close(ctx));
        assert!(out.viewport_commands.values().flatten().any(|command| *command == egui::ViewportCommand::CancelClose), "all of Charge would end");
        assert!(s.app.settings.is_none());
    }
}

#[test]
fn a_reset_that_isnt_kept_says_so() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::General);
    // A folder of that name is in the way.
    std::fs::create_dir_all(s.folder.join("settings.json")).unwrap();
    s.press("Reset settings");
    s.press("Reset settings");
    let (words, bad, _) = s.app.toast.as_ref().unwrap();
    assert!(*bad && words.starts_with("Couldn’t save"), "{words}");
}

pub const HOUSE: [(Device, &str, Reading); 9] = [
    (Device::Mouse, "G Pro X Superlight", Reading::Level { percent: 72, charging: false }),
    (Device::Headset, "Cloud Alpha Wireless", Reading::Level { percent: 38, charging: false }),
    (Device::Mouse, "MX Master 3S", Reading::Level { percent: 15, charging: true }),
    (Device::Headset, "Someone’s very long headphones", Reading::Away),
    (Device::Mouse, "Viper V3 Pro", Reading::Away),
    (Device::Headset, "Arctis Nova Pro", Reading::Busy),
    (Device::Mouse, "Basilisk V3 Pro", Reading::Filling),
    (Device::Headset, "WH-1000XM5", Reading::Level { percent: 100, charging: false }),
    (Device::Mouse, "Maya X", Reading::Level { percent: 64, charging: false }),
];

#[test]
fn any_number_of_devices_fits() {
    for scale in [1.0, 1.25, 1.5] {
        for many in 1..=HOUSE.len() {
            for time_left in [false, true] {
                let mut s = Screen::of(&HOUSE[..many], scale);
                s.app.reader.choose(|prefs| prefs.time_left = time_left).unwrap();
                s.open(false);
                assert!(s.delay > Duration::from_secs(3600), "{many} want another frame in {:?}", s.delay);
                let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 6.0);
                for (at, (text, rect)) in s.texts.iter().enumerate() {
                    assert!(sheet.contains_rect(*rect), "{many}: {text} sticks out");
                    for (other, theirs) in &s.texts[at + 1..] {
                        assert!(!rect.shrink(0.5).intersects(theirs.shrink(0.5)), "{many}: {text} runs into {other}");
                    }
                }
                s.app.open_settings(Section::Devices);
                s.wait(1.0);
                let room = Rect::from_min_size(Pos2::ZERO, SETTINGS).shrink(8.0);
                for (at, (text, rect)) in s.texts.iter().enumerate() {
                    assert!(room.contains_rect(*rect), "{many} in the settings: {text} sticks out");
                    for (other, theirs) in &s.texts[at + 1..] {
                        assert!(!rect.shrink(1.0).intersects(theirs.shrink(1.0)), "{many} in the settings: {text} runs into {other}");
                    }
                }
            }
        }
    }
}

#[test]
fn several_are_told_apart_by_name() {
    let mut s = Screen::of(&HOUSE[..3], 1.0);
    s.open(false);
    // One of each is large, and the rest stands below. Only one of the three is a headset.
    assert_eq!(s.words(), ["72%", "G Pro X Superlight", "38%", "Headset", "15%", "MX Master 3S"]);
    s.app.open_settings(Section::Devices);
    s.wait(1.0);
    s.press("MX Master 3S");
    s.escape();
    s.open(false);
    assert_eq!(s.words(), ["72%", "Mouse", "38%", "Headset"]);
    assert!(s.app.reader.kept.lock().unwrap().skips("046D:2"), "it isn't asked either");
    // How a sleeping one is stands beside its name.
    let mut s = Screen::of(&HOUSE[..5], 1.0);
    s.app.reader.kept.lock().unwrap().devices[4].known.last = Some(50);
    s.open(false);
    assert!(s.words().contains(&"Viper V3 Pro") && s.words().contains(&"Asleep") && s.words().contains(&"50%"), "{:?}", s.words());
}

#[test]
fn those_in_use_are_the_large_ones() {
    let mut s = Screen::of(&HOUSE[..4], 1.0);
    s.app.reader.kept.lock().unwrap().devices[3].known.now = Some(level(90));
    s.open(false);
    let large = |s: &Screen| s.words().iter().filter(|word| !word.ends_with('%')).take(2).map(|word| word.to_string()).collect::<Vec<_>>();
    assert_eq!(large(&s), ["G Pro X Superlight", "Cloud Alpha Wireless"]);
    let size = s.size();
    // Another mouse goes to the icon, and Windows plays through the other headphones.
    let vias: Vec<String> = s.app.reader.kept.lock().unwrap().devices.iter().map(|item| item.via.clone()).collect();
    s.app.reader.kept.lock().unwrap().in_use(Device::Mouse, &vias[2..3]);
    s.app.reader.kept.lock().unwrap().in_use(Device::Headset, &vias[3..4]);
    s.wait(1.0);
    assert_eq!(large(&s), ["MX Master 3S", HOUSE[3].1]);
    assert!(s.size() == size && s.words().contains(&"Cloud Alpha Wireless") && s.delay > Duration::from_secs(3600));
}

/// A week that anyone might have had, up to these levels now.
pub fn lived(s: &Screen) {
    let now = reader::clock();
    let mut kept = s.app.reader.kept.lock().unwrap();
    for item in &mut kept.devices {
        let last = item.known.last.unwrap_or(50);
        // Days ago, and how full.
        let course: &[(f32, u8)] = match item.kind {
            Device::Mouse => &[(6.9, 41), (6.0, 34), (5.1, 28), (5.05, 100), (4.0, 93), (3.0, 87), (2.0, 82), (1.0, 77)],
            Device::Headset => &[(6.9, 64), (6.4, 55), (5.6, 37), (5.1, 22), (4.9, 100), (4.0, 88), (3.6, 80), (3.0, 71), (2.0, 58), (1.0, 47)],
            Device::Controller => &[(6.0, 35), (4.2, 35), (4.0, 15), (3.8, 100), (2.4, 100), (2.2, 85), (1.2, 85), (1.0, 65)],
        };
        item.known.week = Default::default();
        course.iter().for_each(|(ago, percent)| item.known.week.add(now - (ago * 86400.0) as u64, *percent));
        item.known.week.add(now, last);
    }
}

const DESK: [(Device, &str, Reading); 3] = [
    (Device::Mouse, "G Pro X Superlight", Reading::Level { percent: 72, charging: false }),
    (Device::Headset, "Cloud Alpha Wireless", Reading::Level { percent: 38, charging: false }),
    (Device::Controller, "DualSense", Reading::Level { percent: 65, charging: false }),
];

#[test]
fn a_controller_stands_below_the_rings() {
    let mut s = Screen::of(&DESK, 1.0);
    s.open(false);
    assert_eq!(s.words(), ["72%", "Mouse", "38%", "Headset", "65%", "Controller"]);
    for (reading, word) in [(Reading::Rough { step: charge::Step::Medium, charging: false }, "Medium"), (Reading::On, "On"), (Reading::Missing, "Off")] {
        s.app.reader.kept.lock().unwrap().devices[2].known.hear(reading, reader::clock(), &Prefs::default());
        s.wait(1.0);
        assert_eq!(s.words()[4..], [word, "Controller"]);
        assert!(s.delay > Duration::from_secs(3600));
    }
}

#[test]
fn pressing_one_shows_its_week() {
    for scale in [1.0, 1.5] {
        let mut s = Screen::of(&DESK, scale);
        lived(&s);
        s.open(false);
        for (name, percent) in [("Mouse", "72%"), ("Headset", "38%"), ("Controller", "65%")] {
            s.press(name);
            assert!(matches!(s.app.page, Page::Week(_)), "{name}");
            let words = s.words();
            assert!(words.contains(&name) && words.contains(&percent) && words.iter().filter(|word| word.len() == 1).count() == 7, "{words:?}");
            assert!(words.iter().any(|word| word.starts_with("Charged ")), "{words:?}");
            assert!(s.delay > Duration::from_secs(3600), "it wants another frame in {:?}", s.delay);
            let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 6.0);
            for (at, (text, rect)) in s.texts.iter().enumerate() {
                assert!(sheet.contains_rect(*rect), "{text} sticks out");
                assert!(s.texts[at + 1..].iter().all(|(_, other)| !rect.shrink(0.5).intersects(other.shrink(0.5))), "{text} runs into another");
            }
            // The arrow and Escape both go back, and only then does Escape close it.
            if name == "Mouse" {
                s.escape();
            } else {
                s.click(sheet.min + vec2(17.0, 21.0));
                s.wait(0.5);
            }
            assert!(s.app.page == Page::Rings && s.app.had_focus, "{name}");
        }
    }
}

/// One picture without anything in it already looks like a blink.
#[test]
fn a_week_never_begins_empty() {
    let mut s = Screen::of(&DESK, 1.0);
    lived(&s);
    s.open(false);
    s.click(s.place("Mouse"));
    for picture in 0..20 {
        let faint = s.paper.shapes.iter().filter_map(|one| if let Shape::Text(text) = &one.shape { Some(text.opacity_factor) } else { None }).fold(1.0, f32::min);
        assert!(faint >= 0.4 && s.words().contains(&"Mouse") && s.words().contains(&"72%"), "{picture}: {faint}, {:?}", s.words());
        s.frame(Vec::new());
    }
    assert!(matches!(s.app.page, Page::Week(_)));
}

#[test]
fn nothing_runs_through_the_words_of_an_empty_week() {
    let mut s = Screen::of(&[DESK[0], DESK[1], (Device::Controller, "Xbox Controller", Reading::Level { percent: 50, charging: false })], 1.0);
    {
        let mut kept = s.app.reader.kept.lock().unwrap();
        kept.devices[2].known = Default::default();
        kept.devices[2].known.now = Some(Reading::On);
    }
    s.open(false);
    s.press("Controller");
    let words = s.texts.iter().find(|(text, _)| text == "No level yet").unwrap().1;
    for one in &s.paper.shapes {
        if let Shape::LineSegment { points, .. } = &one.shape {
            assert!(!words.y_range().contains(points[0].y), "a line at {}", points[0].y);
        }
    }
}

#[test]
fn every_week_has_words_that_fit() {
    let now = reader::clock();
    let long = |days: u64| {
        // A name as long as they get, a slow battery, and a charge on whatever day has the longest name.
        let mut s = Screen::of(&[(Device::Controller, "Xbox Elite Controller Series 2", level(65)), (Device::Controller, "Xbox Controller", Reading::On)], 1.0);
        let mut kept = s.app.reader.kept.lock().unwrap();
        kept.devices[0].known.week = Default::default();
        [(days * 86400 + 600, 20), (days * 86400, 100), (0, 65)].into_iter().for_each(|(ago, percent)| kept.devices[0].known.week.add(now - ago, percent));
        kept.devices[0].known.hear(Reading::Missing, now, &Prefs::default());
        kept.devices[0].known.at = now - 59 * 86400;
        kept.devices[0].known.now = Some(Reading::Away);
        drop(kept);
        s.open(false);
        s
    };
    for days in 1..=6 {
        let mut s = long(days);
        for id in [1, 2] {
            s.app.show_week(id);
            s.wait(1.0);
            let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 6.0);
            for (at, (text, rect)) in s.texts.iter().enumerate() {
                assert!(sheet.contains_rect(*rect) && !text.contains('…'), "{text} sticks out");
                assert!(s.texts[at + 1..].iter().all(|(_, other)| !rect.shrink(0.5).intersects(other.shrink(0.5))), "{text} runs into another");
            }
        }
        assert!(s.words().contains(&"No level yet"));
    }
}

#[test]
fn a_week_of_something_that_is_gone_leads_back() {
    let mut s = Screen::of(&DESK, 1.0);
    s.open(false);
    s.press("Controller");
    s.app.reader.kept.lock().unwrap().devices.pop();
    s.wait(1.0);
    assert_eq!((s.app.page, s.words().len()), (Page::Rings, 4));
    // Opened again it always begins with the rings.
    s.press("Mouse");
    s.open(false);
    assert_eq!(s.app.page, Page::Rings);
}

/// It came at 30%, and that was too soon for someone.
#[test]
fn a_message_that_is_put_off_still_comes() {
    let mut s = Screen::with(level(72), level(38));
    let hear = |s: &Screen, percent| s.app.reader.kept.lock().unwrap().devices[0].known.hear(level(percent), reader::clock(), &s.prefs()).is_some();
    s.settings(Section::Messages);
    s.press("30%");
    assert_eq!([30, 27].map(|percent| hear(&s, percent)), [true, false]);
    s.press("20%");
    assert_eq!([26, 20, 21, 19].map(|percent| hear(&s, percent)), [false, true, false, false]);
}

/// The window itself is only there to be moved.
#[test]
fn the_first_tab_in_the_settings_goes_to_something() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::Devices);
    s.frame(vec![E::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    s.wait(0.3);
    let focus = s.ctx.memory(|memory| memory.focused());
    assert_eq!(focus, Some(Id::unique(("section", Section::Devices))));
}

#[test]
fn a_headset_that_charges_has_nothing_to_do_with_games() {
    let mut s = Screen::with(level(72), Reading::Filling);
    s.open(false);
    s.press("Charging");
    assert!(s.words().contains(&"No level yet") && s.words().contains(&"Learning how long it lasts"), "{:?}", s.words());
}

#[test]
fn a_long_name_leaves_room_for_how_it_is() {
    let mut all = HOUSE.to_vec();
    all[5] = (Device::Headset, "Arctis Nova Pro Wireless X", Reading::Busy);
    all[6] = (Device::Mouse, "Basilisk V3 Pro 35K Phantom", Reading::Filling);
    let mut s = Screen::of(&all, 1.0);
    s.settings(Section::Devices);
    for (at, (text, rect)) in s.texts.iter().enumerate() {
        assert!(s.texts[at + 1..].iter().all(|(_, other)| !rect.shrink(0.5).intersects(other.shrink(0.5))), "{text} runs into another");
    }
}

/// Someone pressed Tab, and then clicked beside it.
#[test]
fn it_opens_without_anything_chosen() {
    let mut s = opened();
    s.frame(vec![E::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert!(s.ctx.memory(|memory| memory.focused()).is_some());
    s.app.close();
    s.open(false);
    assert_eq!(s.ctx.memory(|memory| memory.focused()), None);
}

#[test]
fn trying_a_message_brings_the_card() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::Messages);
    s.press("Try it");
    let (about, says) = reader::SHOWN.take().unwrap();
    assert_eq!((about, says.as_str()), (format!("Low {}", u32::MAX), "Mouse at 15%. Time to charge it."));
}

#[test]
fn a_card_goes_when_its_pressed_and_only_then() {
    use charge::keep::{News, Told};
    let told = Told { id: 3, kind: Device::Headset, label: "Headset".into(), percent: 15, step: None, what: News::Low };
    let mut card = card::of(told, (50, 20));
    assert_eq!(card.says, "Headset at 15%. Time to charge it.");
    let sheet = Rect::from_min_size(pos2(ROOM, ROOM), card.size);
    let ctx = egui::Context::default();
    look::style(&ctx);
    let mut time = 0.0;
    let mut frame = |events: Vec<E>| {
        let mut gone = false;
        for (events, _) in [(events, ()), (Vec::new(), ())] {
            time += 0.1;
            let input = RawInput { screen_rect: Some(sheet.expand(ROOM)), time: Some(time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| gone |= (card.draw)(ui, sheet));
            out.textures_delta.clear();
        }
        gone
    };
    let click = |pos: Pos2, button| vec![E::PointerMoved(pos), E::PointerButton { pos, button, pressed: true, modifiers: Default::default() }, E::PointerButton { pos, button, pressed: false, modifiers: Default::default() }];
    assert!(!frame(Vec::new()) && !frame(vec![E::PointerMoved(sheet.center())]));
    assert!(!frame(click(sheet.min - vec2(10.0, 10.0), egui::PointerButton::Primary)), "beside it");
    for (at, button) in [(sheet.center(), egui::PointerButton::Primary), (sheet.center(), egui::PointerButton::Secondary), (sheet.right_center() - vec2(24.0, 0.0), egui::PointerButton::Primary)] {
        frame(vec![E::PointerMoved(at)]);
        assert!(frame(click(at, button)));
    }
}

#[test]
fn on_a_small_screen_the_settings_are_drawn_smaller() {
    let zoom = |room, scale| (settings::zoom(room, scale) * 100.0).round();
    assert_eq!([zoom((2560, 1400), 1.0), zoom((1366, 720), 1.5), zoom((1280, 672), 1.25), zoom((1280, 672), 1.5), zoom((1280, 672), 1.75), zoom((0, 0), 1.0)], [100.0, 98.0, 100.0, 91.0, 78.0, 50.0]);
}

#[test]
fn the_menu_can_be_had_while_the_settings_are_open() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::General);
    s.open(true);
    assert!(s.app.settings.is_none() && s.words().iter().any(|word| word.starts_with("Quit")));
    s.settings(Section::General);
    s.open(false);
    assert!(s.app.settings.is_some(), "a click on the icon only brings them forward");
}

#[test]
fn about_leads_to_the_site_the_source_and_someone_to_write_to() {
    let mut s = Screen::with(level(72), level(38));
    s.settings(Section::About);
    let new = &*format!("New in {VERSION}");
    for link in ["Website", "Source code", new, "Contact"] {
        s.press(link);
    }
    s.wait(0.5);
    // A PC without anything to write mail with still says where to.
    assert!(s.words().contains(&popup::links::CONTACT) && !s.words().contains(&"Contact"), "{:?}", s.words());
}

/// The log is written before a version goes out, and its first line has to fit into its row.
#[test]
fn the_log_starts_with_this_version() {
    let (version, line) = popup::links::newest(CHANGELOG).expect("CHANGELOG.md has no newest version");
    assert_eq!(version, VERSION, "CHANGELOG.md doesn't have this version yet");
    assert!(line.chars().count() <= 60 && !line.contains(['*', '`', '[', '#']), "{line}");
}
