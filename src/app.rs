//! The popup: two rings, or the small menu behind the other mouse button. The settings are in `settings`.

use crate::reader::{self, Reader};
use charge::{Device, NAME, icons::Icon, keep::{Face, Number}, ring};
use eframe::egui::{self, Align2, Color32, Id, Key, Painter, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};
use popup::{
    look::{self, BLUE, GREEN, QUIET, RED, ROOM, TEXT, WIDTH, bold, medium, white},
    motion, notice, paint,
    platform::{self, Event, Window},
};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

mod empty;
mod parts;
mod settings;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod tests;

const MARGIN: f32 = 8.0;
const ROW: f32 = 44.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Rings,
    Menu,
    /// What the new version brings.
    News,
}

/// With the room for its shadow.
pub fn window_size(page: Page) -> Vec2 {
    let height = match page {
        Page::Rings => 164.0,
        Page::Menu => 2.0 * MARGIN + 3.0 * ROW,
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
        // Whoever has never had either would see two empty rings first, and then something else in their place.
        if !quietly && Device::ALL.into_iter().all(|device| reader.kept.lock().unwrap().of(device).last.is_none()) {
            let since = Instant::now();
            while reader.is_looking() && since.elapsed() < Duration::from_millis(400) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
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

    fn take_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Opened { menu } => {
                    motion::settle(false);
                    self.page = if menu { Page::Menu } else { Page::Rings };
                    (self.waiting, self.unseen, self.problem) = (false, true, false);
                    (self.opened, self.had_focus, self.looked) = (Instant::now(), false, None);
                    if menu {
                        self.along = platform::starts_with_windows();
                    }
                    // Written down along with the levels.
                    self.reader.kept.lock().unwrap().anchor = platform::anchor();
                    self.reader.ask_again();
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
        if self.page == Page::Rings && self.is_bare() {
            return vec2(WIDTH, empty::HIGH) + Vec2::splat(2.0 * ROOM);
        }
        window_size(self.page) + vec2(0.0, if self.page == Page::Menu && notice::offer(&self.updates).is_some() { ROW } else { 0.0 })
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        notice::drawn(&ctx);
        if self.settings.is_some() {
            self.draw_settings(ui);
            if self.settings.is_some() {
                let size = (settings::SETTINGS * ctx.pixels_per_point()).round();
                self.window.centre((size.x as i32, size.y as i32));
            }
            return;
        }
        let sheet = Rect::from_min_size(Pos2::ZERO, self.whole()).shrink(ROOM);
        let (focused, escape, beside) = ctx.input(|i| {
            let beside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !sheet.contains(at) && !(self.page == Page::Rings && notice::on_badge(&self.updates, sheet, at)));
            (i.viewport().focused == Some(true), i.key_pressed(Key::Escape), beside)
        });
        // Clicking anywhere else closes it, on the shadow too.
        let left = !focused && self.had_focus && self.opened.elapsed() > Duration::from_millis(250);
        if focused && !self.had_focus {
            self.had_focus = true;
            platform::has_focus();
        }
        let back = escape && self.page == Page::News;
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
            let sheet = sheet.translate(vec2(0.0, motion::near(ui.ctx(), 8.0 * (1.0 - open))));
            ui.multiply_opacity(open);
            look::sheet(ui.painter(), sheet);
            match self.page {
                Page::Rings if self.is_bare() => {
                    self.empty(ui, sheet);
                    if notice::badge(ui, sheet, &self.updates) {
                        self.page = Page::News;
                    }
                }
                Page::Rings => {
                    self.rings(ui, sheet, if self.unseen { [0.0; 2] } else { filled(&ctx) });
                    if notice::badge(ui, sheet, &self.updates) {
                        self.page = Page::News;
                    }
                }
                Page::Menu => self.menu(ui, sheet),
                Page::News => {
                    let logo = settings::logo(ui.ctx());
                    if !notice::page(ui, sheet, &self.updates, NAME, |painter, at, big| settings::picture(painter, at, big, &logo, 1.0)) {
                        self.page = Page::Rings;
                    }
                }
            }
        });
        if self.settings.is_some() {
            // It becomes another window from the next frame on.
            return;
        }
        let size = (self.whole() * ctx.pixels_per_point()).round();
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

    fn rings(&mut self, ui: &mut egui::Ui, sheet: Rect, open: [f32; 2]) {
        let prefs = self.reader.prefs.lock().unwrap().clone();
        let faces: Vec<_> = {
            let kept = self.reader.kept.lock().unwrap();
            let one = |device: Device| {
                let known = kept.of(device);
                let (mut face, mut more) = (known.face(device), known.more(device, reader::clock()));
                // The other way round: the time is there, and the name comes when it's pointed at.
                if prefs.time_left
                    && known.hours().is_some()
                    && let Some(more) = &mut more
                {
                    std::mem::swap(&mut face.line, more);
                }
                (device, face, more)
            };
            prefs.shown().into_iter().map(one).collect()
        };
        let sides: &[f32] = if faces.len() == 1 { &[0.0] } else { &[-1.0, 1.0] };
        for (((device, face, more), side), open) in faces.into_iter().zip(sides).zip(open) {
            one(ui, device, &face, more.as_deref(), sheet.center_top() + vec2(side * 69.5, 0.0), open, (prefs.amber, prefs.red));
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let offer = notice::offer(&self.updates);
        let first = if offer.is_some() { 1.0 } else { 0.0 };
        let row = |at: f32| Rect::from_min_size(sheet.min + vec2(MARGIN, MARGIN + (first + at) * ROW), vec2(WIDTH - 2.0 * MARGIN, ROW));
        if let Some(words) = offer
            && option(ui, row(-1.0), (Icon::Get, BLUE), &words, None)
        {
            self.updates.get();
            self.page = Page::News;
            platform::left_menu();
            return;
        }
        let words = if self.problem { "Windows refused that" } else { "Start with Windows" };
        if option(ui, row(0.0), (Icon::Sliders, parts::GREY), "Settings", None) {
            return self.open_settings(settings::Section::Devices);
        }
        if option(ui, row(1.0), (Icon::Windows, BLUE), words, Some(self.along)) {
            self.problem = false;
            self.flip_along();
        }
        if option(ui, row(2.0), (Icon::Power, RED), &format!("Quit {NAME}"), None) {
            self.window.hide();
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
        notice::tend(&self.updates, NAME, true);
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

/// How long a ring takes to fill when it comes into view. The second starts a little later.
const FILLING: f32 = 0.5;
const LATER: f32 = 0.07;

fn filling() -> Id {
    Id::unique("filling")
}

/// How far each of the two is with that, from 0 to 1.
fn filled(ctx: &egui::Context) -> [f32; 2] {
    motion::run(ctx, filling(), FILLING + LATER).map_or([1.0; 2], |gone| [0.0, LATER].map(|late| motion::ease((gone - late) / FILLING)))
}

/// It goes over into the next colour instead of jumping to it.
fn colour(ctx: &egui::Context, device: Device, percent: u8, turns: (u8, u8)) -> Color32 {
    let base = |percent: u8| {
        let [r, g, b] = ring::tone(percent, turns);
        Color32::from_rgb(r, g, b)
    };
    let amber = motion::turn(ctx, Id::unique(("amber", device.name())), percent < turns.0, motion::SMOOTH);
    let red = motion::turn(ctx, Id::unique(("red", device.name())), percent < turns.1, motion::SMOOTH);
    base(100).lerp_to_gamma(base(turns.0 - 1), amber).lerp_to_gamma(base(0), red)
}

/// A ring with the device's drawing inside, and how full it is below.
fn dial(ui: &egui::Ui, device: Device, face: &Face, centre: Pos2, open: f32, turns: (u8, u8)) {
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let id = |what: &'static str| Id::unique((what, device.name()));
    // Only dots are left of the ring while there's nothing to fill it with, so it can't be taken for an empty battery.
    let dotted = motion::turn(ctx, id("dotted"), matches!(face.number, Number::Word(_)), motion::QUICK);
    if dotted < 1.0 {
        paint::circle(painter, centre, 33.0, 6.0, white(28).gamma_multiply(1.0 - dotted));
    }
    if dotted > 0.0 {
        for dot in 0..DOTS {
            painter.circle_filled(centre + 33.0 * egui::Vec2::angled(std::f32::consts::TAU * dot as f32 / DOTS as f32), 1.6, white(56).gamma_multiply(dotted));
        }
    }
    // It goes on from where it was when a new level comes in, and empties when the device goes away.
    let full = motion::follow(ctx, id("full"), f32::from(face.ring.unwrap_or(0)) / 100.0, 2.0 * motion::SMOOTH) * open;
    // While it empties it keeps the colour it had.
    let level = face.ring.unwrap_or_else(|| ctx.data(|d| d.get_temp(id("level"))).unwrap_or(100));
    ctx.data_mut(|d| d.insert_temp(id("level"), level));
    let tone = colour(ctx, device, level, turns);
    if full > 0.004 {
        if full >= 0.995 {
            paint::circle(painter, centre, 33.0, 6.0, tone);
        } else {
            paint::line(painter, &paint::arc(centre, 33.0, 0.0, full), false, 6.0, tone);
        }
    }
    let awake = motion::turn(ctx, id("awake"), face.awake, motion::QUICK);
    let ink = TEXT.gamma_multiply(0.42 + 0.58 * awake);
    match device {
        Device::Mouse => mouse(painter, centre, ink),
        Device::Headset => headset(painter, centre, ink),
    }

    let line = centre.y + 62.5;
    let text = match face.number {
        // It counts along with the ring.
        Number::Percent(p) => format!("{}%", if (full * 100.0 - f32::from(p)).abs() < 0.5 { p } else { (full * 100.0).round() as u8 }),
        Number::Word(word) => word.into(),
        Number::None => String::new(),
    };
    let galley = painter.layout_no_wrap(text, bold(19.0), if matches!(face.number, Number::Word(_)) { QUIET } else { TEXT });
    // It makes room for itself.
    let charging = motion::turn(ctx, id("bolt"), face.bolt, motion::SMOOTH);
    let (wide, bolt_wide) = (galley.size().x, 10.0 * charging);
    let gap = if wide > 0.0 { 5.0 * charging } else { 0.0 };
    let start = centre.x - (wide + gap + bolt_wide) / 2.0;
    painter.galley(pos2(motion::near(ctx, start), motion::near(ctx, line - galley.size().y / 2.0)), galley, TEXT);
    if charging > 0.0 {
        bolt(painter, pos2(start + wide + gap + bolt_wide / 2.0, line), charging, if face.ring.is_some() { tone } else { GREEN });
    }
}

/// A device: its ring, how full it is, and its name, or `more` while it's pointed at. `top` is the middle
/// of its column.
fn one(ui: &egui::Ui, device: Device, face: &Face, more: Option<&str>, top: Pos2, open: f32, turns: (u8, u8)) {
    let ctx = ui.ctx();
    dial(ui, device, face, top + vec2(0.0, 58.5), open, turns);
    let id = |what: &'static str| Id::unique((what, device.name()));
    let place = Rect::from_center_size(top + vec2(0.0, 82.0), vec2(139.0, 164.0));
    let column = ui.interact(place, id("column"), Sense::hover());
    // One goes before the other comes, so they never cross.
    let turned = motion::turn(ctx, id("more"), more.is_some() && column.hovered(), motion::QUICK);
    let words = more.filter(|_| turned > 0.5).unwrap_or(&face.line);
    ui.painter().text(pos2(top.x, top.y + 141.0), Align2::CENTER_CENTER, words, medium(12.5), QUIET.gamma_multiply((2.0 * turned - 1.0).abs()));
    // For screen readers, which can't see a ring.
    let said = match face.number {
        Number::Percent(p) => format!("{} {p}%{}", device.name(), if face.bolt { ", charging" } else { "" }),
        Number::Word(word) if face.line == device.name() => format!("{}: {word}", device.name()),
        Number::Word(word) => format!("{}: {word} {}", device.name(), face.line),
        Number::None => format!("{}: {}", device.name(), face.line),
    };
    let said = more.map_or(said.clone(), |more| format!("{said}, {more}"));
    column.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
}

fn mouse(painter: &Painter, at: Pos2, ink: Color32) {
    paint::rounded(painter, Rect::from_center_size(at, vec2(12.0, 20.0)), 6.0, 2.0, ink);
    paint::line(painter, &[at + vec2(0.0, -5.5), at + vec2(0.0, -2.0)], false, 2.0, ink);
}

fn headset(painter: &Painter, at: Pos2, ink: Color32) {
    // Over the head from one cup to the other, stopping where they begin so that nothing is drawn twice.
    let middle = at + vec2(0.0, -0.25);
    let mut band = vec![middle + vec2(-9.0, 1.2)];
    band.extend(paint::arc(middle, 9.0, -0.25, 0.25));
    band.push(middle + vec2(9.0, 1.2));
    paint::line(painter, &band, false, 2.0, ink);
    for side in [-1.0, 1.0] {
        paint::rounded(painter, Rect::from_center_size(at + vec2(side * 7.25, 5.0), vec2(5.5, 7.5)), 2.3, 2.0, ink);
    }
}

fn bolt(painter: &Painter, at: Pos2, size: f32, colour: Color32) {
    // Two halves that meet in the middle, as only shapes without dents can be filled.
    let half = |sign: f32| [(1.2, -7.0), (-4.4, 1.0), (-0.2, 1.0), (0.9, -0.9)].map(|(x, y)| at + sign * size * vec2(x, y)).to_vec();
    for sign in [1.0, -1.0] {
        painter.add(egui::Shape::convex_polygon(half(sign), colour, egui::Stroke::NONE));
    }
}

/// A row of the menu: a coloured tile with a drawing, words, and a switch if it's something that's on or off.
fn option(ui: &mut egui::Ui, rect: Rect, (icon, tile): (Icon, Color32), words: &str, on: Option<bool>) -> bool {
    let id = Id::unique(("option", icon));
    let answer = ui.interact(rect, id, Sense::click());
    answer.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, words),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, words),
    });
    let (ctx, painter) = (ui.ctx(), ui.painter());
    parts::glow(painter, rect, 10.0, 16, parts::near(ctx, &answer));
    parts::focused(painter, rect, 10.0, &answer);
    parts::badge(painter, rect.left_center() + vec2(21.0, 0.0), icon, tile, 26.0);
    painter.text(pos2(rect.left() + 45.0, rect.center().y), Align2::LEFT_CENTER, words, medium(14.0), TEXT);
    if let Some(on) = on {
        parts::toggle(ui, rect.right_center() - vec2(25.0, 0.0), id, on);
    }
    answer.clicked()
}
