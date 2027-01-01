//! The popup: a ring for each device, or the small menu behind the other mouse button. The settings are in `settings`.

use crate::reader::{self, Reader};
use charge::{Device, NAME, icons::Icon, keep::{Face, Kept, Number}, prefs::Prefs, ring};
use eframe::egui::{self, Align2, Color32, Id, Key, Painter, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};
use popup::{
    look::{self, BLUE, GREEN, QUIET, ROOM, TEXT, WIDTH, bold, medium, white},
    motion, notice, paint,
    platform::{self, Event, Window},
};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

pub mod card;
mod empty;
mod panes;
mod parts;
mod settings;
mod week;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod monkey_tests;
#[cfg(test)]
mod tests;

const MARGIN: f32 = 8.0;
const ROW: f32 = 44.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What each version brought. The newest is on the About page.
const CHANGELOG: &str = include_str!("../CHANGELOG.md");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Rings,
    Menu,
    /// The last days of the one with this number.
    Week(u32),
    /// What the new version brings.
    News,
}

/// With the room for its shadow.
pub fn window_size(page: Page) -> Vec2 {
    let height = match page {
        Page::Rings => 164.0,
        Page::Menu => 2.0 * MARGIN + 3.0 * ROW,
        Page::Week(_) => week::HIGH,
        Page::News => notice::PAGE,
    };
    vec2(WIDTH, height) + Vec2::splat(2.0 * ROOM)
}

pub struct App {
    ctx: egui::Context,
    window: Window,
    reader: Reader,
    events: mpsc::Receiver<Event>,
    page: Page,
    along: bool,
    problem: bool,
    /// Drawn, but nobody has seen it yet: everything's still at its start.
    unseen: bool,
    /// Started with Windows, and not opened since.
    waiting: bool,
    opened: Instant,
    had_focus: bool,
    size: Vec2,
    settings: Option<settings::Settings>,
    /// A few words at the bottom of the settings, whether they're bad news, and since when.
    toast: Option<(String, bool, Instant)>,
    updates: renew::Updates,
    /// When someone last had it look for devices, while there are none.
    looked: Option<Instant>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, quietly: bool) -> Self {
        look::style(&cc.egui_ctx);
        let window = Window::of(cc);
        let waker = cc.egui_ctx.clone();
        let reader = Reader::start(platform::data_folder().join("charge.json"), move || waker.request_repaint());
        // Whoever has never had any would see the empty page first, and then something else in its place.
        if !quietly && reader.kept.lock().unwrap().devices.is_empty() {
            let since = Instant::now();
            while reader.is_looking() && since.elapsed() < Duration::from_millis(400) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        popup::ending::at_last(reader.last_word());
        platform::set_anchor(reader.kept.lock().unwrap().anchor);
        let (tell, events) = mpsc::channel();
        let waker = cc.egui_ctx.clone();
        platform::start_shell(window, move |event| {
            let _ = tell.send(event);
            waker.request_repaint();
        });
        let mut app = Self::with(cc.egui_ctx.clone(), window, reader, events);
        app.updates = notice::begin(&cc.egui_ctx, NAME, VERSION, &["charge.json", "settings.json"]);
        if quietly {
            app.waiting = true;
            window.hide_once_drawn();
        } else {
            // Nothing opened it, so nothing will say that it can be seen either.
            app.asks_again();
            motion::settle(false);
            app.unseen = false;
            motion::begin(&cc.egui_ctx, opening());
            // Windows may have given the focus to nobody.
            platform::watch();
            motion::begin(&cc.egui_ctx, filling());
        }
        app
    }

    fn with(ctx: egui::Context, window: Window, reader: Reader, events: mpsc::Receiver<Event>) -> Self {
        let updates = notice::asleep(NAME, VERSION, reader.file.parent().unwrap_or(&reader.file));
        Self { ctx, window, updates, reader, events, page: Page::Rings, along: false, problem: false, unseen: true, waiting: false, opened: Instant::now(), had_focus: false, size: Vec2::ZERO, settings: None, toast: None, looked: None }
    }

    /// Whether the card that asks about new versions is there this time.
    fn asks_again(&self) {
        notice::opened(&self.ctx, &self.updates, (!cfg!(test)).then(platform::room));
    }

    /// How much higher the window is for it.
    fn extra(&self) -> f32 {
        if self.page == Page::Rings { notice::extra(&self.ctx, self.whole().y - 2.0 * ROOM) } else { 0.0 }
    }

    fn take_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Opened { menu } => {
                    motion::settle(false);
                    // The menu was asked for while they were open.
                    if menu && self.settings.take().is_some() {
                        (self.toast, self.size) = (None, Vec2::ZERO);
                    }
                    self.page = if menu { Page::Menu } else { Page::Rings };
                    // Whatever the keyboard was on the last time.
                    if let Some(id) = ctx.memory(|memory| memory.focused()).filter(|_| self.settings.is_none()) {
                        ctx.memory_mut(|memory| memory.surrender_focus(id));
                    }
                    (self.waiting, self.unseen, self.problem) = (false, true, false);
                    (self.opened, self.had_focus, self.looked) = (Instant::now(), false, None);
                    if menu {
                        self.along = platform::starts_with_windows();
                    }
                    // Written down along with the levels.
                    self.reader.kept.lock().unwrap().anchor = platform::anchor();
                    self.reader.ask_again();
                    self.asks_again();
                }
                Event::Shown => {
                    self.unseen = false;
                    motion::begin(ctx, opening());
                    motion::begin(ctx, filling());
                }
                Event::Beside if self.settings.is_some() => {}
                Event::Beside => self.close(),
                Event::Closed => {
                    self.had_focus = false;
                    self.updates.seen();
                }
                Event::Middle | Event::Locked | Event::Due => {}
            }
        }
    }

    /// The bar and Alt + F4 can ask any window to close. That's for the window: Charge goes on.
    fn asked_to_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close();
        }
    }

    /// With the strip that says there's a new version, if there is one.
    fn whole(&self) -> Vec2 {
        if self.page == Page::Rings {
            let prefs = self.reader.prefs.lock().unwrap().clone();
            let (large, lines) = shown(&self.reader.kept.lock().unwrap(), &prefs);
            return vec2(WIDTH, if large.is_empty() { empty::HIGH } else { high(lines.len()) }) + Vec2::splat(2.0 * ROOM);
        }
        window_size(self.page) + vec2(0.0, if self.page == Page::Menu && notice::offer(&self.updates).is_some() { ROW } else { 0.0 })
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        notice::drawn(&ctx);
        // On a small screen the settings are drawn a little smaller, so that all of them fit.
        let zoom = if self.settings.is_some() { settings::zoom(if cfg!(test) { (i32::MAX, i32::MAX) } else { platform::free_room() }, ctx.pixels_per_point() / ctx.zoom_factor()) } else { 1.0 };
        if (zoom - ctx.zoom_factor()).abs() > 0.001 {
            ctx.set_zoom_factor(zoom);
        }
        if self.settings.is_some() {
            self.draw_settings(ui);
            if self.settings.is_some() {
                let size = (settings::SETTINGS * ctx.pixels_per_point()).round();
                self.window.centre((size.x as i32, size.y as i32));
            }
            return;
        }
        let extra = self.extra();
        let all = Rect::from_min_size(Pos2::ZERO, self.whole() + vec2(0.0, extra)).shrink(ROOM);
        let sheet = notice::beside(&ctx, all, extra);
        let asks = notice::card_at(&ctx, all);
        let (focused, escape, beside) = ctx.input(|i| {
            let beside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !sheet.contains(at) && !(self.page == Page::Rings && (notice::on_badge(&self.updates, sheet, at) || asks.is_some_and(|card| card.contains(at)))));
            (i.viewport().focused == Some(true), i.key_pressed(Key::Escape), beside)
        });
        // Clicking anywhere else closes it, on the shadow too.
        let left = !focused && self.had_focus && self.opened.elapsed() > Duration::from_millis(250);
        if focused && !self.had_focus {
            self.had_focus = true;
            platform::has_focus();
        }
        let back = escape && matches!(self.page, Page::News | Page::Week(_));
        if back {
            self.page = Page::Rings;
        }
        if escape && !back || beside || left {
            self.close();
        } else if !focused && self.had_focus {
            // Too soon to tell: opening it can move the focus about. Nothing else would make it look again.
            ctx.request_repaint_after(Duration::from_millis(260).saturating_sub(self.opened.elapsed()));
        }
        // How far along opening it is, from 0 to 1.
        let open = if self.unseen {
            0.0
        } else {
            motion::run(&ctx, opening(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH))
        };
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            // It comes up a little from the bar.
            let up = vec2(0.0, motion::near(ui.ctx(), 8.0 * (1.0 - open)));
            let (sheet, all) = (sheet.translate(up), all.translate(up));
            ui.multiply_opacity(open);
            look::sheet(ui.painter(), sheet);
            let before = self.page;
            match self.page {
                Page::Rings if self.is_bare() => {
                    self.empty(ui, sheet);
                    if notice::badge(ui, sheet, &self.updates) {
                        self.page = Page::News;
                    }
                }
                Page::Rings => {
                    self.rings(ui, sheet, !self.unseen);
                    if notice::badge(ui, sheet, &self.updates) {
                        self.page = Page::News;
                    }
                }
                Page::Menu => self.menu(ui, sheet),
                Page::Week(id) => self.week(ui, sheet, id),
                Page::News => {
                    let logo = settings::logo(ui.ctx());
                    if !notice::page(ui, sheet, &self.updates, NAME, |painter, at, big| settings::picture(painter, at, big, &logo, 1.0)) {
                        self.page = Page::Rings;
                    }
                }
            }
            if before == Page::Rings && self.page == Page::Rings {
                let logo = settings::logo(ui.ctx());
                if let Some(answer) = notice::ask(ui, all, NAME, |painter, at, big| settings::picture(painter, at, big, &logo, 1.0)) {
                    self.updates.answer(answer);
                }
            }
            // What the icon's menu has must be somewhere without an icon as well.
            if before == Page::Rings && self.page == Page::Rings && !self.reader.prefs.lock().unwrap().icon {
                let less = if notice::offer(&self.updates).is_some() { 14.0 } else { 0.0 };
                if parts::icon_button(ui, sheet.right_top() + vec2(-21.0 - less, 21.0), 26.0, Icon::Sliders, "Menu").clicked() {
                    self.along = platform::starts_with_windows();
                    self.page = Page::Menu;
                }
            }
        });
        if self.settings.is_some() {
            // It becomes another window from the next frame on.
            return;
        }
        let size = ((self.whole() + vec2(0.0, self.extra())) * ctx.pixels_per_point()).round();
        if size != self.size {
            self.size = size;
            ctx.request_repaint();
        }
        if !self.waiting {
            self.window.place(Some((size.x as i32, size.y as i32)));
        }
    }

    fn close(&mut self) {
        self.had_focus = false;
        self.updates.seen();
        if self.settings.take().is_some() {
            self.toast = None;
            self.window.gather();
            self.page = Page::Rings;
        } else {
            self.window.hide();
        }
    }

    fn open_settings(&mut self, section: settings::Section) {
        self.settings = Some(settings::Settings::at(section));
        self.toast = None;
        self.along = platform::starts_with_windows();
        motion::begin(&self.ctx, filling());
        self.window.spread();
        self.size = Vec2::ZERO;
        self.ctx.request_repaint();
    }

    fn rings(&mut self, ui: &mut egui::Ui, sheet: Rect, seen: bool) {
        let prefs = self.reader.prefs.lock().unwrap().clone();
        let (large, lines) = shown(&self.reader.kept.lock().unwrap(), &prefs);
        let turns = (prefs.amber, prefs.red);
        let mut pressed = None;
        for (at, one) in large.iter().enumerate() {
            let open = if seen { filled(ui.ctx(), at, large.len()) } else { 0.0 };
            let side = if large.len() == 1 { 0.0 } else { [-69.5, 69.5][at] };
            if ring_of(ui, one, sheet.center_top() + vec2(side, 0.0), open, turns, true) {
                pressed = Some(one.id);
            }
        }
        for (at, one) in lines.iter().enumerate() {
            if line_of(ui, one, Rect::from_min_size(sheet.min + vec2(MARGIN, 164.0 + at as f32 * BELOW), vec2(WIDTH - 2.0 * MARGIN, BELOW - 4.0)), turns) {
                pressed = Some(one.id);
            }
        }
        if let Some(id) = pressed {
            self.show_week(id);
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let offer = notice::offer(&self.updates);
        let first = if offer.is_some() { 1.0 } else { 0.0 };
        let row = |at: f32| Rect::from_min_size(sheet.min + vec2(MARGIN, MARGIN + (first + at) * ROW), vec2(WIDTH - 2.0 * MARGIN, ROW));
        if let Some(words) = offer
            && option(ui, row(-1.0), Icon::Get, &words, None)
        {
            self.updates.get();
            self.page = Page::News;
            platform::left_menu();
            return;
        }
        let words = if self.problem { "Windows refused that" } else { "Start with Windows" };
        if option(ui, row(0.0), Icon::Sliders, "Settings", None) {
            return self.open_settings(settings::Section::Devices);
        }
        if option(ui, row(1.0), Icon::Windows, words, Some(self.along)) {
            self.problem = false;
            self.flip_along();
        }
        if option(ui, row(2.0), Icon::Power, &format!("Quit {NAME}"), None) {
            self.window.hide();
            // A test goes on.
            #[cfg(not(test))]
            platform::leave();
        }
    }
}

impl eframe::App for App {
    /// Also runs while the popup is hidden.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.asked_to_close(ctx);
        // A new version is taking over, and whatever comes in is for that one.
        if platform::is_aside() {
            return;
        }
        self.take_events(ctx);
        notice::tend(&self.updates, NAME, true, true);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

/// How many a ring is made of when it's only dots.
const DOTS: usize = 28;

fn opening() -> Id {
    Id::unique("opening")
}

/// How long a ring takes to fill when it comes into view. Each starts a little after the one before.
const FILLING: f32 = 0.5;
const LATER: f32 = 0.07;

fn filling() -> Id {
    Id::unique("filling")
}

/// How far the one at this place is with that, from 0 to 1.
fn filled(ctx: &egui::Context, at: usize, of: usize) -> f32 {
    let others = of.saturating_sub(1).max(1) as f32;
    // However many there are, nobody waits for the last.
    let later = LATER.min(0.2 / others);
    motion::run(ctx, filling(), FILLING + later * others).map_or(1.0, |gone| motion::ease((gone - later * at as f32) / FILLING))
}

/// One device, as it's shown.
struct Shown {
    id: u32,
    kind: Device,
    label: String,
    face: Face,
    /// What the quiet line says while it's pointed at.
    more: Option<String>,
    /// On a line there's room for how it is, or the time that's left.
    beside: Option<String>,
}

/// More than fit on a small screen aren't shown.
const MOST: usize = 9;

/// The large ones, and those on the lines below.
fn shown(kept: &Kept, prefs: &Prefs) -> (Vec<Shown>, Vec<Shown>) {
    let (large, rest) = kept.arranged(prefs);
    let all = kept.shown(prefs);
    let one = |item: &charge::keep::Item, line: bool| {
        let label = Kept::label(item, &all);
        let (mut face, mut more, mut beside) = (item.face(&label), item.known.more(item.kind, reader::clock()), None);
        if face.line != label {
            if line {
                beside = Some(face.line.clone());
            }
            if line || label != item.kind.name() {
                // Which one it is matters more than how it is.
                more = more.or(Some(std::mem::replace(&mut face.line, label.clone())));
                face.line.clone_from(&label);
            }
        }
        if prefs.time_left && let Some(hours) = item.hours() {
            if line {
                beside = Some(if hours == 0 { "Under 1 h".into() } else { format!("{hours} h left") });
            } else if let Some(more) = &mut more {
                // The other way round: the time is there, and the name comes when it's pointed at.
                std::mem::swap(&mut face.line, more);
            }
        }
        Shown { id: item.id, kind: item.kind, label, face, more, beside }
    };
    (large.into_iter().map(|item| one(item, false)).collect(), rest.into_iter().take(MOST - 2).map(|item| one(item, true)).collect())
}

/// How high the popup is with the rings, and with this many lines below them.
fn high(lines: usize) -> f32 {
    164.0 + if lines == 0 { 0.0 } else { lines as f32 * BELOW + MARGIN }
}

/// How much room each line has.
const BELOW: f32 = 40.0;

/// It goes over into the next colour instead of jumping to it.
fn colour(ctx: &egui::Context, id: u32, percent: u8, turns: (u8, u8)) -> Color32 {
    let base = |percent: u8| {
        let [r, g, b] = ring::tone(percent, turns);
        Color32::from_rgb(r, g, b)
    };
    let amber = motion::turn(ctx, Id::unique(("amber", id)), percent < turns.0, motion::SMOOTH);
    let red = motion::turn(ctx, Id::unique(("red", id)), percent < turns.1, motion::SMOOTH);
    base(100).lerp_to_gamma(base(turns.0 - 1), amber).lerp_to_gamma(base(0), red)
}

/// A ring with the device's drawing inside, and how full it is below.
fn dial(ui: &egui::Ui, (id, kind): (u32, Device), face: &Face, centre: Pos2, open: f32, turns: (u8, u8)) {
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let key = |what: &'static str| Id::unique((what, id));
    let (radius, thick) = (33.0, 6.0);
    // Only dots are left of the ring while there's nothing to fill it with, so it can't be taken for an empty battery.
    let dotted = motion::turn(ctx, key("dotted"), matches!(face.number, Number::Word(_)), motion::QUICK);
    if dotted < 1.0 {
        paint::circle(painter, centre, radius, thick, white(28).gamma_multiply(1.0 - dotted));
    }
    if dotted > 0.0 {
        for dot in 0..DOTS {
            painter.circle_filled(centre + radius * egui::Vec2::angled(std::f32::consts::TAU * dot as f32 / DOTS as f32), 1.6, white(56).gamma_multiply(dotted));
        }
    }
    // It goes on from where it was when a new level comes in, and empties when the device goes away.
    let full = motion::follow(ctx, key("full"), f32::from(face.ring.unwrap_or(0)) / 100.0, 2.0 * motion::SMOOTH) * open;
    // While it empties it keeps the colour it had.
    let level = face.ring.unwrap_or_else(|| ctx.data(|d| d.get_temp(key("level"))).unwrap_or(100));
    ctx.data_mut(|d| d.insert_temp(key("level"), level));
    let tone = colour(ctx, id, level, turns);
    if full > 0.004 {
        if full >= 0.995 {
            paint::circle(painter, centre, radius, thick, tone);
        } else {
            paint::line(painter, &paint::arc(centre, radius, 0.0, full), false, thick, tone);
        }
    }
    let awake = motion::turn(ctx, key("awake"), face.awake, motion::QUICK);
    drawn(painter, kind, centre, 1.0, TEXT.gamma_multiply(0.42 + 0.58 * awake));

    let line = centre.y + 62.5;
    let text = match face.number {
        // It counts along with the ring.
        Number::Percent(p) => format!("{}%", if (full * 100.0 - f32::from(p)).abs() < 0.5 { p } else { (full * 100.0).round() as u8 }),
        Number::Word(word) | Number::Step(word) => word.into(),
        Number::None => String::new(),
    };
    let galley = painter.layout_no_wrap(text, bold(19.0), if matches!(face.number, Number::Word(_)) { QUIET } else { TEXT });
    // It makes room for itself.
    let charging = motion::turn(ctx, key("bolt"), face.bolt, motion::SMOOTH);
    let (wide, bolt_wide) = (galley.size().x, 10.0 * charging);
    let gap = if wide > 0.0 { 5.0 * charging } else { 0.0 };
    let start = centre.x - (wide + gap + bolt_wide) / 2.0;
    painter.galley(pos2(motion::near(ctx, start), motion::near(ctx, line - galley.size().y / 2.0)), galley, TEXT);
    if charging > 0.0 {
        bolt(painter, pos2(start + wide + gap + bolt_wide / 2.0, line), charging, if face.ring.is_some() { tone } else { GREEN });
    }
}

fn drawn(painter: &Painter, kind: Device, at: Pos2, size: f32, ink: Color32) {
    match kind {
        Device::Mouse => mouse(painter, at, size, ink),
        Device::Headset => headset(painter, at, size, ink),
        // Its drawing is 0.57 of what the others are measured in.
        Device::Controller => parts::draw(painter, at, Icon::Controller, 16.0 / 0.57 * size, 0.57 * 2.0 * size.max(0.85) / size, ink),
    }
}

/// A device: its ring, how full it is, and its name, or more while it's pointed at. `top` is the middle
/// of its column. True if it was pressed, if that `leads` anywhere.
fn ring_of(ui: &egui::Ui, one: &Shown, top: Pos2, open: f32, turns: (u8, u8), leads: bool) -> bool {
    let column = Rect::from_min_size(top - vec2(69.5, 0.0), vec2(139.0, 164.0));
    let (words, ink, answer) = named(ui, one, column, leads);
    if leads {
        let place = column.shrink2(vec2(2.0, MARGIN));
        parts::glow(ui.painter(), place, 13.0, 13, parts::near(ui.ctx(), &answer));
        parts::focused(ui.painter(), place, 13.0, &answer);
    }
    dial(ui, (one.id, one.kind), &one.face, top + vec2(0.0, 58.5), open, turns);
    let (at, room) = (pos2(top.x, top.y + 141.0), column.width() - 6.0);
    if ui.painter().layout_no_wrap(words.to_owned(), medium(12.5), ink).size().x <= room {
        ui.painter().text(at, Align2::CENTER_CENTER, words, medium(12.5), ink);
    } else {
        parts::write_mid(ui.painter(), at, words, medium(12.5), room, ink);
    }
    answer.clicked()
}

/// One that isn't among the two large ones. True if it was pressed.
fn line_of(ui: &egui::Ui, one: &Shown, rect: Rect, turns: (u8, u8)) -> bool {
    let (ctx, painter, face) = (ui.ctx(), ui.painter(), &one.face);
    let key = |what: &'static str| Id::unique((what, one.id));
    painter.rect_filled(rect, 10.0, white(10));
    let (words, ink, answer) = named(ui, one, rect, true);
    parts::glow(painter, rect, 10.0, 13, parts::near(ctx, &answer));
    parts::focused(painter, rect, 10.0, &answer);
    let awake = motion::turn(ctx, key("awake"), face.awake, motion::QUICK);
    drawn(painter, one.kind, rect.left_center() + vec2(20.0, 0.0), 0.72, TEXT.gamma_multiply(0.42 + 0.58 * awake));
    let mut right = rect.right() - 14.0;
    let mut put = |text: String, font, ink: Color32| {
        let galley = painter.layout_no_wrap(text, font, ink);
        right -= galley.size().x;
        painter.galley(pos2(motion::near(ctx, right), motion::near(ctx, rect.center().y - galley.size().y / 2.0)), galley, ink);
        right -= 9.0;
    };
    let mut beside = one.beside.as_deref();
    match face.number {
        Number::Percent(p) => put(format!("{p}%"), bold(13.5), colour(ctx, one.id, p, turns).gamma_multiply(0.6 + 0.4 * awake)),
        Number::Step(step) => put(step.into(), bold(13.5), colour(ctx, one.id, face.ring.unwrap_or(100), turns).gamma_multiply(0.6 + 0.4 * awake)),
        Number::Word(word) => {
            // Such as "In use by G HUB", so that it isn't taken for the one that Windows plays through.
            let whose = beside.take().filter(|beside| beside.starts_with("By ")).map(|by| format!(" b{}", &by[1..])).unwrap_or_default();
            put(format!("{word}{whose}"), medium(12.5), QUIET);
        }
        Number::None => {}
    }
    if let Some(beside) = beside {
        put(beside.into(), medium(12.5), QUIET);
    }
    if face.bolt {
        bolt(painter, pos2(right - 2.0, rect.center().y), 0.72, GREEN);
        right -= 14.0;
    }
    let ink = if words == one.label { TEXT.gamma_multiply(f32::from(ink.a()) / 255.0) } else { ink };
    let left = rect.left() + 38.0;
    parts::write(painter, pos2(left, rect.center().y), words, medium(13.0), right - left, ink);
    answer.clicked()
}

/// What's said about it, which is more while it's pointed at, the ink for that, and what was done with it.
fn named<'a>(ui: &egui::Ui, one: &'a Shown, place: Rect, leads: bool) -> (&'a str, Color32, egui::Response) {
    let Shown { id, label, face, more, .. } = one;
    let answer = ui.interact(place, Id::unique(("column", *id)), if leads { Sense::click() } else { Sense::hover() });
    // One goes before the other comes, so they never cross.
    let turned = motion::turn(ui.ctx(), Id::unique(("more", *id)), more.is_some() && answer.hovered(), motion::QUICK);
    let words = more.as_deref().filter(|_| turned > 0.5).unwrap_or(&face.line);
    // For screen readers, which can't see a ring.
    let said = match face.number {
        Number::Percent(p) => format!("{label} {p}%{}", if face.bolt { ", charging" } else { "" }),
        Number::Step(step) => format!("{label}: {step}{}", if face.bolt { ", charging" } else { "" }),
        Number::Word(word) if face.line == *label => format!("{label}: {word}"),
        Number::Word(word) => format!("{label}: {word} {}", face.line),
        Number::None => format!("{label}: {}", face.line),
    };
    let said = more.as_ref().map_or(said.clone(), |more| format!("{said}, {more}"));
    answer.widget_info(|| egui::WidgetInfo::labeled(if leads { egui::Role::Button } else { egui::Role::Label }, true, &said));
    (words, QUIET.gamma_multiply((2.0 * turned - 1.0).abs()), answer)
}

fn mouse(painter: &Painter, at: Pos2, size: f32, ink: Color32) {
    let thick = 2.0 * size.max(0.85);
    paint::rounded(painter, Rect::from_center_size(at, size * vec2(12.0, 20.0)), 6.0 * size, thick, ink);
    paint::line(painter, &[at + size * vec2(0.0, -5.5), at + size * vec2(0.0, -2.0)], false, thick, ink);
}

fn headset(painter: &Painter, at: Pos2, size: f32, ink: Color32) {
    let thick = 2.0 * size.max(0.85);
    // Over the head from one cup to the other, stopping where they begin so that nothing is drawn twice.
    let middle = at + size * vec2(0.0, -0.25);
    let mut band = vec![middle + size * vec2(-9.0, 1.2)];
    band.extend(paint::arc(middle, 9.0 * size, -0.25, 0.25));
    band.push(middle + size * vec2(9.0, 1.2));
    paint::line(painter, &band, false, thick, ink);
    for side in [-1.0, 1.0] {
        paint::rounded(painter, Rect::from_center_size(at + size * vec2(side * 7.25, 5.0), size * vec2(5.5, 7.5)), 2.3 * size, thick, ink);
    }
}

fn bolt(painter: &Painter, at: Pos2, size: f32, colour: Color32) {
    // Two halves that meet in the middle, as only shapes without dents can be filled.
    let half = |sign: f32| [(1.2, -7.0), (-4.4, 1.0), (-0.2, 1.0), (0.9, -0.9)].map(|(x, y)| at + sign * size * vec2(x, y)).to_vec();
    for sign in [1.0, -1.0] {
        painter.add(egui::Shape::convex_polygon(half(sign), colour, egui::Stroke::NONE));
    }
}

/// A row of the menu: a drawing, words, and a switch if it's something that's on or off.
fn option(ui: &mut egui::Ui, rect: Rect, icon: Icon, words: &str, on: Option<bool>) -> bool {
    let id = Id::unique(("option", icon));
    let answer = ui.interact(rect, id, Sense::click());
    answer.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, words),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, words),
    });
    let (ctx, painter) = (ui.ctx(), ui.painter());
    parts::glow(painter, rect, 10.0, 16, parts::near(ctx, &answer));
    parts::focused(painter, rect, 10.0, &answer);
    parts::sign(painter, rect.left_center() + vec2(21.0, 0.0), icon, 18.0, parts::ICON);
    painter.text(pos2(rect.left() + 45.0, rect.center().y), Align2::LEFT_CENTER, words, medium(14.0), TEXT);
    if let Some(on) = on {
        parts::toggle(ui, rect.right_center() - vec2(25.0, 0.0), id, on);
    }
    answer.clicked()
}
