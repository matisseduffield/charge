//! Digits for the tiny icon on the taskbar, made of lines that fall on whole dots so they stay sharp at that size.

use crate::ring;
use std::f32::consts::PI;

type Line = Vec<(f32, f32)>;

/// Part of a round, from one angle to another in half turns: nought is to the right, a half is down.
fn bow(line: &mut Line, (x, y): (f32, f32), (rx, ry): (f32, f32), from: f32, to: f32) {
    const STEPS: usize = 10;
    line.extend((0..=STEPS).map(|i| {
        let (sin, cos) = ((from + (to - from) * i as f32 / STEPS as f32) * PI).sin_cos();
        (x + rx * cos, y + ry * sin)
    }));
}

/// The middle of the pen's way for one digit, in a box of this size.
fn way(digit: u8, wide: f32, high: f32, pen: f32) -> Vec<Line> {
    let (left, top, right, low) = (pen / 2.0, pen / 2.0, wide - pen / 2.0, high - pen / 2.0);
    let (middle, half) = (wide / 2.0, (right - left) / 2.0);
    // Where the two halves of a digit meet, on whole dots.
    let waist = ((high - pen) / 2.0).round() + pen / 2.0;
    let mut line = Line::new();
    match digit {
        0 => {
            bow(&mut line, (middle, top + half), (half, half), 1.0, 2.0);
            bow(&mut line, (middle, low - half), (half, half), 0.0, 1.0);
            line.push(line[0]);
        }
        1 => {
            let stem = (middle + pen * 0.25).round() + if pen as i32 % 2 == 0 { 0.0 } else { 0.5 };
            line.extend([(left, top + pen * 0.95), (stem, top), (stem, low)]);
        }
        2 => {
            bow(&mut line, (middle, top + half), (half, half), 1.0, 2.15);
            line.extend([(left, low), (right, low)]);
        }
        3 => {
            let over = (waist - top) / 2.0;
            let under = (low - waist) / 2.0;
            bow(&mut line, (middle, top + over), (half, over), 1.12, 2.5);
            let mut second = Line::new();
            bow(&mut second, (middle, low - under), (half, under), -0.5, 0.88);
            return vec![line, second];
        }
        4 => {
            let bar = low - ((high - pen) * 0.27).round();
            let stem = right - (pen * 0.5).round();
            return vec![vec![(stem, low), (stem, top), (left, bar), (right, bar)]];
        }
        5 => {
            let start = waist - (pen * 0.25).round();
            let round = (low - start) / 2.0;
            line.extend([(right, top), (left, top), (left, start)]);
            line.push((middle, start));
            bow(&mut line, (middle, low - round), (half, round), -0.5, 0.86);
        }
        6 | 9 => {
            let start = waist - (pen * 0.25).round();
            let round = (low - start) / 2.0;
            bow(&mut line, (middle, low - round), (half, round), 1.0, 3.0);
            bow(&mut line, (middle, top + half), (half, half), 1.0, 1.86);
            if digit == 9 {
                line.iter_mut().for_each(|(x, y)| (*x, *y) = (wide - *x, high - *y));
            }
        }
        7 => line.extend([(left, top), (right, top), (middle - half * 0.35, low)]),
        _ => {
            let (over, under) = ((waist - top) / 2.0, (low - waist) / 2.0);
            bow(&mut line, (middle, top + over), (half, over), 0.5, 2.5);
            bow(&mut line, (middle, low - under), (half, under), -0.5, 1.5);
        }
    }
    vec![line]
}

/// How far a point is from the pen's way.
fn far((x, y): (f32, f32), lines: &[Line]) -> f32 {
    let mut least = f32::MAX;
    for two in lines.iter().flat_map(|line| line.windows(2)) {
        let ((ax, ay), (bx, by)) = (two[0], two[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
        least = least.min((x - ax - along * dx).hypot(y - ay - along * dy));
    }
    least
}

/// How much of each dot of a square the number covers. `boxes` are the digits' left edges and widths.
fn cover(size: usize, number: &str, boxes: &[(f32, f32)], top: f32, high: f32, pen: f32) -> Vec<f32> {
    let mut all = vec![0.0; size * size];
    for (digit, &(left, wide)) in number.bytes().zip(boxes) {
        let lines = way(digit - b'0', wide, high, pen);
        for (at, dot) in all.iter_mut().enumerate() {
            let (x, y) = ((at % size) as f32 - left, (at / size) as f32 - top);
            // Most dots are all the same, and one look at their middle is enough.
            let edge = far((x + 0.5, y + 0.5), &lines) - pen / 2.0;
            let part = if edge > REACH { 0.0 } else if edge < -REACH { 1.0 } else { part(|dx, dy| far((x + dx, y + dy), &lines) <= pen / 2.0) };
            *dot = f32::max(*dot, part);
        }
    }
    all
}

/// From the middle of a dot to its corners, and a little more.
const REACH: f32 = 0.75;

/// How much of a dot is in something.
fn part(inside: impl Fn(f32, f32) -> bool) -> f32 {
    const FINE: usize = 6;
    let hits = (0..FINE * FINE).filter(|i| inside(((i % FINE) as f32 + 0.5) / FINE as f32, ((i / FINE) as f32 + 0.5) / FINE as f32)).count();
    hits as f32 / (FINE * FINE) as f32
}

/// The level written out in a thin ring. Red, green, blue and how solid, from the top.
///
/// The ring reaches the edge of the square, as some bars cut off what's empty around an icon and make the rest larger, which would blur it.
pub fn number(size: usize, percent: Option<u8>, turns: (u8, u8)) -> Vec<u8> {
    let whole = size as f32;
    let mut dots = ring::ring(size, percent, 0.0, 2.5 / 32.0, turns);
    let Some(text) = percent.map(|p| p.min(100).to_string()) else { return dots };
    // What's told for a square of 32, on whole dots of this one.
    let on = |at: f32| (at * whole / 32.0).round().max(1.0);
    let (wide, gap, high) = (on(if text.len() == 3 { 8.0 } else { 10.0 }), on(2.0), on(16.0));
    let widths = text.bytes().enumerate().map(|(at, _)| if text.len() == 3 && at == 0 { on(4.0) } else { wide });
    let all = widths.clone().sum::<f32>() + gap * (text.len() - 1) as f32;
    let mut left = ((whole - all) / 2.0).round();
    let boxes: Vec<_> = widths
        .map(|wide| {
            let at = left;
            left += wide + gap;
            (at, wide)
        })
        .collect();
    let top = ((whole - high) / 2.0).round();
    // Three digits only stay open with a thinner pen, that of one whole dot at half the size.
    let pen = if text.len() == 3 { 2.0 } else { 3.0 } * whole / 32.0;
    let ink = cover(size, &text, &boxes, top, high, pen);
    for (dot, ink) in dots.as_chunks_mut::<4>().0.iter_mut().zip(ink) {
        // White over whatever there is of the ring.
        let below = f32::from(dot[3]) / 255.0 * (1.0 - ink);
        let solid = ink + below;
        if ink > 0.0 {
            dot[..3].iter_mut().for_each(|c| *c = ((255.0 * ink + f32::from(*c) * below) / solid).round() as u8);
            dot[3] = (solid * 255.0).round() as u8;
        }
    }
    dots
}
