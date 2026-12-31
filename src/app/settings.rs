//! The settings: an ordinary window with a sidebar.

use super::*;
use charge::{
    icons::Icon,
    keep::{Item, Known, News, Told},
    prefs::{AMBERS, EVERY, Follow, LOWS, Prefs, REDS, Style},
    sounds::Sound,
};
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
/// Where pages begin, under their title.
const TOP: f32 = 66.0;
const LINE: f32 = 46.0;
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
    advanced: bool,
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
        Self { section, advanced: false, sure: false, icons: None }
    }
}

/// What's at the right of a line on a card.
enum End<'a> {
    Switch(bool),
    More,
    /// Words next to each other, and which of them counts.
    Choice(&'a [String], usize),
}

/// One line of a card. Gives back what was chosen, or nought for a press.
fn line(ui: &egui::Ui, rect: Rect, icon: Icon, colour: Color32, words: &str, end: End<'_>, below: bool) -> Option<usize> {
    line_of(ui, Id::unique(("line", words)), rect, icon, colour, words, rect.width() * 0.55, end, below)
}

/// The same for one of several that may say the same, with this much room for the words.
#[allow(clippy::too_many_arguments)]
fn line_of(ui: &egui::Ui, id: Id, rect: Rect, icon: Icon, colour: Color32, words: &str, wide: f32, end: End<'_>, below: bool) -> Option<usize> {
    let painter = ui.painter();
    if below {
        painter.hline(rect.left() + 14.0..=rect.right(), rect.top(), Stroke::new(1.0, white(14)));
    }
    let answer = (!matches!(end, End::Choice(..))).then(|| {
        let answer = ui.interact(rect, id, Sense::click());
        answer.widget_info(|| match end {
            End::Switch(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, words),
            _ => egui::WidgetInfo::labeled(egui::Role::Button, true, words),
        });
        glow(painter, rect.shrink(4.0), 9.0, 12, near(ui.ctx(), &answer));
        focused(painter, rect.shrink(4.0), 9.0, &answer);
        answer
    });
    badge(painter, rect.left_center() + vec2(25.0, 0.0), icon, colour, 26.0);
    write(painter, rect.left_center() + vec2(50.0, 0.0), words, medium(14.0), wide, TEXT);
    let right = rect.right_center() - vec2(13.0, 0.0);
    match (end, &answer) {
        (End::Switch(on), Some(answer)) => toggle(ui, right - vec2(17.0, 0.0), answer.id, on),
        (End::More, Some(answer)) => draw(painter, right - vec2(5.0, 0.0), Icon::Right, 14.0, 1.6, QUIET.lerp_to_gamma(TEXT, near(ui.ctx(), answer))),
        (End::Choice(all, on), _) => return segments(ui, right, words, &all.iter().map(String::as_str).collect::<Vec<_>>(), on),
        _ => {}
    }
    answer.filter(|answer| answer.clicked()).map(|_| 0)
}

/// Its drawing and its colour on a line.
fn drawing(kind: Device) -> (Icon, Color32) {
    match kind {
        Device::Mouse => (Icon::Mouse, BLUE),
        Device::Headset => (Icon::Headset, VIOLET),
        Device::Controller => (Icon::Controller, ORANGE),
    }
}

fn percents(all: &[u8]) -> Vec<String> {
    all.iter().map(|p| format!("{p}%")).collect()
}

fn place_of<T: PartialEq>(all: &[T], one: &T) -> usize {
    all.iter().position(|other| other == one).unwrap_or(0)
}

fn row(room: Rect, top: f32, at: usize) -> Rect {
    Rect::from_min_size(pos2(room.left(), top + at as f32 * LINE), vec2(room.width(), LINE))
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
        write(page.painter(), pos2(inner.left(), inner.top() + 33.0), title, bold(20.0), 330.0, TEXT);
        match section {
            Section::Devices => self.devices_page(&page, inner, &prefs),
            Section::Icon => self.icon_page(&page, inner, &prefs),
            Section::Messages => self.messages_page(&page, inner, &prefs),
            Section::General => self.general_page(&page, inner, &prefs),
            Section::About => self.about_page(&page, inner, &prefs),
        }
        let escape = ctx.input(|i| i.key_pressed(Key::Escape)) && !self.settings.as_mut().is_some_and(|settings| std::mem::take(&mut settings.sure));
        if icon_button(ui, pos2(all.right() - 28.0, 33.0), 30.0, Icon::Cross, "Close").clicked() || escape {
            self.close();
        }
        self.draw_toast(ui, all);
    }

    fn sidebar(&mut self, ui: &egui::Ui, side: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        painter.rect_filled(side, 0.0, BAR);
        painter.vline(side.right() - 0.5, side.y_range(), Stroke::new(1.0, white(14)));
        write(painter, pos2(18.0, 33.0), NAME, bold(16.0), 100.0, TEXT);
        let place = |top: f32| Rect::from_min_size(pos2(10.0, top), vec2(SIDE - 21.0, 34.0));
        let now = self.settings.as_ref().map(|settings| settings.section);
        let rows = [
            (Section::Devices, 61.0, Icon::Battery, LEAF, "Devices"),
            (Section::Icon, 97.0, Icon::Ring, VIOLET, "Taskbar icon"),
            (Section::Messages, 133.0, Icon::Bell, ORANGE, "Messages"),
            (Section::General, 169.0, Icon::Sliders, GREY, "General"),
            (Section::About, side.bottom() - 44.0, Icon::Info, GREY, "About"),
        ];
        for (section, top, icon, colour, words) in rows {
            let rect = place(top);
            let answer = press(ui, rect, Id::unique(("section", section)), words);
            let on = motion::turn(&ctx, answer.id.with("on"), now == Some(section), motion::QUICK);
            glow(painter, rect, 9.0, 26, on.max(0.45 * near(&ctx, &answer)));
            focused(painter, rect, 9.0, &answer);
            badge(painter, rect.left_center() + vec2(20.0, 0.0), icon, colour, 22.0);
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

    /// The card with the switch for what's rarely needed, and room for that many lines. Gives back how much of them is there.
    fn advanced(&mut self, ui: &egui::Ui, room: Rect, top: f32, lines: usize) -> f32 {
        let Some(settings) = &mut self.settings else { return 0.0 };
        let there = motion::turn(ui.ctx(), Id::unique(("advanced", settings.section)), settings.advanced, motion::SMOOTH);
        card(ui.painter(), Rect::from_min_size(pos2(room.left(), top), vec2(room.width(), LINE * (1.0 + lines as f32 * there))));
        if line(ui, row(room, top, 0), Icon::Sliders, GREY, "Advanced options", End::Switch(settings.advanced), false).is_some() {
            settings.advanced ^= true;
            settings.sure = false;
            let open = settings.advanced;
            self.click();
            return if open { there } else { 0.0 };
        }
        if settings.advanced { there } else { 0.0 }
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
        } + 12.0;
        card(ui.painter(), Rect::from_min_size(pos2(room.left(), top), vec2(room.width(), 2.0 * LINE)));
        if line(ui, row(room, top, 0), Icon::Clock, TEAL, "Always show the time left", End::Switch(prefs.time_left), false).is_some() {
            self.choose(|prefs| prefs.time_left ^= true);
        }
        if line(ui, row(room, top, 1), Icon::Battery, LEAF, "Something missing? Tell us", End::More, true).is_some() {
            self.click();
            #[cfg(not(test))]
            platform::open_page(&charge::report::address(VERSION, &hidapi::HidApi::new().map(|api| charge::report::plugged(&api)).unwrap_or_default()));
        }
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
        // One alone can't be switched off, only back on.
        let switches = all.len() > 1 || !Kept::is_on(all[0], prefs);
        let high = if switches { 262.0 } else { 262.0 - LINE + 4.0 };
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
                _ if same => (drawing(item.kind).0, "Show this one"),
                Device::Mouse => (Icon::Mouse, "Show the mouse"),
                Device::Headset => (Icon::Headset, "Show the headset"),
                Device::Controller => (Icon::Controller, "Show the controller"),
            };
            let last = Rect::from_min_max(pos2(rect.left(), rect.bottom() - LINE), rect.max);
            if line_of(ui, Id::unique(("show", item.id)), last, icon, BLUE, words, rect.width() * 0.55, End::Switch(shows), true).is_some() {
                self.choose_for(|kept, prefs| kept.flip(item.id, prefs));
            }
        }
        high
    }

    /// Three or more, a line each. Gives back how high it is.
    fn device_list(&mut self, ui: &egui::Ui, room: Rect, top: f32, all: &[&Item], prefs: &Prefs) -> f32 {
        let across = if all.len() > 7 { 2 } else { 1 };
        let rows = all.len().div_ceil(across);
        let wide = (room.width() - 12.0 * (across - 1) as f32) / across as f32;
        for (at, item) in all.iter().take(7 * across).enumerate() {
            let (column, place) = (at / rows, at % rows);
            let column = Rect::from_min_size(pos2(room.left() + column as f32 * (wide + 12.0), top), vec2(wide, rows as f32 * LINE));
            if place == 0 {
                card(ui.painter(), column);
            }
            let rect = row(column, top, place);
            let shows = Kept::is_on(item, prefs);
            let (icon, colour) = drawing(item.kind);
            let face = item.face("");
            let how = match face.number {
                Number::Percent(p) => format!("{p}%"),
                Number::Word(word) | Number::Step(word) => word.into(),
                Number::None => face.line.clone(),
            };
            let there = motion::turn(ui.ctx(), Id::unique(("shown", item.id)), shows, motion::QUICK);
            let galley = layout(ui.painter(), &how, medium(13.0), 90.0, QUIET.gamma_multiply(0.35 + 0.65 * there));
            let right = rect.right_center() - vec2(62.0, 0.0);
            let left = right.x - galley.size().x;
            // In two columns a long name would run into that.
            let wide = (left - if face.bolt { 27.0 } else { 9.0 } - rect.left() - 50.0).min(rect.width() * 0.55);
            let pressed = line_of(ui, Id::unique(("show", item.id)), rect, icon, colour, item.title(), wide, End::Switch(shows), place > 0).is_some();
            if face.bolt {
                bolt(ui.painter(), pos2(left - 9.0, right.y), 0.72, GREEN.gamma_multiply(there));
            }
            ui.painter().galley(pos2(motion::near(ui.ctx(), left), motion::near(ui.ctx(), right.y - galley.size().y / 2.0)), galley, TEXT);
            if pressed {
                self.choose_for(|kept, prefs| kept.flip(item.id, prefs));
            }
        }
        rows as f32 * LINE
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
            painter.rect_filled(rect, round(14.0), CARD.lerp_to_gamma(Color32::from_rgb(0x2B, 0x27, 0x3D), on));
            glow(painter, rect, 14.0, 10, near(ctx, &answer) * (1.0 - on));
            painter.rect_stroke(rect, round(14.0), Stroke::new(1.5, VIOLET.gamma_multiply(on)), egui::StrokeKind::Inside);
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
        let mut top = room.top() + TOP + HIGH + 12.0;
        // With only one, or with both, there's nothing to choose.
        let there = motion::turn(ctx, Id::unique("follow"), prefs.icon && prefs.style != Style::Both && self.reader.kept.lock().unwrap().has_both(prefs), motion::SMOOTH);
        let without = motion::turn(ctx, Id::unique("without"), !prefs.icon, motion::SMOOTH);
        let second = there.max(without);
        card(ui.painter(), Rect::from_min_size(pos2(room.left(), top), vec2(room.width(), LINE * (1.0 + second))));
        if line(ui, row(room, top, 0), Icon::Ring, VIOLET, "On the taskbar", End::Switch(prefs.icon), false).is_some() {
            self.choose(|prefs| prefs.icon ^= true);
        }
        let rect = row(room, top, 1);
        if without > 0.0 {
            // The way back, as there's nothing to click any more.
            write(fade(ui, rect, without).painter(), rect.left_center() + vec2(50.0, 0.0), "Open Charge again to get back here", medium(13.0), 400.0, QUIET);
        }
        if there > 0.0 {
            let words = Follow::ALL.map(|follow| follow.title().to_owned());
            if let Some(at) = line(&fade(ui, rect, there * there), rect, Icon::Battery, LEAF, "Shows", End::Choice(&words, place_of(&Follow::ALL, &prefs.follow)), true).filter(|_| prefs.icon) {
                self.choose(|prefs| prefs.follow = Follow::ALL[at]);
            }
        }
        top += LINE * (1.0 + second) + 12.0;
        let more = self.advanced(ui, room, top, 2);
        if more > 0.0 {
            let part = &fade(ui, ui.clip_rect(), more);
            if let Some(at) = line(part, row(room, top, 1), Icon::Drop, look::AMBER.lerp_to_gamma(Color32::BLACK, 0.12), "Amber below", End::Choice(&percents(&AMBERS), place_of(&AMBERS, &prefs.amber)), true) {
                self.choose(|prefs| prefs.amber = AMBERS[at]);
            }
            if let Some(at) = line(part, row(room, top, 2), Icon::Drop, RED, "Red below", End::Choice(&percents(&REDS), place_of(&REDS, &prefs.red)), true) {
                self.choose(|prefs| prefs.red = REDS[at]);
            }
        }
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
        if button(ui, button_at, Id::unique("try"), "Try it", None, Kind::Main, true) {
            motion::begin(ctx, Id::unique("hop"));
            reader::show(&told, prefs, |told| Some(told.clone()));
        }

        let top = room.top() + TOP + HIGH + 12.0;
        let at = motion::turn(ctx, Id::unique("low lines"), prefs.low, motion::SMOOTH);
        // The others make room for how low it has to be.
        card(painter, Rect::from_min_size(pos2(room.left(), top), vec2(room.width(), LINE * (2.0 + at))));
        if line(ui, row(room, top, 0), Icon::Battery, ORANGE, "Low battery", End::Switch(prefs.low), false).is_some() {
            self.choose(|prefs| prefs.low ^= true);
        }
        if at > 0.0 {
            let part = fade(ui, ui.clip_rect(), at * at);
            if let Some(at) = line(&part, row(room, top, 1), Icon::Bell, RED, "Tell me at", End::Choice(&percents(&LOWS), place_of(&LOWS, &prefs.low_at)), true).filter(|_| prefs.low) {
                self.choose_for(|kept, prefs| {
                    prefs.low_at = LOWS[at];
                    kept.put_off(prefs);
                });
            }
        }
        let under = top + LINE * at;
        if line(ui, row(room, under, 1), Icon::Bolt, LEAF, "Battery is full", End::Switch(prefs.full), true).is_some() {
            self.choose(|prefs| prefs.full ^= true);
        }
        let top = under + 2.0 * LINE + 12.0;
        if at <= 0.0 {
            return;
        }
        // Without the first message there's nothing to come back to.
        let ui = &fade(ui, ui.clip_rect(), at);
        let more = self.advanced(ui, room, top, 1);
        if more > 0.0 && line(&fade(ui, ui.clip_rect(), more), row(room, top, 1), Icon::Again, VIOLET, "Remind me again at 5%", End::Switch(prefs.again), true).is_some() {
            self.choose(|prefs| prefs.again ^= true);
        }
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
        if button(ui, Rect::from_min_size(pos2(rect.right() - 20.0 - wide, rect.center().y - 17.0), vec2(wide, 34.0)), Id::unique("check"), "Check now", None, Kind::Main, true) {
            self.reader.ask_again();
        }

        let mut top = room.top() + TOP + HIGH + 12.0;
        card(painter, Rect::from_min_size(pos2(room.left(), top), vec2(room.width(), 3.0 * LINE)));
        if line(ui, row(room, top, 0), Icon::Windows, BLUE, "Start with Windows", End::Switch(self.along), false).is_some() {
            self.flip_along();
        }
        let words = EVERY.map(|minutes| format!("{minutes} min"));
        if let Some(at) = line(ui, row(room, top, 1), Icon::Clock, TEAL, "Check every", End::Choice(&words, place_of(&EVERY, &prefs.every)), true) {
            self.choose(|prefs| prefs.every = EVERY[at]);
        }
        if line(ui, row(room, top, 2), Icon::Sound, PINK, "Sounds", End::Switch(prefs.sound), true).is_some() {
            self.choose(|prefs| prefs.sound ^= true);
        }
        top += 3.0 * LINE + 12.0;
        let more = self.advanced(ui, room, top, 1);
        if more <= 0.0 {
            return;
        }
        let part = &fade(ui, ui.clip_rect(), more);
        let rect = row(room, top, 1);
        if self.settings.as_ref().is_some_and(|settings| settings.sure) {
            part.painter().hline(rect.left() + 14.0..=rect.right(), rect.top(), Stroke::new(1.0, white(14)));
            badge(part.painter(), rect.left_center() + vec2(25.0, 0.0), Icon::Again, RED, 26.0);
            write(part.painter(), rect.left_center() + vec2(50.0, 0.0), "Reset every setting?", medium(14.0), 300.0, TEXT);
            let yes = button_width(part, "Reset", false);
            let yes = Rect::from_min_size(pos2(rect.right() - 13.0 - yes, rect.center().y - 15.0), vec2(yes, 30.0));
            let no = button_width(part, "Cancel", false);
            let no = Rect::from_min_size(pos2(yes.left() - 8.0 - no, yes.top()), vec2(no, 30.0));
            let sure = button(part, yes, Id::unique("yes"), "Reset", None, Kind::Danger, true);
            if button(part, no, Id::unique("no"), "Cancel", None, Kind::Quiet, true) || sure {
                self.settings.as_mut().expect("it's being drawn").sure = false;
            }
            if sure {
                let kept = self.choose_for(|kept, prefs| {
                    *prefs = Prefs::default();
                    kept.devices.iter_mut().for_each(|item| item.hidden = false);
                });
                self.updates.turn(false);
                if kept {
                    self.say("Every setting is reset".into(), false);
                }
            }
        } else if line(part, rect, Icon::Again, RED, "Reset every setting", End::More, true).is_some() {
            self.settings.as_mut().expect("it's being drawn").sure = true;
        }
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
            if platform::set_starts_with_windows(!self.along).is_err() {
                self.problem = true;
                self.say("Windows refused that".into(), true);
            }
            self.along = platform::starts_with_windows();
        }
        self.click();
    }

    // ------------------------------------------------------------ about

    fn about_page(&mut self, ui: &egui::Ui, room: Rect, prefs: &Prefs) {
        let painter = ui.painter();
        let middle = pos2(room.center().x, room.top() + 160.0);
        picture(painter, middle, 92.0, &logo(ui.ctx()), 1.0);
        write_mid(painter, middle + vec2(0.0, 74.0), NAME, bold(22.0), 200.0, TEXT);
        write_mid(painter, middle + vec2(0.0, 98.0), &format!("Version {VERSION}"), medium(13.0), 200.0, QUIET);
        let least = |kind: Device| {
            let kept = self.reader.kept.lock().unwrap();
            Kept::of(&kept.shown(prefs), kind).iter().filter_map(|item| item.hours()).min()
        };
        let hours = |kind: Device| least(kind).map_or_else(|| "Learning".to_owned(), |hours| if hours == 0 { "Under 1 h".into() } else { format!("{hours} h") });
        let every = format!("{} min", prefs.every);
        let tiles = [(Icon::Mouse, BLUE, hours(Device::Mouse), "Mouse time left"), (Icon::Headset, VIOLET, hours(Device::Headset), "Headset time left"), (Icon::Clock, TEAL, every, "Between checks")];
        const WIDE: f32 = 132.0;
        let left = room.center().x - (3.0 * WIDE + 20.0) / 2.0;
        if notice::has_card(&self.updates) {
            notice::card(ui, Rect::from_min_size(pos2(left, middle.y + 132.0), vec2(3.0 * WIDE + 20.0, 104.0)), &self.updates, NAME);
        } else {
            for (at, (icon, colour, number, words)) in tiles.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(left + at as f32 * (WIDE + 10.0), middle.y + 132.0), vec2(WIDE, 104.0));
                card(painter, rect);
                badge(painter, rect.min + vec2(27.0, 27.0), icon, colour, 26.0);
                write(painter, rect.min + vec2(14.0, 62.0), &number, bold(17.0), WIDE - 28.0, TEXT);
                write(painter, rect.min + vec2(14.0, 83.0), words, medium(12.5), WIDE - 28.0, QUIET);
            }
        }
        if notice::switch(ui, Rect::from_min_size(pos2(left, middle.y + 248.0), vec2(3.0 * WIDE + 20.0, notice::SWITCH)), &self.updates) {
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
