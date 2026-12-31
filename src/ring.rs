//! The tiny ring on the taskbar, and the app's own icon, drawn dot by dot so they're sharp at any size.

use crate::{
    Device, digits,
    keep::Kept,
    prefs::{Prefs, Style},
};
use std::f32::consts::TAU;

/// From the middle of a dot to the furthest place that's looked at within it, and a little more.
const REACH: f32 = 0.6;

/// Below how much it's amber, and red.
pub const USUAL: (u8, u8) = (50, 20);

pub fn tone(percent: u8, (amber, red): (u8, u8)) -> [u8; 3] {
    if percent < red {
        [0xFF, 0x60, 0x78]
    } else if percent < amber {
        [0xFF, 0xB8, 0x4D]
    } else {
        [0x3E, 0xCF, 0x8E]
    }
}

/// Red, green, blue and how solid, from the top. The ring takes all of the square but for `edge`, a part of its size.
pub fn ring(size: usize, percent: Option<u8>, edge: f32, thick: f32, turns: (u8, u8)) -> Vec<u8> {
    const FINE: usize = 6;
    let whole = size as f32;
    let (width, middle) = (whole * thick, whole / 2.0);
    let radius = middle - whole * edge - width / 2.0;
    let turn = percent.map(|p| f32::from(p.min(100)) / 100.0);
    let end = |turn: f32| {
        let angle = turn * TAU;
        (middle + radius * angle.sin(), middle - radius * angle.cos())
    };
    let colour = tone(percent.unwrap_or(100), turns);
    let turn = turn.filter(|t| *t > 0.0);
    let ends = turn.map(|t| [end(0.0), end(t)]);
    let mut dots = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut full, mut track) = (0u32, 0u32);
            // Most dots are all the same, and one look at their middle is enough.
            let (mx, my) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
            let far = mx.hypot(my);
            if (far - radius).abs() > width / 2.0 + REACH {
                dots.extend([0; 4]);
                continue;
            }
            let plain = (far - radius).abs() < width / 2.0 - REACH;
            let is_full = match (turn, ends) {
                (Some(t), Some(ends)) => {
                    let here = mx.atan2(-my).rem_euclid(TAU) / TAU;
                    // How much of a turn it takes up, and a little more.
                    let wide = REACH / far.max(REACH) * 0.3;
                    let apart = here > wide && here < 1.0 - wide && (here - t).abs() > wide && ends.iter().all(|(ex, ey)| (mx + middle - ex).hypot(my + middle - ey) > width / 2.0 + REACH);
                    apart.then_some(here <= t)
                }
                _ => Some(false),
            };
            let looks = if plain && let Some(is_full) = is_full {
                *(if is_full { &mut full } else { &mut track }) = (FINE * FINE) as u32;
                0
            } else {
                FINE * FINE
            };
            for i in 0..looks {
                let px = x as f32 + ((i % FINE) as f32 + 0.5) / FINE as f32;
                let py = y as f32 + ((i / FINE) as f32 + 0.5) / FINE as f32;
                let (dx, dy) = (px - middle, py - middle);
                let on_ring = ((dx * dx + dy * dy).sqrt() - radius).abs() <= width / 2.0;
                let near = |(ex, ey): (f32, f32)| (px - ex).hypot(py - ey) <= width / 2.0;
                let filled = match (is_full, turn, ends) {
                    (Some(is_full), ..) => on_ring && is_full,
                    (None, Some(t), Some([first, last])) => (on_ring && dx.atan2(-dy).rem_euclid(TAU) / TAU <= t) || near(first) || near(last),
                    _ => false,
                };
                full += u32::from(filled);
                track += u32::from(on_ring && !filled);
            }
            let all = (FINE * FINE) as f32;
            // The rest of the ring is see-through white, for a bar of any colour.
            let (full, track) = (full as f32 / all, track as f32 / all * 0.32);
            let solid = full + track;
            for c in colour {
                dots.push(if solid > 0.0 { ((f32::from(c) * full + 255.0 * track) / solid).round() as u8 } else { 0 });
            }
            dots.push((solid * 255.0).round() as u8);
        }
    }
    dots
}

/// A battery lying down, as full as it is.
fn battery(size: usize, percent: Option<u8>, turns: (u8, u8)) -> Vec<u8> {
    const FINE: usize = 6;
    let colour = tone(percent.unwrap_or(100), turns);
    let part = f32::from(percent.unwrap_or(0).min(100)) / 100.0;
    // How far a point is outside a rounded box, below nought inside.
    let outside = |x: f32, y: f32, [left, top, right, low]: [f32; 4], round: f32| {
        let (dx, dy) = ((x - (left + right) / 2.0).abs() - (right - left) / 2.0 + round, (y - (top + low) / 2.0).abs() - (low - top) / 2.0 + round);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round
    };
    let mut dots = Vec::with_capacity(size * size * 4);
    for at in 0..size * size {
        let (mut full, mut edge) = (0u32, 0u32);
        // Most dots are all the same, and one look at their middle is enough.
        let look = |x: f32, y: f32| {
            let case = outside(x, y, [0.02, 0.23, 0.88, 0.77], 0.15);
            let knob = outside(x, y, [0.91, 0.40, 0.98, 0.60], 0.035);
            // Never so little that its ends don't fit.
            let inside = if part > 0.0 { outside(x, y, [0.155, 0.365, 0.155 + 0.59 * part.max(0.12), 0.635], 0.05) } else { 1.0 };
            (case, knob, inside)
        };
        let (case, knob, inside) = look(((at % size) as f32 + 0.5) / size as f32, ((at / size) as f32 + 0.5) / size as f32);
        let same = [case, case + 0.085, knob, inside].iter().all(|far| far.abs() > REACH / size as f32);
        if same {
            edge = u32::from((-0.085..=0.0).contains(&case) || knob <= 0.0) * (FINE * FINE) as u32;
            full = u32::from(inside <= 0.0) * (FINE * FINE) as u32;
        }
        for i in 0..if same { 0 } else { FINE * FINE } {
            let x = ((at % size) as f32 + ((i % FINE) as f32 + 0.5) / FINE as f32) / size as f32;
            let y = ((at / size) as f32 + ((i / FINE) as f32 + 0.5) / FINE as f32) / size as f32;
            let (case, knob, inside) = look(x, y);
            edge += u32::from((-0.085..=0.0).contains(&case) || knob <= 0.0);
            full += u32::from(inside <= 0.0);
        }
        let all = (FINE * FINE) as f32;
        let (full, edge) = (full as f32 / all, edge as f32 / all * 0.62);
        let solid = (full + edge).min(1.0);
        dots.extend(colour.map(|c| if solid > 0.0 { ((f32::from(c) * full + 255.0 * edge) / (full + edge)).round() as u8 } else { 0 }));
        dots.push((solid * 255.0).round() as u8);
    }
    dots
}

/// Whether there's a number to read on the icon. Some controllers only have four steps, and one would be made up.
pub fn is_number(kept: &Kept, prefs: &Prefs) -> bool {
    prefs.style == Style::Number && !kept.is_rough(prefs)
}

/// For the taskbar.
pub fn tray(size: usize, kept: &Kept, prefs: &Prefs) -> Vec<u8> {
    let turns = (prefs.amber, prefs.red);
    let shown = kept.shown(prefs);
    let [mice, headsets, _] = Device::ALL.map(|kind| Kept::of(&shown, kind));
    match prefs.style {
        Style::Battery => battery(size, kept.level(prefs), turns),
        Style::Number if is_number(kept, prefs) => digits::number(size, kept.level(prefs), turns),
        Style::Both if !mice.is_empty() && !headsets.is_empty() => {
            let mut dots = ring(size, Kept::lowest(&mice), 0.03, 0.14, turns);
            let inner = ring(size, Kept::lowest(&headsets), 0.25, 0.14, turns);
            // They're apart, so no dot is in both but for a soft edge.
            for (to, from) in dots.chunks_exact_mut(4).zip(inner.chunks_exact(4)) {
                if from[3] > to[3] {
                    to.copy_from_slice(from);
                }
            }
            dots
        }
        _ => ring(size, kept.level(prefs), 0.05, 0.17, turns),
    }
}
