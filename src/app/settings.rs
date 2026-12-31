//! The settings: an ordinary window with a sidebar.

use super::*;
use charge::{
    icons::Icon,
    keep::{Item, Known, News, Told},
    prefs::{AMBERS, EVERY, Follow, LOWS, Prefs, REDS, Style},
    sounds::Sound,
};
use panes::{End, Panes, Rows};
use parts::*;

pub const SETTINGS: Vec2 = vec2(860.0, 580.0);
/// Every page fits in this height.
const LOWEST: f32 = 492.0;

/// How big they're drawn, where there's this much room in the screen's own dots, and this many of those to a point.
pub fn zoom((wide, high): (i32, i32), scale: f32) -> f32 {
    (wide as f32 / (SETTINGS.x * scale)).min(high as f32 / (LOWEST * scale)).clamp(0.5, 1.0)
}
const SIDE: f32 = 192.0;
const EDGE: f32 = 24.0;
use panes::{GAP, ROW, TITLE, TOP};
const BAR: Color32 = Color32::from_rgb(0x1B, 0x1D, 0x1F);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Devices,
    Icon,
    Messages,
    General,
    About,
}

pub struct Settings {
    pub section: Section,
    /// Whether putting everything back has been asked about.
    sure: bool,
    /// Pictures of the icon, and what they were made for.
    icons: Option<((usize, Prefs, Vec<Item>), Vec<TextureHandle>)>,
}

fn turned() -> Id {
    Id::unique("page turned")
}

impl Settings {
    pub fn at(section: Section) -> Self {
        Self { section, sure: false, icons: None }
    }
}

/// Its drawing on a line.
fn drawing(kind: Device) -> Icon {
    match kind {
        Device::Mouse => Icon::Mouse,
        Device::Headset => Icon::Headset,
        Device::Controller => Icon::Controller,
    }
}

/// One of these percentages to choose. Gives back which one was.
fn percents(rows: &mut Rows<'_>, icon: Icon, words: &str, all: &[u8], now: u8) -> Option<u8> {
    let says: Vec<String> = all.iter().map(|p| format!("{p}%")).collect();
    rows.choose(icon, words, &says.iter().map(String::as_str).collect::<Vec<_>>(), Some(place_of(all, &now))).map(|at| all[at])
}

fn place_of<T: PartialEq>(all: &[T], one: &T) -> usize {
    all.iter().position(|other| other == one).unwrap_or(0)
}

/// A part of a page that's still coming.
fn fade(ui: &egui::Ui, rect: Rect, there: f32) -> egui::Ui {
    let mut part = part(ui, rect);
    part.multiply_opacity(there);
    part
}

fn square(ctx: &egui::Context, size: usize, dots: &[u8]) -> TextureHandle {
    ctx.load_texture("icon", egui::ColorImage::from_rgba_unmultiplied([size, size], dots), egui::TextureOptions::LINEAR)
}

pub fn picture(painter: &Painter, middle: Pos2, size: f32, texture: &TextureHandle, ink: f32) {
    painter.image(texture.id(), Rect::from_center_size(middle, Vec2::splat(size)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(ink));
}

impl App {
    pub(super) fn draw_settings(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.settings_inside(ui));
    }

    fn settings_inside(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // On a low screen the bar leaves less than that.
        let all = Rect::from_min_size(Pos2::ZERO, vec2(SETTINGS.x, SETTINGS.y.min(ctx.content_rect().height())));
        ui.painter().rect_filled(all, 0.0, look::PANEL);
        if ui.interact(all, Id::unique("window"), Sense::DRAG).drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        self.sidebar(ui, all.with_max_x(SIDE));
        let Some(section) = self.settings.as_ref().map(|settings| settings.section) else { return };
        let gone = motion::run(&ctx, turned(), motion::SMOOTH).map_or(1.0, |at| motion::ease(at / motion::SMOOTH));
        let room = Rect::from_min_max(pos2(SIDE, 0.0), all.max);
        let page = fade(ui, room, gone);
        // It comes up a little, like the popup.
        let inner = room.shrink2(vec2(EDGE, 0.0)).translate(vec2(0.0, motion::near(&ctx, 8.0 * (1.0 - gone))));
        let prefs = self.reader.prefs.lock().unwrap().clone();
        let title = match section {
            Section::Devices => "Devices",
            Section::Icon => "Taskbar icon",
            Section::Messages => "Messages",
            Section::General => "General",
            Section::About => "",
        };
        write(page.painter(), pos2(inner.left(), inner.top() + TITLE), title, bold(20.0), 330.0, TEXT);
        match section {
            Section::Devices => self.devices_page(&page, inner, &prefs),
            Section::Icon => self.icon_page(&page, inner, &prefs),
            Section::Messages => self.messages_page(&page, inner, &prefs),
            Section::General => self.general_page(&page, inner, &prefs),
            Section::About => self.about_page(&page, inner, &prefs),
        }
        let escape = ctx.input(|i| i.key_pressed(Key::Escape)) && !self.settings.as_mut().is_some_and(|settings| std::mem::take(&mut settings.sure));
        if icon_button(ui, pos2(all.right() - 28.0, TITLE), 30.0, Icon::Cross, "Close").clicked() || escape {
            self.close();
        }
        self.draw_toast(ui, all);
    }

    fn sidebar(&mut self, ui: &egui::Ui, side: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        painter.rect_filled(side, 0.0, BAR);
        painter.vline(side.right() - 0.5, side.y_range(), Stroke::new(1.0, white(14)));
        picture(painter, pos2(33.0, TITLE), 28.0, &logo(&ctx), 1.0);
        write(painter, pos2(56.0, TITLE), NAME, bold(16.0), 100.0, TEXT);
        let place = |top: f32| Rect::from_min_size(pos2(10.0, top), vec2(SIDE - 21.0, 34.0));
        let now = self.settings.as_ref().map(|settings| settings.section);
        let rows = [
            (Section::Devices, 61.0, Icon::Battery, "Devices"),
            (Section::Icon, 97.0, Icon::Ring, "Taskbar icon"),
            (Section::Messages, 133.0, Icon::Bell, "Messages"),
            (Section::General, 169.0, Icon::Sliders, "General"),
            (Section::About, side.bottom() - 44.0, Icon::Info, "About"),
        ];
        for (section, top, icon, words) in rows {
            let rect = place(top);
            let answer = press(ui, rect, Id::unique(("section", section)), words);
            let on = motion::turn(&ctx, answer.id.with("on"), now == Some(section), motion::QUICK);
            glow(painter, rect, 9.0, 26, on.max(0.45 * near(&ctx, &answer)));
            focused(painter, rect, 9.0, &answer);
            sign(painter, rect.left_center() + vec2(20.0, 0.0), icon, 18.0, ICON.lerp_to_gamma(TEXT, on));
            write(painter, rect.left_center() + vec2(41.0, 0.0), words, medium(14.0), 120.0, TEXT);
            if section == Section::About {
                notice::spot(painter, rect.right_center() - vec2(17.0, 0.0), motion::turn(&ctx, answer.id.with("spot"), self.updates.dot(), motion::QUICK));
            }
            if answer.clicked()
                && let Some(settings) = &mut self.settings
                && settings.section != section
            {
                self.updates.seen();
                *settings = Settings { icons: settings.icons.take(), ..Settings::at(section) };
                motion::begin(&ctx, turned());
                motion::begin(&ctx, filling());
                self.click();
            }
        }
    }

    /// False if it couldn't be written down, which has been said by then.
    fn choose(&mut self, change: impl FnOnce(&mut Prefs)) -> bool {
        self.choose_for(|_, prefs| change(prefs))
    }

    /// The same, if it's also about a certain device.
    fn choose_for(&mut self, change: impl FnOnce(&mut Kept, &mut Prefs)) -> bool {
        let was = self.reader.prefs.lock().unwrap().sound;
        let kept = self.reader.choose_for(change).map_err(|why| self.say(why, true)).is_ok();
        let prefs = self.reader.prefs.lock().unwrap();
        // Switched on, they let hear what they're like.
        reader::play(if was { Sound::Switch } else { Sound::Full }, &prefs);
        kept
    }

    pub(super) fn click(&self) {
        reader::play(Sound::Switch, &self.reader.prefs.lock().unwrap());
    }

    // ------------------------------------------------------------ devices

    fn devices_page(&mut self, ui: &egui::Ui, room: Rect, prefs: &Prefs) {
        let kept = self.reader.kept.lock().unwrap().clone();
        let all = kept.listed();
        let mut top = room.top() + TOP;
        top += match all[..] {
            [] => self.no_device(ui, room, top),
            [one] => self.big_cards(ui, room, top, &[one], prefs),
            [one, two] => self.big_cards(ui, room, top, &[one, two], prefs),
            _ => self.device_list(ui, room, top, &all, prefs),
        } + GAP;
        let mut panes = Panes::new(ui, room, top);
        panes.left("", |rows| {
            let mut on = prefs.time_left;
            if rows.switch(Icon::Clock, "Always show the time left", &mut on) {
                self.choose(|prefs| prefs.time_left = on);
            }
        });
        panes.right("", |rows| {
            if rows.more(Icon::Battery, "Something missing? Tell us", "") {
                self.click();
                #[cfg(not(test))]
                platform::open_page(&charge::report::address(VERSION, &hidapi::HidApi::new().map(|api| charge::report::plugged(&api)).unwrap_or_default()));
            }
        });
    }

    fn no_device(&mut self, ui: &egui::Ui, room: Rect, top: f32) -> f32 {
        const HIGH: f32 = 218.0;
        let rect = Rect::from_min_size(pos2(room.left(), top), vec2(room.width(), HIGH));
        card(ui.painter(), rect);
        empty::nothing(ui, rect.center_top(), 85.0);
        self.look_again(ui, Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 34.0), vec2(280.0, 36.0)));
        HIGH
    }

    /// One or two, each on a card with its ring. Gives back how high they are.
    fn big_cards(&mut self, ui: &egui::Ui, room: Rect, top: f32, all: &[&Item], prefs: &Prefs) -> f32 {
        const LAST: f32 = 44.0;
        // One alone can't be switched off, only back on.
        let switches = all.len() > 1 || !Kept::is_on(all[0], prefs);
        let high = if switches { 262.0 } else { 262.0 - LAST };
        let wide = if all.len() == 1 { room.width() } else { (room.width() - 12.0) / 2.0 };
        let same = all.len() == 2 && all[0].kind == all[1].kind;
        for (at, item) in all.iter().enumerate() {
            let shows = Kept::is_on(item, prefs);
            let rect = Rect::from_min_size(pos2(room.left() + at as f32 * (wide + 12.0), top), vec2(wide, high));
            let painter = ui.painter();
            let on = motion::turn(ui.ctx(), Id::unique(("shown", item.id)), shows, motion::SMOOTH);
            card(painter, rect);
            let inside = fade(ui, rect, 0.35 + 0.65 * on);
            let painter = inside.painter();
            let middle = rect.center().x;
            let face = item.face(item.kind.name());
            dial(&inside, (item.id, item.kind), &face, pos2(middle, rect.top() + 59.0), filled(ui.ctx(), at, all.len()), (prefs.amber, prefs.red));
            write_mid(painter, pos2(middle, rect.top() + 155.0), item.title(), bold(14.0), wide - 24.0, TEXT);
            let plain = face.line == item.kind.name();
            let below = item.known.more(item.kind, reader::clock()).unwrap_or(match face.number {
                Number::Percent(_) if plain => "Learning how long it lasts".into(),
                _ if plain => String::new(),
                _ => face.line,
            });
            write_mid(painter, pos2(middle, rect.top() + 176.0), &below, medium(12.5), wide - 24.0, QUIET);
            if !switches {
                continue;
            }
            let (icon, words) = match item.kind {
                _ if same => (drawing(item.kind), "Show this one"),
                Device::Mouse => (Icon::Mouse, "Show the mouse"),
                Device::Headset => (Icon::Headset, "Show the headset"),
                Device::Controller => (Icon::Controller, "Show the controller"),
            };
            let last = rect.bottom() - LAST;
            ui.painter().hline(rect.left() + panes::IN..=rect.right(), last, Stroke::new(1.0, white(11)));
            let (answer, _) = Rows::at(ui, rect.left(), wide, last + (LAST - ROW) / 2.0).line_as(Id::unique(("show", item.id)), icon, words, None, End::Switch(shows));
            if answer.clicked() {
                self.choose_for(|kept, prefs| kept.flip(item.id, prefs));
            }
        }
        high
    }

    /// Three or more, a row each in two columns. Gives back how high they are.
    fn device_list(&mut self, ui: &egui::Ui, room: Rect, top: f32, all: &[&Item], prefs: &Prefs) -> f32 {
        const MOST: usize = 14;
        let rows = all.len().min(MOST).div_ceil(2);
        let mut panes = Panes::new(ui, room, top);
        for (at, column) in all[..all.len().min(MOST)].chunks(rows).enumerate() {
            let inside = |rows: &mut Rows<'_>| {
                for item in column {
                    self.device(rows, item, prefs);
                }
            };
            if at == 0 { panes.left("", inside) } else { panes.right("", inside) }
        }
        panes.level();
        panes.bottom() - top
    }

    fn device(&mut self, rows: &mut Rows<'_>, item: &Item, prefs: &Prefs) {
        let shows = Kept::is_on(item, prefs);
        let icon = drawing(item.kind);
        let face = item.face("");
        let how = match face.number {
            Number::Percent(p) => format!("{p}%"),
            Number::Word(word) | Number::Step(word) => word.into(),
            Number::None => face.line.clone(),
        };
        let ui = rows.ui();
        let there = motion::turn(ui.ctx(), Id::unique(("shown", item.id)), shows, motion::QUICK);
        let (answer, rect) = rows.line_as(Id::unique(("show", item.id)), icon, item.title(), Some((&how, QUIET.gamma_multiply(0.5 + 0.5 * there))), End::Switch(shows));
        if face.bolt {
            let wide = layout(ui.painter(), &how, medium(12.0), 200.0, QUIET).size().x;
            bolt(ui.painter(), pos2(rect.left() + panes::WORDS + wide + 9.0, rect.center().y + 9.5), 0.62, GREEN.gamma_multiply(there));
        }
        if answer.clicked() {
            self.choose_for(|kept, prefs| kept.flip(item.id, prefs));
        }
    }

    // ------------------------------------------------------------ the icon

    fn icon_page(&mut self, ui: &egui::Ui, room: Rect, prefs: &Prefs) {
        const HIGH: f32 = 128.0;
        let ctx = ui.ctx();
        let icons = self.icons(ctx, prefs);
        let wide = (room.width() - 36.0) / 4.0;
        let shown = 1.0 - 0.55 * motion::turn(ctx, Id::unique("dim"), !prefs.icon, motion::SMOOTH);
        for (at, style) in Style::ALL.into_iter().enumerate() {
            let rect = Rect::from_min_size(pos2(room.left() + at as f32 * (wide + 12.0), room.top() + TOP), vec2(wide, HIGH));
            let answer = press(ui, rect, Id::unique(("style", style)), style.title());
            let on = motion::turn(ctx, answer.id.with("on"), prefs.style == style && prefs.icon, motion::QUICK);
            let mut painter = ui.painter().clone();
            painter.set_opacity(ui.opacity() * shown);
            let painter = &painter;
            let rect = rect.shrink(1.5 * motion::turn(ctx, answer.id.with("down"), answer.is_pointer_button_down_on(), 0.08));
            painter.rect_filled(rect, round(14.0), CARD.lerp_to_gamma(Color32::from_rgb(0x1F, 0x2B, 0x40), on));
            glow(painter, rect, 14.0, 10, near(ctx, &answer) * (1.0 - on));
            painter.rect_stroke(rect, round(14.0), Stroke::new(1.5, BLUE.gamma_multiply(on)), egui::StrokeKind::Inside);
            focused(painter, rect, 14.0, &answer);
            // A piece of a taskbar.
            let bar = Rect::from_center_size(pos2(rect.center().x, rect.top() + 52.0), vec2(wide - 32.0, 48.0));
            painter.rect_filled(bar, round(11.0), Color32::from_black_alpha(90));
            picture(painter, bar.center(), 30.0, &icons[at], 1.0);
            for side in [-1.0, 1.0] {
                painter.rect_filled(Rect::from_center_size(bar.center() + vec2(side * 38.0, 0.0), Vec2::splat(18.0)), round(6.0), white(16));
            }
            write_mid(painter, pos2(rect.center().x, rect.bottom() - 25.0), style.title(), bold(13.5), wide, TEXT);
            if answer.clicked() {
                // Whoever picks how it looks wants to see it.
                self.choose(|prefs| (prefs.style, prefs.icon) = (style, true));
            }
        }
        let mut panes = Panes::new(ui, room, room.top() + TOP + HIGH + GAP);
        panes.left("Icon", |rows| {
            // The way back, as there's nothing to click any more.
            let under = (!prefs.icon).then_some(("Open Charge again to get back here", QUIET));
            if rows.line(Icon::Ring, "On the taskbar", under, End::Switch(prefs.icon)).0.clicked() {
                self.choose(|prefs| prefs.icon ^= true);
            }
            // With only one, or with both, there's nothing to choose.
            let there = prefs.icon && prefs.style != Style::Both && self.reader.kept.lock().unwrap().has_both(prefs);
            rows.now_and_then("follow", there, |rows| {
                let words = Follow::ALL.map(Follow::title);
                if let Some(at) = rows.choose(Icon::Battery, "Shows", &words, Some(place_of(&Follow::ALL, &prefs.follow))) {
                    self.choose(|prefs| prefs.follow = Follow::ALL[at]);
                }
            });
        });
        panes.right("Colours", |rows| {
            if let Some(at) = percents(rows, Icon::Drop, "Amber below", &AMBERS, prefs.amber) {
                self.choose(|prefs| prefs.amber = at);
            }
            if let Some(at) = percents(rows, Icon::Drop, "Red below", &REDS, prefs.red) {
                self.choose(|prefs| prefs.red = at);
            }
        });
    }

    /// The icon in each style as it'd be now. With levels of its own as long as there are none.
    fn icons(&mut self, ctx: &egui::Context, prefs: &Prefs) -> Vec<TextureHandle> {
        let mut kept = self.reader.kept.lock().unwrap().clone();
        for (kind, usual) in [(Device::Mouse, 74), (Device::Headset, 38)] {
            if Kept::lowest(&Kept::of(&kept.shown(prefs), kind)).is_none() {
                let mut known = Known::default();
                known.last = Some(usual);
                kept.devices.push(Item { id: u32::MAX, ..Item::new(kind, "", "", known) });
            }
        }
        let size = (30.0 * ctx.pixels_per_point()).round() as usize;
        let what = (size, prefs.clone(), kept.devices.clone());
        let Some(settings) = &mut self.settings else { return Vec::new() };
        if let Some((_, icons)) = settings.icons.as_ref().filter(|(was, _)| *was == what) {
            return icons.clone();
        }
        let icons: Vec<_> = Style::ALL.map(|style| square(ctx, size, &ring::tray(size, &kept, &Prefs { style, ..prefs.clone() }))).into();
        settings.icons = Some((what, icons.clone()));
        icons
    }

    // ------------------------------------------------------------ messages

    fn messages_page(&mut self, ui: &egui::Ui, room: Rect, prefs: &Prefs) {
        const HIGH: f32 = 116.0;
        let ctx = ui.ctx();
        let painter = ui.painter();
        let rect = Rect::from_min_size(pos2(room.left(), room.top() + TOP), vec2(room.width(), HIGH));
        coloured(painter, rect, 14.0, ORANGE);
        // What one looks like.
        let there = motion::turn(ctx, Id::unique("message"), prefs.low, motion::QUICK);
        let note = Rect::from_min_size(rect.min + vec2(22.0, (HIGH - super::card::SIZE.y) / 2.0), super::card::SIZE);
        // It hops when it's tried.
        let hop = motion::run(ctx, Id::unique("hop"), 0.36).map_or(0.0, |gone| (std::f32::consts::PI * motion::ease(gone / 0.36)).sin());
        let note = note.translate(vec2(0.0, -motion::near(ctx, 6.0 * hop)));
        look::sheet(painter, note);
        let told = Told { id: u32::MAX, kind: Device::Mouse, label: "Mouse".into(), percent: prefs.low_at, step: None, what: News::Low };
        super::card::face(ctx, painter, note, &told, (prefs.amber, prefs.red), 1.0, 0.0, 0.4 + 0.6 * there);
        let wide = button_width(ui, "Try it", false);
        let button_at = Rect::from_min_size(pos2(rect.right() - 20.0 - wide, rect.center().y - 17.0), vec2(wide, 34.0));
        if button(ui, button_at, Id::unique("try"), "Try it", None, true) {
            motion::begin(ctx, Id::unique("hop"));
            reader::show(&told, prefs, |told| Some(told.clone()));
        }

        let mut panes = Panes::new(ui, room, room.top() + TOP + HIGH + GAP);
        panes.left("Low", |rows| {
            let mut on = prefs.low;
            if rows.switch(Icon::Battery, "Low battery", &mut on) {
                self.choose(|prefs| prefs.low = on);
            }
            // Without that message there's nothing to come back to.
            rows.now_and_then("low", prefs.low, |rows| {
                if let Some(at) = percents(rows, Icon::Bell, "Tell me at", &LOWS, prefs.low_at) {
                    self.choose_for(|kept, prefs| {
                        prefs.low_at = at;
                        kept.put_off(prefs);
                    });
                }
                let mut again = prefs.again;
                if rows.switch(Icon::Again, "Remind me again at 5%", &mut again) {
                    self.choose(|prefs| prefs.again = again);
                }
            });
        });
        panes.right("Full", |rows| {
            let mut on = prefs.full;
            if rows.switch(Icon::Bolt, "Battery is full", &mut on) {
                self.choose(|prefs| prefs.full = on);
            }
        });
    }

    // ------------------------------------------------------------ general

    fn general_page(&mut self, ui: &egui::Ui, room: Rect, prefs: &Prefs) {
        const HIGH: f32 = 84.0;
        let painter = ui.painter();
        let rect = Rect::from_min_size(pos2(room.left(), room.top() + TOP), vec2(room.width(), HIGH));
        coloured(painter, rect, 14.0, BLUE);
        let tile = Rect::from_min_size(rect.min + vec2(17.0, 17.0), Vec2::splat(50.0));
        painter.rect_filled(tile, round(14.0), Color32::from_black_alpha(95));
        draw(painter, tile.center(), Icon::Again, 27.0, 1.5, BLUE.lerp_to_gamma(Color32::WHITE, 0.55));
        let left = pos2(tile.right() + 15.0, rect.center().y);
        let every = if prefs.every == 1 { "Every minute".to_owned() } else { format!("Every {} minutes", prefs.every) };
        write(painter, left - vec2(0.0, 10.5), &self.checked(), bold(17.0), 330.0, TEXT);
        write(painter, left + vec2(0.0, 11.5), &every, medium(13.0), 330.0, white(176));
        let wide = button_width(ui, "Check now", false);
        if button(ui, Rect::from_min_size(pos2(rect.right() - 20.0 - wide, rect.center().y - 17.0), vec2(wide, 34.0)), Id::unique("check"), "Check now", None, true) {
            self.reader.ask_again();
        }

        let mut panes = Panes::new(ui, room, room.top() + TOP + HIGH + GAP);
        panes.left(NAME, |rows| {
            if rows.line(Icon::Windows, "Start with Windows", None, End::Switch(self.along)).0.clicked() {
                self.flip_along();
            }
            let mut on = prefs.sound;
            if rows.switch(Icon::Sound, "Sounds", &mut on) {
                self.choose(|prefs| prefs.sound = on);
            }
        });
        panes.right("Checking", |rows| {
            let words = EVERY.map(|minutes| format!("{minutes} min"));
            if let Some(at) = rows.choose(Icon::Clock, "Check every", &words.each_ref().map(String::as_str), Some(place_of(&EVERY, &prefs.every))) {
                self.choose(|prefs| prefs.every = EVERY[at]);
            }
        });
        panes.level();
        panes.left("", |rows| {
            let sure = self.settings.as_ref().is_some_and(|settings| settings.sure);
            let end = if sure { End::Says("Press again") } else { End::More("") };
            let pressed = rows.line(Icon::Again, "Reset settings", None, end).0.clicked();
            if pressed && let Some(settings) = &mut self.settings {
                settings.sure = !sure;
            }
            if pressed && sure {
                let kept = self.choose_for(|kept, prefs| {
                    *prefs = Prefs::default();
                    kept.devices.iter_mut().for_each(|item| item.hidden = false);
                });
                self.updates.reset();
                if kept {
                    self.say("Every setting is reset".into(), false);
                }
            } else if pressed {
                self.click();
            }
        });
    }

    /// When both were last asked. It looks again by itself once that has become wrong.
    fn checked(&self) -> String {
        let Some(gone) = self.reader.asked().map(|at| reader::clock().saturating_sub(at)) else { return "Checking".into() };
        self.ctx.request_repaint_after(Duration::from_secs(60 - gone % 60));
        if gone < 60 { "Checked just now".into() } else { format!("Checked {} min ago", gone / 60) }
    }

    pub(super) fn flip_along(&mut self) {
        // A test leaves Windows as it is.
        if cfg!(test) {
            self.along ^= true;
        } else {
            if let Err(why) = platform::set_starts_with_windows(!self.along) {
                self.problem = true;
                self.say(if popup::store::from_store() { why } else { "Windows refused that".into() }, true);
            }
            self.along = platform::starts_with_windows();
        }
        self.click();
    }

    // ------------------------------------------------------------ about

    fn about_page(&mut self, ui: &egui::Ui, room: Rect, prefs: &Prefs) {
        let painter = ui.painter();
        // From the Store there's no switch at the bottom, so the rest is a little lower.
        let store = notice::from_store();
        let middle = pos2(room.center().x, if store { room.top() + 190.0 } else { (room.top() + 160.0).min(room.bottom() - 366.0) });
        picture(painter, middle, 92.0, &logo(ui.ctx()), 1.0);
        write_mid(painter, middle + vec2(0.0, 74.0), NAME, bold(22.0), 200.0, TEXT);
        write_mid(painter, middle + vec2(0.0, 98.0), &format!("Version {VERSION}"), medium(13.0), 200.0, QUIET);
        let least = |kind: Device| {
            let kept = self.reader.kept.lock().unwrap();
            Kept::of(&kept.shown(prefs), kind).iter().filter_map(|item| item.hours()).min()
        };
        let hours = |kind: Device| least(kind).map_or_else(|| "Learning".to_owned(), |hours| if hours == 0 { "Under 1 h".into() } else { format!("{hours} h") });
        let every = format!("{} min", prefs.every);
        let tiles = [(Icon::Mouse, hours(Device::Mouse), "Mouse time left"), (Icon::Headset, hours(Device::Headset), "Headset time left"), (Icon::Clock, every, "Between checks")];
        const WIDE: f32 = 132.0;
        let left = room.center().x - (3.0 * WIDE + 20.0) / 2.0;
        if notice::has_card(&self.updates) {
            notice::card(ui, Rect::from_min_size(pos2(left, middle.y + 132.0), vec2(3.0 * WIDE + 20.0, 104.0)), &self.updates, NAME);
        } else {
            for (at, (icon, number, words)) in tiles.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(left + at as f32 * (WIDE + 10.0), middle.y + 132.0), vec2(WIDE, 104.0));
                card(painter, rect);
                sign(painter, rect.min + vec2(27.0, 27.0), icon, 18.0, ICON);
                write(painter, rect.min + vec2(14.0, 62.0), &number, bold(17.0), WIDE - 28.0, TEXT);
                write(painter, rect.min + vec2(14.0, 83.0), words, medium(12.5), WIDE - 28.0, QUIET);
            }
        }
        if !store && notice::switches(ui, Rect::from_min_size(pos2(left, middle.y + 248.0), vec2(3.0 * WIDE + 20.0, notice::SWITCHES)), &self.updates, "While it’s closed") {
            self.click();
        }
    }

    // ------------------------------------------------------------ a word at the bottom

    fn say(&mut self, words: String, bad: bool) {
        self.toast = Some((words, bad, Instant::now()));
    }

    fn draw_toast(&mut self, ui: &egui::Ui, area: Rect) {
        let Some((words, bad, since)) = &self.toast else { return };
        let long = if *bad { 5.0 } else { 2.2 };
        let gone = since.elapsed().as_secs_f32();
        if gone > long {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_secs_f32((long - 0.2 - gone).max(0.016)));
        let there = if motion::calm() { 1.0 } else { motion::ease(gone / 0.14).min((long - gone) / 0.2).clamp(0.0, 1.0) };
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(there);
        let galley = layout(&painter, words, bold(13.0), area.width() - 56.0, if *bad { WARM } else { TEXT });
        let size = galley.size() + vec2(30.0, 17.0);
        let rect = Rect::from_center_size(pos2(area.center().x, area.bottom() - 14.0 - size.y / 2.0 + 4.0 * (1.0 - there)), size);
        painter.add(look::SHADOW.as_shape(rect, round(12.0)));
        painter.rect(rect, round(12.0), RAISED, Stroke::new(1.0, white(26)), egui::StrokeKind::Inside);
        painter.galley(rect.center() - galley.size() / 2.0, galley, TEXT);
    }
}

/// Charge's own picture.
pub fn logo(ctx: &egui::Context) -> TextureHandle {
    let id = Id::unique("logo");
    ctx.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")).unwrap_or_default();
        let made = square(ctx, icon.width as usize, &icon.rgba);
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    })
}
