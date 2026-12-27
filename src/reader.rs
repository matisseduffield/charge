//! Asks both devices every few minutes, and whenever the popup opens. The icon and the one message are looked after here as
//! well, since the window sleeps while it's closed.

use charge::{Device, Reading, keep::Kept, ring};
use popup::platform::{self, Picture};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

const EVERY: Duration = Duration::from_secs(5 * 60);

pub struct Reader {
    pub kept: Arc<Mutex<Kept>>,
    pub file: PathBuf,
    wake: mpsc::Sender<()>,
}

impl Reader {
    /// `changed` is called when there's something new to draw.
    pub fn start(file: PathBuf, changed: impl Fn() + Send + 'static) -> Self {
        let kept = Arc::new(Mutex::new(Kept::load(&file)));
        let (wake, woken) = mpsc::channel();
        let reader = Self { kept: kept.clone(), file: file.clone(), wake };
        std::thread::spawn(move || {
            show_icon(&kept.lock().unwrap());
            loop {
                let readings = read();
                let (before, now, low) = {
                    let mut kept = kept.lock().unwrap();
                    let before = kept.clone();
                    let low: Vec<_> = Device::ALL.into_iter().zip(readings).filter(|(device, reading)| kept.of_mut(*device).hear(*reading, clock())).collect();
                    (before, kept.clone(), low)
                };
                if now != before {
                    if (now.lowest(), now.words()) != (before.lowest(), before.words()) {
                        show_icon(&now);
                    }
                    // Only what's worth keeping: that something was asked at all isn't.
                    let _ = now.save(&file);
                    changed();
                }
                for (device, reading) in low {
                    if let Reading::Level { percent, .. } = reading {
                        let picture = Picture { size: 64, dots: ring::ring(64, Some(percent), 0.06, 0.13) };
                        platform::notify(picture, format!("{} at {percent}%", device.name()), "Time to charge it.".into());
                    }
                }
                if woken.recv_timeout(EVERY) == Err(mpsc::RecvTimeoutError::Disconnected) {
                    return;
                }
                // Asked for several times meanwhile: once is enough.
                while woken.try_recv().is_ok() {}
            }
        });
        reader
    }

    pub fn ask_again(&self) {
        let _ = self.wake.send(());
    }

    pub fn save(&self) {
        let _ = self.kept.lock().unwrap().save(&self.file);
    }

    /// Without devices, for tests.
    #[cfg(test)]
    pub fn still(file: PathBuf, kept: Kept) -> (Self, mpsc::Receiver<()>) {
        let (wake, woken) = mpsc::channel();
        (Self { kept: Arc::new(Mutex::new(kept)), file, wake }, woken)
    }
}

/// Seconds since 1970.
pub fn clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn show_icon(kept: &Kept) {
    let size = platform::icon_size();
    platform::set_icon(Picture { size, dots: ring::tray(size, kept.lowest()) }, kept.words());
}

#[cfg(not(feature = "pretend"))]
fn read() -> [Reading; 2] {
    let Ok(api) = hidapi::HidApi::new() else { return [Reading::Missing; 2] };
    let mut seen = charge::seen::Seen::default();
    let readings = [charge::mouse::read(&api, &mut seen), charge::headset::read(&api, &mut seen)];
    seen.write(&api, std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Documents").join(charge::NAME).join("seen.txt")));
    readings
}

/// Two words from `CHARGE_PRETEND`, such as "72 38+": a level, one with a plus while charging, or away, busy, filling, missing.
#[cfg(feature = "pretend")]
fn read() -> [Reading; 2] {
    let text = std::env::var("CHARGE_PRETEND").unwrap_or_else(|_| "72 38".into());
    let mut words = text.split_whitespace().map(|word| match word {
        "away" => Reading::Away,
        "busy" => Reading::Busy,
        "filling" => Reading::Filling,
        "missing" => Reading::Missing,
        level => Reading::Level { percent: level.trim_end_matches('+').parse().unwrap_or(0), charging: level.ends_with('+') },
    });
    [words.next().unwrap_or(Reading::Missing), words.next().unwrap_or(Reading::Missing)]
}
