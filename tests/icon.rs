//! The tiny ring and battery take a short way where all of a dot is the same. Here's the long way, and both have to come to the same.

use charge::{Device, Reading, Step, digits, find::{Found, Link}, keep::Kept, prefs::{Prefs, Style}, ring::{self, tone}};

fn ring_slowly(size: usize, percent: Option<u8>, edge: f32, thick: f32, turns: (u8, u8)) -> Vec<u8> {
    const FINE: usize = 6;
    let whole = size as f32;
    let (width, middle) = (whole * thick, whole / 2.0);
    let radius = middle - whole * edge - width / 2.0;
    let turn = percent.map(|p| f32::from(p.min(100)) / 100.0);
    let end = |turn: f32| {
        let angle = turn * std::f32::consts::TAU;
        (middle + radius * angle.sin(), middle - radius * angle.cos())
    };
    let colour = tone(percent.unwrap_or(100), turns);
    let mut dots = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut full, mut track) = (0u32, 0u32);
            for i in 0..FINE * FINE {
                let px = x as f32 + ((i % FINE) as f32 + 0.5) / FINE as f32;
                let py = y as f32 + ((i / FINE) as f32 + 0.5) / FINE as f32;
                let (dx, dy) = (px - middle, py - middle);
                let on_ring = ((dx * dx + dy * dy).sqrt() - radius).abs() <= width / 2.0;
                let near = |(ex, ey): (f32, f32)| (px - ex).hypot(py - ey) <= width / 2.0;
                let filled = turn.filter(|t| *t > 0.0).is_some_and(|t| {
                    let here = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                    (on_ring && here <= t) || near(end(0.0)) || near(end(t))
                });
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

fn battery_slowly(size: usize, percent: Option<u8>, turns: (u8, u8)) -> Vec<u8> {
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
        for i in 0..FINE * FINE {
            let x = ((at % size) as f32 + ((i % FINE) as f32 + 0.5) / FINE as f32) / size as f32;
            let y = ((at / size) as f32 + ((i / FINE) as f32 + 0.5) / FINE as f32) / size as f32;
            let case = outside(x, y, [0.02, 0.23, 0.88, 0.77], 0.15);
            let knob = outside(x, y, [0.91, 0.40, 0.98, 0.60], 0.035);
            edge += u32::from((-0.085..=0.0).contains(&case) || knob <= 0.0);
            // Never so little that its ends don't fit.
            full += u32::from(part > 0.0 && outside(x, y, [0.155, 0.365, 0.155 + 0.59 * part.max(0.12), 0.635], 0.05) <= 0.0);
        }
        let all = (FINE * FINE) as f32;
        let (full, edge) = (full as f32 / all, edge as f32 / all * 0.62);
        let solid = (full + edge).min(1.0);
        dots.extend(colour.map(|c| if solid > 0.0 { ((f32::from(c) * full + 255.0 * edge) / (full + edge)).round() as u8 } else { 0 }));
        dots.push((solid * 255.0).round() as u8);
    }
    dots
}

/// `CHARGE_ALL=1` goes through every level.
fn levels() -> Vec<Option<u8>> {
    let all = std::env::var_os("CHARGE_ALL").is_some();
    std::iter::once(None).chain((0..=100).filter(|p| all || p % 9 == 1 || matches!(p, 0 | 25 | 50 | 75 | 99)).map(Some)).collect()
}

#[test]
fn the_ring_is_the_same_the_short_way() {
    for percent in levels() {
        for (size, edge, thick) in [(16, 0.05, 0.17), (20, 0.25, 0.14), (24, 0.12, 0.15), (32, 0.05, 0.17), (32, 0.03, 0.14), (32, 0.25, 0.14), (45, 0.05, 0.17), (64, 0.06, 0.13)] {
            assert!(ring::ring(size, percent, edge, thick, ring::USUAL) == ring_slowly(size, percent, edge, thick, ring::USUAL), "{size} {percent:?} {edge} {thick}");
        }
    }
}

#[test]
fn so_is_the_battery() {
    let prefs = Prefs { style: Style::Battery, ..Default::default() };
    for percent in levels() {
        let mut kept = Kept::default();
        if let Some(percent) = percent {
            let one = Found { via: "a".into(), kind: Device::Mouse, name: "A".into(), link: Link::Radio, sure: true, reading: Reading::Level { percent, charging: false } };
            kept.hear(vec![one], 1_798_596_000, &prefs);
        }
        for size in [16, 20, 24, 32, 45, 64] {
            assert!(ring::tray(size, &kept, &prefs) == battery_slowly(size, percent, (prefs.amber, prefs.red)), "{size} {percent:?}");
        }
    }
}

/// Only the number: what's white, without the ring around it.
fn written(dots: &[u8], size: usize, x: usize, y: usize) -> u8 {
    let dot = &dots[(y * size + x) * 4..][..4];
    let inside = (x as f32 + 0.5 - size as f32 / 2.0).hypot(y as f32 + 0.5 - size as f32 / 2.0) < size as f32 * 0.4;
    if inside && dot[..3].iter().all(|c| *c > 200) { dot[3] } else { 0 }
}

#[test]
fn every_number_can_be_told_from_the_others() {
    for size in [16, 20, 24, 30, 32, 40, 48, 64] {
        let all: Vec<Vec<u8>> = (0..=100).map(|p| digits::number(size, Some(p), ring::USUAL)).map(|dots| (0..size * size).map(|i| written(&dots, size, i % size, i / size)).collect()).collect();
        for (at, one) in all.iter().enumerate() {
            for (other, two) in all.iter().enumerate().skip(at + 1) {
                let apart: u32 = one.iter().zip(two).map(|(a, b)| u32::from(a.abs_diff(*b))).sum();
                assert!(apart > (size * size) as u32, "{at} and {other} look the same at {size}: {apart}");
            }
        }
    }
}

/// Bars make an icon of 32 half as large, and one with room around it larger again.
#[test]
fn the_number_stays_clear_of_its_ring_and_the_ring_reaches_the_edge() {
    for percent in 0..=100u8 {
        let size = 64;
        let dots = digits::number(size, Some(percent), ring::USUAL);
        let solid = |x: usize, y: usize| dots[(y * size + x) * 4 + 3];
        assert!([(0, 32), (63, 32), (32, 0), (32, 63)].iter().all(|(x, y)| solid(*x, *y) > 0), "{percent}");
        // Beside the number there's a gap all the way down.
        let first = (5..size).find(|x| (16..48).any(|y| solid(*x, y) > 0 && (*x as f32 - 32.0).hypot(y as f32 - 31.5) < 26.0)).unwrap();
        let last = (0..size - 5).rev().find(|x| (16..48).any(|y| solid(*x, y) > 0 && (*x as f32 - 31.0).hypot(y as f32 - 31.5) < 26.0)).unwrap();
        assert!(first >= 8 && last < 56 && first.abs_diff(63 - last) <= 5, "{percent} isn't in the middle: {first} to {last}");
    }
    assert_eq!(digits::number(32, Some(255), ring::USUAL), digits::number(32, Some(100), ring::USUAL));
    assert_eq!(digits::number(32, None, ring::USUAL), ring::ring(32, None, 0.0, 2.5 / 32.0, ring::USUAL));
}

/// The noughts of 100 are the narrowest there are. At half the size, which is how a bar shows it, they still have to be open.
#[test]
fn a_hundred_stays_open() {
    let dots = digits::number(32, Some(100), ring::USUAL);
    let half = |x: usize, y: usize| (0..4).map(|i| u32::from(dots[((2 * y + i / 2) * 32 + 2 * x + i % 2) * 4 + 3])).sum::<u32>() / 4;
    let row: Vec<_> = (2..14).map(|x| half(x, 8)).collect();
    assert_eq!(row, [0, 255, 0, 255, 0, 0, 255, 0, 255, 0, 0, 255], "a line, and two noughts with room in them");
}

#[test]
fn four_steps_are_no_number() {
    let prefs = Prefs { style: Style::Number, ..Default::default() };
    let one = |kind, name: &str, reading| Found { via: name.into(), kind, name: name.into(), link: Link::Radio, sure: true, reading };
    let mouse = one(Device::Mouse, "A", Reading::Level { percent: 40, charging: false });
    let pad = |step| one(Device::Controller, "B", Reading::Rough { step, charging: false });
    let mut kept = Kept::default();
    kept.hear(vec![mouse.clone(), pad(Step::Full)], 1_798_596_000, &prefs);
    assert!(ring::is_number(&kept, &prefs) && ring::tray(32, &kept, &prefs) == digits::number(32, Some(40), ring::USUAL));
    // The controller is the lowest now, and nobody knows its percent.
    kept.hear(vec![mouse.clone(), pad(Step::Low)], 1_798_596_300, &prefs);
    assert_eq!(kept.level(&prefs), Some(25));
    assert!(!ring::is_number(&kept, &prefs) && ring::tray(32, &kept, &prefs) == ring::tray(32, &kept, &Prefs::default()));
    // Switched off, its last step isn't a number either.
    kept.hear(vec![pad(Step::Low)], 1_798_596_600, &prefs);
    kept.hear(vec![one(Device::Controller, "B", Reading::Away)], 1_798_596_900, &Prefs { mouse: false, ..prefs.clone() });
    assert!(!ring::is_number(&kept, &Prefs { mouse: false, ..prefs.clone() }));
}
