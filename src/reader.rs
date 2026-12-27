//! Asks both devices every few minutes, and whenever the popup opens. The icon and the one message are looked after here as
//! well, since the window sleeps while it's closed.

use charge::{
    Device, Reading,
    keep::{Kept, News},
    prefs::Prefs,
    ring,
    sounds::Sound,
};
use popup::platform::{self, Picture};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    time::Duration,
};

pub struct Reader {
    pub kept: Arc<Mutex<Kept>>,
    pub prefs: Arc<Mutex<Prefs>>,
    pub file: PathBuf,
    /// When both were last asked, in seconds since 1970, or nought.
    asked: Arc<AtomicU64>,
    wake: mpsc::Sender<()>,
}

impl Reader {
    /// `changed` is called when there's something new to draw.
    pub fn start(file: PathBuf, changed: impl Fn() + Send + 'static) -> Self {
        let kept = Arc::new(Mutex::new(Kept::load(&file)));
        let prefs = Arc::new(Mutex::new(Prefs::load(&choices(&file))));
        let (wake, woken) = mpsc::channel();
        let reader = Self { kept: kept.clone(), prefs: prefs.clone(), file: file.clone(), asked: Arc::default(), wake };
        let asked = reader.asked.clone();
        std::thread::spawn(move || {
            show_icon(&kept.lock().unwrap(), &prefs.lock().unwrap());
            loop {
                let chosen = prefs.lock().unwrap().clone();
                let readings = read(&chosen);
                let first = asked.swap(clock(), Relaxed) == 0;
                let (before, now, news) = {
                    let mut kept = kept.lock().unwrap();
                    let before = kept.clone();
                    let mut news = Vec::new();
                    for (device, reading) in Device::ALL.into_iter().zip(readings) {
                        let Some(reading) = reading else { continue };
                        news.extend(kept.of_mut(device).hear(reading, clock(), &chosen).map(|what| (device, reading, what)));
                    }
                    (before, kept.clone(), news)
                };
                if now != before {
                    // What's chosen may have changed while they were asked.
                    let chosen = prefs.lock().unwrap();
                    if (now.level(&chosen), now.words(&chosen)) != (before.level(&chosen), before.words(&chosen)) {
                        show_icon(&now, &chosen);
                    }
                    drop(chosen);
                    // Only what's worth keeping: that something was asked at all isn't.
                    let _ = now.save(&file);
                }
                // The settings say when it was asked, and nothing is drawn while there's no window.
                if first || now != before || platform::is_open() {
                    changed();
                }
                for (device, reading, what) in news {
                    if let Reading::Level { percent, .. } = reading {
                        tell(device, percent, what, &chosen);
                    }
                }
                let every = Duration::from_secs(60 * prefs.lock().unwrap().every);
                if woken.recv_timeout(every) == Err(mpsc::RecvTimeoutError::Disconnected) {
                    return;
                }
                // Asked for several times meanwhile: once is enough.
                while woken.try_recv().is_ok() {}
                // It's awake now anyway, so a lost icon never stays away for long.
                platform::check_icon();
            }
        });
        reader
    }

    pub fn ask_again(&self) {
        let _ = self.wake.send(());
    }

    pub fn asked(&self) -> Option<u64> {
        Some(self.asked.load(Relaxed)).filter(|at| *at > 0)
    }

    pub fn save(&self) {
        let _ = self.kept.lock().unwrap().save(&self.file);
    }

    /// Something else was chosen in the settings.
    pub fn choose(&self, change: impl FnOnce(&mut Prefs)) -> Result<(), String> {
        let (before, chosen) = {
            let mut prefs = self.prefs.lock().unwrap();
            let before = prefs.clone();
            change(&mut prefs);
            (before, prefs.clone())
        };
        show_icon(&self.kept.lock().unwrap(), &chosen);
        if (before.shown(), before.every) != (chosen.shown(), chosen.every) {
            self.ask_again();
        }
        chosen.save(&choices(&self.file))
    }

    /// Without devices, for tests.
    #[cfg(test)]
    pub fn still(file: PathBuf, kept: Kept) -> (Self, mpsc::Receiver<()>) {
        let (wake, woken) = mpsc::channel();
        (Self { kept: Arc::new(Mutex::new(kept)), prefs: Arc::new(Mutex::new(Prefs::load(&choices(&file)))), file, asked: Arc::new(AtomicU64::new(clock())), wake }, woken)
    }
}

/// Seconds since 1970.
pub fn clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Beside the levels.
fn choices(file: &Path) -> PathBuf {
    file.with_file_name("settings.json")
}

#[cfg(test)]
thread_local! {
    pub static HEARD: std::cell::Cell<Option<Sound>> = const { std::cell::Cell::new(None) };
}

/// Every sound goes through here, so one switch turns them all off.
pub fn play(which: Sound, prefs: &Prefs) {
    if prefs.sound {
        #[cfg(test)]
        HEARD.set(Some(which));
        #[cfg(not(test))]
        platform::play(charge::sounds::wav(which));
    }
}

pub fn tell(device: Device, percent: u8, what: News, prefs: &Prefs) {
    let picture = Picture { size: 64, dots: ring::ring(64, Some(percent), 0.06, 0.13, (prefs.amber, prefs.red)) };
    let text = if what == News::Low { "Time to charge it." } else { "It can come off the cable." };
    platform::notify(picture, format!("{} at {percent}%", device.name()), text.into());
    if platform::may_disturb() {
        play(if what == News::Low { Sound::Low } else { Sound::Full }, prefs);
    }
}

fn show_icon(kept: &Kept, prefs: &Prefs) {
    let size = platform::icon_size();
    platform::set_icon(Picture { size, dots: ring::tray(size, kept, prefs) }, kept.words(prefs));
}

/// Nothing from what isn't shown: it isn't even asked.
#[cfg(not(feature = "pretend"))]
fn read(prefs: &Prefs) -> [Option<Reading>; 2] {
    let Ok(api) = hidapi::HidApi::new() else { return [Some(Reading::Missing); 2] };
    let mut seen = charge::seen::Seen::default();
    let readings = [prefs.mouse.then(|| charge::mouse::read(&api, &mut seen)), prefs.headset.then(|| charge::headset::read(&api, &mut seen))];
    seen.write(&api, std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Documents").join(charge::NAME).join("seen.txt")));
    readings
}

/// Two words from `CHARGE_PRETEND`, such as "72 38+": a level, one with a plus while charging, or away, busy, filling, missing.
#[cfg(feature = "pretend")]
fn read(prefs: &Prefs) -> [Option<Reading>; 2] {
    let text = std::env::var("CHARGE_PRETEND").unwrap_or_else(|_| "72 38".into());
    let mut words = text.split_whitespace().map(|word| match word {
        "away" => Reading::Away,
        "busy" => Reading::Busy,
        "filling" => Reading::Filling,
        "missing" => Reading::Missing,
        level => Reading::Level { percent: level.trim_end_matches('+').parse().unwrap_or(0), charging: level.ends_with('+') },
    });
    [prefs.mouse, prefs.headset].map(|shown| words.next().or(Some(Reading::Missing)).filter(|_| shown))
}
