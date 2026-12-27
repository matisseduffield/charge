//! Draws the app's icon: a green ring with a bolt on a dark tile. Writes assets/icon.png and assets/icon.ico.
use image::{ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;

const BOLT: [(f32, f32); 6] = [(0.545, 0.325), (0.395, 0.535), (0.49, 0.535), (0.455, 0.675), (0.605, 0.465), (0.51, 0.465)];

fn inside(x: f32, y: f32) -> bool {
    let mut odd = false;
    for i in 0..BOLT.len() {
        let ((ax, ay), (bx, by)) = (BOLT[i], BOLT[(i + 1) % BOLT.len()]);
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            odd = !odd;
        }
    }
    odd
}

fn draw(size: usize) -> RgbaImage {
    // Small ones have no room to spare, nor for the bolt.
    let small = size <= 24;
    let ring = charge::ring::ring(size, Some(76), if small { 0.12 } else { 0.17 }, if small { 0.15 } else { 0.095 }, charge::ring::USUAL);
    RgbaImage::from_fn(size as u32, size as u32, |px, py| {
        let (mut tile, mut bolt) = (0, 0);
        for i in 0..64 {
            let (x, y) = ((px as f32 + (i % 8) as f32 / 8.0 + 0.0625) / size as f32, (py as f32 + (i / 8) as f32 / 8.0 + 0.0625) / size as f32);
            let r = 0.225;
            let (dx, dy) = (((x - 0.5).abs() - 0.5 + r).max(0.0), ((y - 0.5).abs() - 0.5 + r).max(0.0));
            tile += u32::from(dx.hypot(dy) <= r);
            bolt += u32::from(!small && inside(x, y));
        }
        let at = (py as usize * size + px as usize) * 4;
        let (solid, bolt) = (f32::from(ring[at + 3]) / 255.0, bolt as f32 / 64.0);
        let shade = py as f32 / size as f32;
        let mut out = [0u8; 4];
        for c in 0..3 {
            let base = [0x2B, 0x2F, 0x33][c] as f32 * (1.0 - shade) + [0x17, 0x19, 0x1B][c] as f32 * shade;
            let with_ring = base * (1.0 - solid) + f32::from(ring[at + c]) * solid;
            out[c] = (with_ring * (1.0 - bolt) + 246.0 * bolt).round() as u8;
        }
        out[3] = (tile * 255 / 64) as u8;
        Rgba(out)
    })
}

fn main() {
    draw(256).save("assets/icon.png").unwrap();
    let sizes = [16usize, 24, 32, 48, 64, 128, 256];
    let pictures: Vec<Vec<u8>> = sizes.iter().map(|s| { let mut to = Cursor::new(Vec::new()); draw(*s).write_to(&mut to, ImageFormat::Png).unwrap(); to.into_inner() }).collect();
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len();
    for (size, data) in sizes.iter().zip(&pictures) {
        file.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((data.len() as u32).to_le_bytes());
        file.extend((at as u32).to_le_bytes());
        at += data.len();
    }
    pictures.iter().for_each(|p| file.extend(p));
    std::fs::write("assets/icon.ico", file).unwrap();
}
