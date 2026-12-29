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
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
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
    /// The settings are there but couldn't be opened yet. What counts meanwhile is never written over them.
    unread: Arc<AtomicBool>,
    wake: mpsc::Sender<()>,
}

impl Reader {
    /// `changed` is called when there's something new to draw.
    pub fn start(file: PathBuf, changed: impl Fn() + Send + 'static) -> Self {
        let levels = Kept::read(&file);
        let mut levels_unread = levels.is_err();
        let kept = Arc::new(Mutex::new(levels.unwrap_or_default()));
        let chosen = Prefs::read(&choices(&file));
        let unread = Arc::new(AtomicBool::new(chosen.is_err()));
        let prefs = Arc::new(Mutex::new(chosen.unwrap_or_default()));
        let (wake, woken) = mpsc::channel();
        let reader = Self { kept: kept.clone(), prefs: prefs.clone(), file: file.clone(), asked: Arc::default(), unread: unread.clone(), wake };
        let asked = reader.asked.clone();
        std::thread::spawn(move || {
            show_icon(&kept.lock().unwrap(), &prefs.lock().unwrap());
            let mut written = kept.lock().unwrap().clone();
            loop {
                if levels_unread && let Ok(found) = Kept::read(&file) {
                    levels_unread = false;
                    let mut kept = kept.lock().unwrap();
                    *kept = found.after(&kept);
                    written = kept.clone();
                }
                let late = read_late(&prefs, &unread, &file);
                let chosen = prefs.lock().unwrap().clone();
                if late {
                    show_icon(&kept.lock().unwrap(), &chosen);
                }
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
                }
                // The settings say when it was asked, and nothing is drawn while there's no window.
                if first || now != before || platform::is_open() {
                    changed();
                }
                if !levels_unread {
                    write_down(&now, &mut written, &file);
                }
                for (device, reading, what) in news {
                    if let Reading::Level { percent, .. } = reading {
                        tell(device, percent, what, &chosen);
                    }
                }
                // Whatever couldn't be read is tried again soon.
                let minutes = if levels_unread || unread.load(Relaxed) { 1 } else { prefs.lock().unwrap().every };
                let every = Duration::from_secs(60 * minutes);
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

    /// The same, and `is_looking` until there's an answer.
    pub fn look(&self) {
        self.asked.store(0, Relaxed);
        self.ask_again();
    }

    pub fn is_looking(&self) -> bool {
        self.asked.load(Relaxed) == 0
    }

    #[cfg(test)]
    pub fn answered(&self) {
        self.asked.store(clock(), Relaxed);
    }

    pub fn asked(&self) -> Option<u64> {
        Some(self.asked.load(Relaxed)).filter(|at| *at > 0)
    }

    /// Something else was chosen in the settings.
    pub fn choose(&self, change: impl FnOnce(&mut Prefs)) -> Result<(), String> {
        read_late(&self.prefs, &self.unread, &self.file);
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
        if self.unread.load(Relaxed) {
            return Err("Couldn’t save: another program has the settings open.".into());
        }
        chosen.save(&choices(&self.file))
    }

    /// Without devices, for tests.
    #[cfg(test)]
    pub fn still(file: PathBuf, kept: Kept) -> (Self, mpsc::Receiver<()>) {
        let (wake, woken) = mpsc::channel();
        let chosen = Prefs::read(&choices(&file));
        let unread = Arc::new(AtomicBool::new(chosen.is_err()));
        (Self { kept: Arc::new(Mutex::new(kept)), prefs: Arc::new(Mutex::new(chosen.unwrap_or_default())), file, asked: Arc::new(AtomicU64::new(clock())), unread, wake }, woken)
    }
}

/// Another try with the settings, if they couldn't be opened before. True if they're there now.
fn read_late(prefs: &Mutex<Prefs>, unread: &AtomicBool, file: &Path) -> bool {
    if !unread.load(Relaxed) {
        return false;
    }
    let Ok(found) = Prefs::read(&choices(file)) else { return false };
    let mut prefs = prefs.lock().unwrap();
    // Someone else may have been first, and something new may have been chosen since.
    let late = unread.swap(false, Relaxed);
    if late {
        *prefs = found;
    }
    late
}

/// If there's anything new, such as a level or where the popup was opened. Only the thread that asks does this, as two that write the
/// same file at once get in each other's way. What couldn't be written is tried again after the next check.
fn write_down(now: &Kept, written: &mut Kept, file: &Path) {
    // A new version that's starting has the files to itself.
    if now != written && !platform::is_aside() && now.save(file).is_ok() {
        written.clone_from(now);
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
    seen.write(&api, platform::documents().map(|folder| folder.join(charge::NAME).join("seen.txt")));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What's chosen would otherwise be written over all that was chosen before.
    #[test]
    fn settings_that_could_not_be_opened_are_never_written_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = std::env::temp_dir().join(format!("charge-unread-{}", std::process::id()));
        let (file, settings) = (folder.join("charge.json"), folder.join("settings.json"));
        Prefs { low_at: 30, ..Default::default() }.save(&settings).unwrap();
        // For longer than it's waited for.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&settings).unwrap();
        let (reader, _woken) = Reader::still(file, Kept::default());
        assert!(reader.choose(|prefs| prefs.full = true).is_err());
        drop(held);
        assert_eq!(Prefs::load(&settings).low_at, 30);
        reader.choose(|prefs| prefs.sound = true).unwrap();
        let wanted = Prefs { low_at: 30, sound: true, ..Default::default() };
        assert_eq!((Prefs::load(&settings), reader.prefs.lock().unwrap().clone()), (wanted.clone(), wanted));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_new_is_written_down_once() {
        let folder = std::env::temp_dir().join(format!("charge-written-{}", std::process::id()));
        let file = folder.join("charge.json");
        let mut written = Kept::default();
        write_down(&Kept::default(), &mut written, &file);
        assert!(!file.exists(), "there's nothing to write yet");
        // Only the place has changed, and no level.
        let now = Kept { anchor: Some((10, 20)), ..Default::default() };
        write_down(&now, &mut written, &file);
        assert_eq!(Kept::load(&file), now);
        std::fs::remove_file(&file).unwrap();
        write_down(&now, &mut written, &file);
        assert!(!file.exists(), "it was written already");
        // A folder of that name is in the way. Once it's gone, the same is written after all.
        std::fs::create_dir(&file).unwrap();
        let now = Kept { anchor: Some((30, 40)), ..Default::default() };
        write_down(&now, &mut written, &file);
        std::fs::remove_dir(&file).unwrap();
        write_down(&now, &mut written, &file);
        assert_eq!(Kept::load(&file), now);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
