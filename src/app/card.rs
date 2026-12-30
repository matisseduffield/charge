//! What the small card by the clock says about a battery, and what it looks like.

use super::*;
use charge::keep::{News, Told};
use popup::card::Card;

/// Without the room for its shadow.
pub const SIZE: Vec2 = vec2(288.0, 72.0);

/// How long it's there once someone's there to see it.
const STAYS: Duration = Duration::from_secs(8);

pub fn words(told: &Told) -> (String, &'static str) {
    let label = &told.label;
    let title = match told.step {
        Some(charge::Step::Empty) => format!("{label} is nearly empty"),
        Some(step) => format!("{label} battery is {}", step.word().to_lowercase()),
        None => format!("{label} at {}%", told.percent),
    };
    (title, if told.what == News::Low { "Time to charge it." } else { "It can come off the cable." })
}

/// The card itself. A click on it opens the popup, where there's more.
pub fn of(told: Told, turns: (u8, u8)) -> Card {
    let (title, text) = words(&told);
    let mut begun = false;
    let draw = move |ui: &mut egui::Ui, sheet: Rect| {
        if !std::mem::replace(&mut begun, true) {
            motion::begin(ui.ctx(), filling());
        }
        let open = filled(ui.ctx(), 0, 1);
        let pressed = draw(ui, sheet, &told, turns, open);
        if pressed == Some(true) {
            platform::open_popup();
        }
        pressed.is_some()
    };
    Card { says: format!("{title}. {text}"), size: SIZE, stays: STAYS, draw: Box::new(draw) }
}

/// True if it was pressed, and what for: to see more, or to put it away.
pub fn draw(ui: &mut egui::Ui, sheet: Rect, told: &Told, turns: (u8, u8), open: f32) -> Option<bool> {
    let (ctx, painter) = (&ui.ctx().clone(), &ui.painter().clone());
    look::sheet(painter, sheet);
    let (title, text) = words(told);
    let answer = parts::press(ui, sheet, Id::unique("card"), &format!("{title}. {text}"));
    // Its cross lies on top of it, and is part of it.
    let over = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|at| sheet.contains(at));
    let lit = motion::turn(ctx, Id::unique("card pointed at"), over, motion::QUICK);
    parts::glow(painter, sheet.shrink(5.0), 10.0, 13, lit);
    face(ctx, painter, sheet, told, turns, open, 24.0 * lit, 1.0);
    // Its cross comes when it's pointed at.
    let mut part = ui.new_child(egui::UiBuilder::new().max_rect(sheet));
    part.multiply_opacity(lit);
    let away = parts::icon_button(&part, sheet.right_center() - vec2(24.0, 0.0), 26.0, Icon::Cross, "Close").clicked() || answer.secondary_clicked();
    if away { Some(false) } else { answer.clicked().then_some(true) }
}

/// The ring and the words, `less` room for them at the end.
pub fn face(ctx: &egui::Context, painter: &Painter, sheet: Rect, told: &Told, turns: (u8, u8), open: f32, less: f32, ink: f32) {
    let (title, text) = words(told);
    let at = sheet.left_center() + vec2(38.0, 0.0);
    let (radius, thick, tone) = (21.0, 4.5, colour(ctx, told.id, told.percent, turns).gamma_multiply(ink));
    paint::circle(painter, at, radius, thick, white(28).gamma_multiply(ink));
    match f32::from(told.percent) / 100.0 * open {
        full if full >= 0.995 => paint::circle(painter, at, radius, thick, tone),
        full if full > 0.004 => paint::line(painter, &paint::arc(at, radius, 0.0, full), false, thick, tone),
        _ => {}
    }
    drawn(painter, told.kind, at, 0.72, TEXT.gamma_multiply(ink));
    let left = at.x + 36.0;
    let room = sheet.right() - 14.0 - left - less;
    parts::write(painter, pos2(left, sheet.center().y - 10.0), &title, bold(14.5), room, TEXT.gamma_multiply(ink));
    parts::write(painter, pos2(left, sheet.center().y + 10.5), text, medium(13.0), room, QUIET.gamma_multiply(ink));
}
