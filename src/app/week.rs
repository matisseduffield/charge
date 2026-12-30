//! One device by itself: how its battery went over the last seven days.

use super::*;
use charge::week::{DAYS, letters};
use egui::{Mesh, epaint::Vertex};
use parts::*;

/// How high its sheet is.
pub const HIGH: f32 = 212.0;

fn drawing() -> Id {
    Id::unique("drawing the week")
}

fn coming() -> Id {
    Id::unique("week coming")
}

impl App {
    pub(super) fn show_week(&mut self, id: u32) {
        self.page = Page::Week(id);
        motion::begin(&self.ctx, coming());
        motion::begin(&self.ctx, drawing());
        self.click();
    }

    /// Back to the rings, which are full already.
    pub(super) fn leave_week(&mut self) {
        self.page = Page::Rings;
        self.click();
    }

    pub(super) fn week(&mut self, ui: &mut egui::Ui, sheet: Rect, id: u32) {
        let prefs = self.reader.prefs.lock().unwrap().clone();
        let kept = self.reader.kept.lock().unwrap().clone();
        let all = kept.shown(&prefs);
        let Some(item) = all.iter().find(|item| item.id == id) else {
            // It was forgotten or switched off meanwhile.
            self.page = Page::Rings;
            ui.ctx().request_repaint();
            return;
        };
        let ctx = ui.ctx().clone();
        let come = motion::run(&ctx, coming(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH));
        // The rings are gone at once, so from nothing it would blink.
        ui.multiply_opacity(0.5 + 0.5 * come);
        let turns = (prefs.amber, prefs.red);
        let (face, label) = (item.face(&Kept::label(item, &all)), Kept::label(item, &all));
        let tone = colour(&ctx, id, item.known.last.unwrap_or(100), turns);
        let awake = TEXT.gamma_multiply(if face.awake { 1.0 } else { 0.42 });

        let top = sheet.top() + 27.0;
        let back = icon_button(ui, pos2(sheet.left() + 23.0, top), 30.0, Icon::Left, "Back").clicked();
        let painter = ui.painter();
        drawn(painter, item.kind, pos2(sheet.left() + 51.0, top), 0.8, awake);
        let said = item.known.said().filter(|_| face.number != Number::None);
        let mut right = sheet.right() - 20.0;
        if let Some(said) = said {
            let galley = layout(painter, &said, bold(19.0), 90.0, tone.gamma_multiply(if face.awake { 1.0 } else { 0.6 }));
            right -= galley.size().x;
            painter.galley(pos2(motion::near(&ctx, right), motion::near(&ctx, top - galley.size().y / 2.0)), galley, TEXT);
            right -= 9.0;
        }
        if face.bolt {
            bolt(painter, pos2(right - 4.0, top), 0.85, GREEN);
            right -= 16.0;
        }
        write(painter, pos2(sheet.left() + 69.0, top), &label, bold(14.0), right - sheet.left() - 69.0, TEXT);

        let card = Rect::from_min_size(sheet.min + vec2(MARGIN, 50.0), vec2(WIDTH - 2.0 * MARGIN, 122.0));
        painter.rect_filled(card, 13.0, white(10));
        let place = Rect::from_min_max(card.min + vec2(14.0, 14.0), card.max - vec2(14.0, 32.0));
        let (now, east) = (reader::clock(), self.reader.east());
        let line = item.known.week.line(now, east);
        // Without a line there are words in the middle.
        for part in [0.0, 0.5, 1.0].into_iter().filter(|part| *part != 0.5 || !line.is_empty()) {
            painter.hline(place.x_range(), motion::near(&ctx, place.top() + part * place.height()), Stroke::new(1.0, white(17)));
        }
        let wide = place.width() / DAYS as f32;
        for (at, letter) in letters(now, east).into_iter().enumerate() {
            let ink = if at as u64 == DAYS - 1 { TEXT } else { QUIET.gamma_multiply(0.75) };
            write_mid(painter, pos2(place.left() + (at as f32 + 0.5) * wide, card.bottom() - 15.0), letter, medium(11.0), wide, ink);
        }
        // It's drawn from the left, like a ring fills up.
        let far = if self.unseen { 0.0 } else { motion::run(&ctx, drawing(), FILLING).map_or(1.0, |gone| motion::ease(gone / FILLING)) };
        if line.is_empty() {
            write_mid(painter, place.center(), "No level yet", medium(12.5), place.width(), QUIET);
        } else {
            graph(painter, place, &until(&line, far), tone);
        }

        let mut words = Vec::new();
        if face.awake {
            words.extend(item.known.more(item.kind, now).filter(|_| item.hours().is_some()));
        } else if item.known.last.is_some() && item.known.at > 0 {
            words.push(format!("Seen {}", item.known.ago(now).to_lowercase()));
        }
        words.extend(item.known.week.words(now, east));
        if words.is_empty() {
            words.push(if item.known.now == Some(charge::Reading::On) && item.known.last.is_none() { "Shows once a game uses it" } else { "Learning how long it lasts" }.into());
        }
        let foot = sheet.bottom() - 20.0;
        write(painter, pos2(sheet.left() + 22.0, foot), &words[0], medium(12.5), 140.0 + if words.len() == 1 { 120.0 } else { 0.0 }, QUIET);
        if let Some(charged) = words.get(1) {
            let galley = layout(painter, charged, medium(12.5), 130.0, QUIET);
            painter.galley(pos2(motion::near(&ctx, sheet.right() - 22.0 - galley.size().x), motion::near(&ctx, foot - galley.size().y / 2.0)), galley, QUIET);
        }
        if back {
            self.leave_week();
        }
    }
}

/// The line as far as it's drawn by now.
fn until(line: &[(f32, f32)], far: f32) -> Vec<(f32, f32)> {
    let (from, to) = (line[0].0, line[line.len() - 1].0);
    let end = from + (to - from) * far;
    let mut some: Vec<(f32, f32)> = line.iter().copied().take_while(|(x, _)| *x <= end).collect();
    if let (Some(a), Some(b)) = (some.last().copied(), line.get(some.len()))
        && b.0 > a.0
    {
        some.push((end, a.1 + (b.1 - a.1) * (end - a.0) / (b.0 - a.0)));
    }
    some
}

fn graph(painter: &Painter, place: Rect, line: &[(f32, f32)], colour: Color32) {
    let points: Vec<Pos2> = line.iter().map(|(x, y)| pos2(place.left() + x * place.width(), place.bottom() - y / 100.0 * place.height())).collect();
    // Lit from below the line, and less the lower it is.
    let mut mesh = Mesh::default();
    for (at, point) in points.iter().enumerate() {
        for (pos, strong) in [(*point, 0.30 * (place.bottom() - point.y) / place.height()), (pos2(point.x, place.bottom()), 0.0)] {
            mesh.vertices.push(Vertex { pos, uv: egui::epaint::WHITE_UV, color: colour.gamma_multiply(strong) });
        }
        if at > 0 {
            let first = 2 * (at as u32 - 1);
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first + 1, first + 2, first + 3);
        }
    }
    painter.add(mesh);
    // Where it turns sharply one stroke ends and the next begins.
    let mut from = 0;
    for at in 1..points.len() {
        let turns = points.get(at + 1).is_none_or(|next| (points[at] - points[at - 1]).normalized().dot((*next - points[at]).normalized()) < 0.9);
        if turns {
            paint::line(painter, &points[from..=at], false, 2.2, colour);
            from = at;
        }
    }
    if let Some(end) = points.last() {
        painter.circle_filled(*end, 3.6, colour);
    }
}
