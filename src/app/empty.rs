//! What the popup shows while there's no mouse or headset that it can ask: an empty ring for each, and a button to look again.

use super::*;
use parts::*;

/// How high its sheet is.
pub const HIGH: f32 = 218.0;

/// Shorter than this it'd only flicker.
const LEAST: Duration = Duration::from_millis(700);
/// And so long the button says that there's still nothing.
const SAID: Duration = Duration::from_millis(2500);

/// Of each kind there's one empty ring, with numbers that no device has.
pub(super) fn nothing(ui: &egui::Ui, top: Pos2, apart: f32) {
    for (kind, id, side) in [(Device::Mouse, u32::MAX, -1.0), (Device::Headset, u32::MAX - 1, 1.0)] {
        let label = kind.name().to_owned();
        let face = Face { ring: None, number: Number::Word(kind.name()), bolt: false, awake: false, line: "Not found".into() };
        ring_of(ui, &Shown { id, kind, label, face, more: None, beside: None }, top + vec2(side * apart, 0.0), 1.0, (1, 0), false);
    }
}

impl App {
    pub(super) fn is_bare(&self) -> bool {
        // Never the other way round, or two could wait for each other.
        let kept = self.reader.kept.lock().unwrap();
        kept.is_bare(&self.reader.prefs.lock().unwrap())
    }

    pub(super) fn empty(&mut self, ui: &egui::Ui, sheet: Rect) {
        nothing(ui, sheet.center_top(), 69.5);
        let place = Rect::from_center_size(pos2(sheet.center().x, sheet.bottom() - 30.0), vec2(sheet.width() - 24.0, 36.0));
        self.look_again(ui, place);
    }

    pub(super) fn look_again(&mut self, ui: &egui::Ui, place: Rect) {
        let gone = self.looked.map(|since| since.elapsed());
        let (words, icon, next) = match gone {
            Some(gone) if self.reader.is_looking() || gone < LEAST => ("Looking…", Some(Icon::Again), Some(LEAST.saturating_sub(gone).max(Duration::from_millis(50)))),
            Some(gone) if gone < SAID => ("Nothing found", None, Some(SAID - gone)),
            _ => ("Look again", Some(Icon::Again), None),
        };
        if let Some(next) = next {
            ui.ctx().request_repaint_after(next);
        }
        if button(ui, place, Id::unique("look again"), words, icon, Kind::Main, next.is_none()) {
            self.looked = Some(Instant::now());
            self.reader.look();
        }
    }
}
