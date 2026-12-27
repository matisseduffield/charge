//! A few short, soft sounds, worked out when they're first needed. There are no sound files. Made the way Stash makes them.

use std::{f32::consts::TAU, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// One is low, or full.
    Low,
    Full,
    /// Something was chosen in the settings.
    Switch,
}

const RATE: usize = 44_100;

/// One struck note: when it starts, how high it is at first and in the end, how loud, and how fast it's gone.
struct Note {
    at: f32,
    from: f32,
    to: f32,
    loud: f32,
    fades: f32,
}

const fn note(at: f32, from: f32, to: f32, loud: f32, fades: f32) -> Note {
    Note { at, from, to, loud, fades }
}

const LOW: &[Note] = &[note(0.0, 659.3, 659.3, 0.15, 0.09), note(0.13, 493.9, 493.9, 0.17, 0.16)];
const FULL: &[Note] = &[note(0.0, 523.3, 523.3, 0.13, 0.08), note(0.09, 659.3, 659.3, 0.14, 0.09), note(0.18, 987.8, 987.8, 0.15, 0.15)];
const SWITCH: &[Note] = &[note(0.0, 1250.0, 1050.0, 0.09, 0.010)];

fn notes(which: Sound) -> &'static [Note] {
    match which {
        Sound::Low => LOW,
        Sound::Full => FULL,
        Sound::Switch => SWITCH,
    }
}

fn samples(which: Sound) -> Vec<i16> {
    let notes = notes(which);
    let long = notes.iter().map(|n| n.at + n.fades * 7.0).fold(0.0, f32::max);
    let mut out = vec![0.0f32; (long * RATE as f32) as usize];
    for n in notes {
        let mut turn = 0.0f32;
        for (i, out) in out.iter_mut().enumerate().skip((n.at * RATE as f32) as usize) {
            let t = i as f32 / RATE as f32 - n.at;
            let high = n.to + (n.from - n.to) * (-t / (n.fades * 0.6)).exp();
            turn = (turn + high / RATE as f32).fract();
            // Not all at once, or it would click. The brighter part is gone first, as with anything that's struck.
            let loud = n.loud * (t / 0.004).min(1.0) * (-t / n.fades).exp();
            *out += loud * ((TAU * turn).sin() + 0.22 * (-t / (n.fades * 0.35)).exp() * (TAU * 4.0 * turn).sin());
        }
    }
    let end = out.len();
    let tail = RATE / 200;
    out.iter().enumerate().map(|(i, v)| (v * ((end - i) as f32 / tail as f32).min(1.0) * f32::from(i16::MAX)) as i16).collect()
}

/// The sound as a whole WAV file.
pub fn wav(which: Sound) -> &'static [u8] {
    static MADE: [OnceLock<Vec<u8>>; 3] = [const { OnceLock::new() }; 3];
    MADE[which as usize].get_or_init(|| {
        let samples = samples(which);
        let long = (samples.len() * 2) as u32;
        let rate = RATE as u32;
        let mut file = Vec::with_capacity(44 + samples.len() * 2);
        file.extend(b"RIFF");
        file.extend((36 + long).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        for v in [1u16, 1] {
            file.extend(v.to_le_bytes());
        }
        file.extend(rate.to_le_bytes());
        file.extend((rate * 2).to_le_bytes());
        for v in [2u16, 16] {
            file.extend(v.to_le_bytes());
        }
        file.extend(b"data");
        file.extend(long.to_le_bytes());
        file.extend(samples.iter().flat_map(|v| v.to_le_bytes()));
        file
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_short_and_soft() {
        for which in [Sound::Low, Sound::Full, Sound::Switch] {
            let file = wav(which);
            assert_eq!(&file[..4], b"RIFF");
            assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize + 8, file.len());
            let heard: Vec<i32> = file[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).into()).collect();
            let loudest = heard.iter().map(|v| v.abs()).max().unwrap();
            assert!((1500..12_000).contains(&loudest), "{which:?}: {loudest}");
            assert!(heard.len() < RATE * 13 / 10, "{which:?}");
            // It starts and ends at nothing, so it never clicks.
            assert!(heard[0].abs() < 50 && heard.last().unwrap().abs() < 50, "{which:?}");
        }
    }
}
