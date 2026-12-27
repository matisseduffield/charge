//! The popup: two rings, or the small menu behind the other mouse button.

use crate::reader::{self, Reader};
use charge::{Device, NAME, keep::{Face, Number}, ring};
use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Key, Painter, Pos2, Rect, Sense, Vec2, pos2, vec2};
use popup::{
    look::{self, BLUE, GREEN, QUIET, RED, ROOM, TEXT, WIDTH, bold, medium, white},
    motion, paint,
    platform::{self, Event, Window},
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

const MARGIN: f32 = 8.0;
const ROW: f32 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Rings,
    Menu,
}

/// With the room for its shadow.
pub fn window_size(page: Page) -> Vec2 {
    let height = match page {
        Page::Rings => 164.0,
        Page::Menu => 2.0 * MARGIN + 2.0 * ROW,
    };
    vec2(WIDTH, height) + Vec2::splat(2.0 * ROOM)
}

pub struct App {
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
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, quietly: bool) -> Self {
        look::style(&cc.egui_ctx);
        let window = Window::of(cc);
        let waker = cc.egui_ctx.clone();
        let reader = Reader::start(platform::data_folder().join("charge.json"), move || waker.request_repaint());
        platform::set_anchor(reader.kept.lock().unwrap().anchor);
        let (tell, events) = mpsc::channel();
        let waker = cc.egui_ctx.clone();
        platform::start_shell(window, move |event| {
            let _ = tell.send(event);
            waker.request_repaint();
        });
        let mut app = Self::with(window, reader, events);
        if quietly {
            app.waiting = true;
            window.hide_once_drawn();
        } else {
            // Nothing opened it, so nothing will say that it can be seen either.
            motion::settle(false);
            app.unseen = false;
            motion::begin(&cc.egui_ctx, opening());
        }
        app
    }

    fn with(window: Window, reader: Reader, events: mpsc::Receiver<Event>) -> Self {
        Self { window, reader, events, page: Page::Rings, along: false, problem: false, unseen: true, waiting: false, opened: Instant::now(), had_focus: false, size: Vec2::ZERO }
    }

    fn take_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Opened { menu } => {
                    motion::settle(false);
                    self.page = if menu { Page::Menu } else { Page::Rings };
                    (self.waiting, self.unseen, self.problem) = (false, true, false);
                    (self.opened, self.had_focus) = (Instant::now(), false);
                    if menu {
                        self.along = platform::starts_with_windows();
                    }
                    self.reader.ask_again();
                    let moved = {
                        let mut kept = self.reader.kept.lock().unwrap();
                        let here = platform::anchor();
                        std::mem::replace(&mut kept.anchor, here) != here
                    };
                    if moved {
                        self.reader.save();
                    }
                }
                Event::Shown => {
                    self.unseen = false;
                    motion::begin(ctx, opening());
                }
            }
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let sheet = Rect::from_min_size(Pos2::ZERO, window_size(self.page)).shrink(ROOM);
        let (focused, escape, beside) = ctx.input(|i| {
            let beside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !sheet.contains(at));
            (i.viewport().focused == Some(true), i.key_pressed(Key::Escape), beside)
        });
        // Clicking anywhere else closes it, on the shadow too.
        let left = !focused && self.had_focus && self.opened.elapsed() > Duration::from_millis(250);
        self.had_focus |= focused;
        if escape || beside || left {
            self.close();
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
                Page::Rings => self.rings(ui, sheet, open),
                Page::Menu => self.menu(ui, sheet),
            }
        });
        let size = (window_size(self.page) * ctx.pixels_per_point()).round();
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
        self.window.hide();
    }

    fn rings(&mut self, ui: &mut egui::Ui, sheet: Rect, open: f32) {
        let faces = {
            let kept = self.reader.kept.lock().unwrap();
            Device::ALL.map(|device| (device, kept.of(device).face(device), kept.of(device).more(reader::clock())))
        };
        for ((device, face, more), side) in faces.into_iter().zip([-1.0, 1.0]) {
            one(ui, device, &face, more.as_deref(), sheet.center_top() + vec2(side * 69.5, 0.0), open);
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let row = |at: f32| Rect::from_min_size(sheet.min + vec2(MARGIN, MARGIN + at * ROW), vec2(WIDTH - 2.0 * MARGIN, ROW));
        let words = if self.problem { "Windows refused that" } else { "Start with Windows" };
        if option(ui, row(0.0), words, Some(self.along)) {
            self.problem = platform::set_starts_with_windows(!self.along).is_err();
            self.along = platform::starts_with_windows();
        }
        if option(ui, row(1.0), &format!("Quit {NAME}"), None) {
            self.window.hide();
            platform::leave();
        }
    }
}

impl eframe::App for App {
    /// Also runs while the popup is hidden.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.take_events(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

fn opening() -> Id {
    Id::unique("opening")
}

fn colour(percent: u8) -> Color32 {
    let [r, g, b] = ring::tone(percent);
    Color32::from_rgb(r, g, b)
}

/// A device: its ring with a drawing inside, how full it is, and its name, or `more` while it's pointed at. `top` is the middle
/// of its column.
fn one(ui: &egui::Ui, device: Device, face: &Face, more: Option<&str>, top: Pos2, open: f32) {
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let centre = top + vec2(0.0, 58.5);
    let id = |what: &'static str| Id::unique((what, device.name()));
    paint::circle(painter, centre, 33.0, 6.0, white(28));
    // It goes on from where it was when a new level comes in, and empties when the device goes away.
    let full = motion::follow(ctx, id("full"), f32::from(face.ring.unwrap_or(0)) / 100.0, motion::SMOOTH) * open;
    if full > 0.004 {
        let tone = colour(face.ring.unwrap_or(100));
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

    let line = top.y + 121.0;
    let text = match face.number {
        Number::Percent(p) => format!("{p}%"),
        Number::Dash => "–".into(),
        Number::None => String::new(),
    };
    let galley = painter.layout_no_wrap(text, bold(19.0), if face.number == Number::Dash { QUIET } else { TEXT });
    let (wide, bolt_wide) = (galley.size().x, if face.bolt { 10.0 } else { 0.0 });
    let gap = if face.bolt && wide > 0.0 { 5.0 } else { 0.0 };
    let start = top.x - (wide + gap + bolt_wide) / 2.0;
    painter.galley(pos2(motion::near(ctx, start), motion::near(ctx, line - galley.size().y / 2.0)), galley, TEXT);
    if face.bolt {
        bolt(painter, pos2(start + wide + gap + bolt_wide / 2.0, line), face.ring.map_or(GREEN, colour));
    }
    let place = Rect::from_center_size(top + vec2(0.0, 82.0), vec2(139.0, 164.0));
    let column = ui.interact(place, id("column"), Sense::hover());
    // One goes before the other comes, so they never cross.
    let turned = motion::turn(ctx, id("more"), more.is_some() && column.hovered(), motion::QUICK);
    let words = more.filter(|_| turned > 0.5).unwrap_or(&face.line);
    painter.text(pos2(top.x, top.y + 141.0), Align2::CENTER_CENTER, words, medium(12.5), QUIET.gamma_multiply((2.0 * turned - 1.0).abs()));
    // For screen readers, which can't see a ring.
    let said = match face.number {
        Number::Percent(p) => format!("{} {p}%{}", device.name(), if face.bolt { ", charging" } else { "" }),
        _ => format!("{}: {}", device.name(), face.line),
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

fn bolt(painter: &Painter, at: Pos2, colour: Color32) {
    // Two halves that meet in the middle, as only shapes without dents can be filled.
    let half = |sign: f32| [(1.2, -7.0), (-4.4, 1.0), (-0.2, 1.0), (0.9, -0.9)].map(|(x, y)| at + sign * vec2(x, y)).to_vec();
    for sign in [1.0, -1.0] {
        painter.add(egui::Shape::convex_polygon(half(sign), colour, egui::Stroke::NONE));
    }
}

/// A row of the menu: a coloured tile with a drawing, words, and a switch if it's something that's on or off.
fn option(ui: &mut egui::Ui, rect: Rect, words: &str, on: Option<bool>) -> bool {
    let id = Id::unique(("option", on.is_some()));
    let answer = ui.interact(rect, id, Sense::click());
    answer.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, words),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, words),
    });
    let (ctx, painter) = (ui.ctx(), ui.painter());
    // It grows from the middle.
    let lit = motion::turn(ctx, id.with("lit"), answer.hovered() || answer.has_focus(), motion::QUICK);
    if lit > 0.0 {
        let grown = Rect::from_center_size(rect.center(), rect.size() * vec2(0.9 + 0.1 * lit, 0.8 + 0.2 * lit));
        painter.rect_filled(grown, CornerRadius::same(10), white(16).gamma_multiply(lit));
    }
    let tile = Rect::from_center_size(rect.left_center() + vec2(8.0 + 13.0, 0.0), Vec2::splat(26.0));
    painter.rect_filled(tile, CornerRadius::same(7), if on.is_some() { BLUE } else { RED });
    if on.is_some() {
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            painter.rect_filled(Rect::from_center_size(tile.center() + 3.25 * vec2(x, y), Vec2::splat(5.5)), CornerRadius::same(1), Color32::WHITE);
        }
    } else {
        let centre = tile.center() + vec2(0.0, 0.5);
        paint::line(painter, &paint::arc(centre, 5.75, 0.12, 0.88), false, 1.75, Color32::WHITE);
        paint::line(painter, &[centre + vec2(0.0, -6.75), centre + vec2(0.0, -1.5)], false, 1.75, Color32::WHITE);
    }
    painter.text(pos2(tile.max.x + 11.0, rect.center().y), Align2::LEFT_CENTER, words, medium(14.0), TEXT);
    if let Some(on) = on {
        let at = motion::turn(ctx, id.with("on"), on, motion::QUICK);
        let track = Rect::from_center_size(rect.right_center() - vec2(8.0 + 17.0, 0.0), vec2(34.0, 20.0));
        painter.rect_filled(track, CornerRadius::same(10), white(38).lerp_to_gamma(BLUE, at));
        painter.circle_filled(pos2(egui::lerp(track.min.x + 10.0..=track.max.x - 10.0, at), track.center().y), 8.0, Color32::WHITE);
    }
    answer.clicked()
}

