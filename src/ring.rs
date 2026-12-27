//! The tiny ring on the taskbar, and the app's own icon, drawn dot by dot so they're sharp at any size.

/// Green from 50, amber from 20, red below.
pub fn tone(percent: u8) -> [u8; 3] {
    match percent {
        50.. => [0x3E, 0xCF, 0x8E],
        20..50 => [0xFF, 0xB8, 0x4D],
        _ => [0xFF, 0x60, 0x78],
    }
}

/// Red, green, blue and how solid, from the top. The ring takes all of the square but for `edge`, a part of its size.
pub fn ring(size: usize, percent: Option<u8>, edge: f32, thick: f32) -> Vec<u8> {
    const FINE: usize = 6;
    let whole = size as f32;
    let (width, middle) = (whole * thick, whole / 2.0);
    let radius = middle - whole * edge - width / 2.0;
    let turn = percent.map(|p| f32::from(p.min(100)) / 100.0);
    let end = |turn: f32| {
        let angle = turn * std::f32::consts::TAU;
        (middle + radius * angle.sin(), middle - radius * angle.cos())
    };
    let colour = tone(percent.unwrap_or(100));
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

/// For the taskbar.
pub fn tray(size: usize, percent: Option<u8>) -> Vec<u8> {
    ring(size, percent, 0.05, 0.17)
}
