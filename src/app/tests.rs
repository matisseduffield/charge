//! The popup without a window: frames are run by hand, and what's drawn is read back.

use super::*;
use charge::{Reading, keep::Kept};
use eframe::egui::{Event as E, PointerButton, RawInput, Shape};

struct Screen {
    ctx: egui::Context,
    app: App,
    tell: mpsc::Sender<Event>,
    asked: mpsc::Receiver<()>,
    time: f64,
    texts: Vec<(String, Rect)>,
    /// Everything drawn, as one box.
    ink: Rect,
    delay: Duration,
}

impl Screen {
    fn with(mouse: Reading, headset: Reading) -> Self {
        let ctx = egui::Context::default();
        look::style(&ctx);
        ctx.enable_accesskit();
        ctx.options_mut(|o| o.warn_on_id_clash = true);
        let mut kept = Kept::default();
        kept.mouse.hear(mouse, reader::clock());
        kept.headset.hear(headset, reader::clock());
        let file = std::env::temp_dir().join(format!("charge-app-{}-{:?}.json", std::process::id(), std::thread::current().id()));
        let (reader, asked) = Reader::still(file, kept);
        let (tell, events) = mpsc::channel();
        let window = Window::of(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let mut screen = Self { ctx, app: App::with(window, reader, events), tell, asked, time: 0.0, texts: Vec::new(), ink: Rect::NOTHING, delay: Duration::MAX };
        screen.frame(Vec::new());
        screen
    }

    fn open(&mut self, menu: bool) {
        self.tell.send(Event::Opened { menu }).unwrap();
        self.frame(Vec::new());
        self.tell.send(Event::Shown).unwrap();
        self.wait(1.0);
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            self.frame(Vec::new());
        }
    }

    fn frame(&mut self, events: Vec<E>) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window_size(self.app.page))), time: Some(self.time), events, focused: true, ..Default::default() };
        input.viewports.entry(input.viewport_id).or_default().focused = Some(true);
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
        out.drop_without_applying_deltas();
        assert!(!self.texts.iter().any(|(t, _)| t.contains('🔥')), "two things share an id");
    }

    fn click(&mut self, at: Pos2) {
        for pressed in [true, false] {
            self.frame(vec![E::PointerMoved(at), E::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
    }

    fn words(&self) -> Vec<&str> {
        self.texts.iter().map(|(t, _)| t.as_str()).filter(|t| !t.is_empty()).collect()
    }
}

fn level(percent: u8) -> Reading {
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
    for (reading, line) in [(Reading::Away, "Asleep"), (Reading::Busy, "In use by G HUB"), (Reading::Missing, "Not plugged in"), (Reading::Filling, "Charging")] {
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

#[test]
fn the_menu_has_a_switch_and_a_way_out() {
    let mut s = Screen::with(level(72), level(38));
    s.open(true);
    assert_eq!(s.words(), ["Start with Windows", "Quit Charge"]);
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
            kept.mouse.hear(level(80 - (i / 9) as u8), 1000 + i * 300);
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
