//! What the popup shows while neither device has ever been there: an empty ring for each one it works with, and a button to look again.

use super::*;
use parts::*;

/// How high its sheet is.
pub const HIGH: f32 = 218.0;

/// Shorter than this it'd only flicker.
const LEAST: Duration = Duration::from_millis(700);
/// And so long the button says that there's still nothing.
const SAID: Duration = Duration::from_millis(2500);

impl App {
    pub(super) fn is_bare(&self) -> bool {
        let prefs = self.reader.prefs.lock().unwrap();
        prefs.mouse && prefs.headset && self.reader.kept.lock().unwrap().is_bare()
    }

    pub(super) fn empty(&mut self, ui: &egui::Ui, sheet: Rect) {
        for (device, maker, side) in [(Device::Mouse, "Logitech", -1.0), (Device::Headset, "HyperX", 1.0)] {
            let face = Face { ring: None, number: Number::Word(maker), bolt: false, awake: false, line: device.model().into() };
            one(ui, device, &face, Some("Not found"), sheet.center_top() + vec2(side * 69.5, 0.0), 1.0, (1, 0));
        }
        let gone = self.looked.map(|since| since.elapsed());
        let (words, icon, next) = match gone {
            Some(gone) if self.reader.is_looking() || gone < LEAST => ("Looking…", Some(Icon::Again), Some(LEAST.saturating_sub(gone).max(Duration::from_millis(50)))),
            Some(gone) if gone < SAID => ("Nothing found", None, Some(SAID - gone)),
            _ => ("Look again", Some(Icon::Again), None),
        };
        if let Some(next) = next {
            ui.ctx().request_repaint_after(next);
        }
        let place = Rect::from_center_size(pos2(sheet.center().x, sheet.bottom() - 30.0), vec2(sheet.width() - 24.0, 36.0));
        if button(ui, place, Id::unique("look again"), words, icon, Kind::Main, next.is_none()) {
            self.looked = Some(Instant::now());
            self.reader.look();
        }
    }
}
