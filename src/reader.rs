//! Asks every device now and then, and whenever the popup opens. The icon and the one message are looked after here as
//! well, since the window sleeps while it's closed.

use charge::{
    Device,
    find::{Found, Memory},
    keep::{Kept, News, Told},
    listed::Listed,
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
    time::{Duration, Instant},
};

pub struct Reader {
    pub kept: Arc<Mutex<Kept>>,
    pub prefs: Arc<Mutex<Prefs>>,
    pub file: PathBuf,
    /// When they were last asked, in seconds since 1970, or nought.
    asked: Arc<AtomicU64>,
    /// The settings are there but couldn't be opened yet. What counts meanwhile is never written over them.
    unread: Arc<AtomicBool>,
    /// What was last written down of the levels. None until they could be read, as they aren't written over before that.
    written: Arc<Mutex<Option<Kept>>>,
    wake: mpsc::Sender<Wake>,
}

impl Reader {
    /// `changed` is called when there's something new to draw.
    pub fn start(file: PathBuf, changed: impl Fn() + Send + Sync + 'static) -> Self {
        let changed = Arc::new(changed);
        let levels = Kept::read(&file);
        let written = Arc::new(Mutex::new(levels.as_ref().ok().cloned()));
        let kept = Arc::new(Mutex::new(levels.unwrap_or_default()));
        let chosen = Prefs::read(&choices(&file));
        let unread = Arc::new(AtomicBool::new(chosen.is_err()));
        let prefs = Arc::new(Mutex::new(chosen.unwrap_or_default()));
        let (wake, woken) = mpsc::channel();
        let reader = Self { kept: kept.clone(), prefs: prefs.clone(), file: file.clone(), asked: Arc::default(), unread: unread.clone(), written: written.clone(), wake };
        let asked = reader.asked.clone();
        let stirred = reader.wake.clone();
        charge::windows::when_stirred(move || _ = stirred.send(Wake::Stirred));
        // Where the mouse is that was moved last.
        let mouse = Arc::new(Mutex::new(None));
        watch_mouse(&kept, &prefs, &mouse, &changed);
        std::thread::spawn(move || {
            show_icon(&kept.lock().unwrap(), &prefs.lock().unwrap());
            let mut memory = Memory::default();
            let mut listed = Listed::default();
            // What there's been a card about, for as long as it's still so.
            let mut said: Vec<Told> = Vec::new();
            loop {
                let mut levels_unread = written.lock().unwrap().is_none();
                if levels_unread && let Ok(found) = Kept::read(&file) {
                    levels_unread = false;
                    let mut kept = kept.lock().unwrap();
                    *kept = found.clone().after(&kept);
                    *written.lock().unwrap() = Some(found);
                }
                let late = read_late(&prefs, &unread, &file);
                let chosen = prefs.lock().unwrap().clone();
                if late {
                    show_icon(&kept.lock().unwrap(), &chosen);
                }
                let hidden = kept.lock().unwrap().clone();
                // This takes no time, so the right one is large before anyone looks. Asking the devices can take a second.
                let outputs = if hidden.has_several(Device::Headset, &chosen) { outputs() } else { Vec::new() };
                if in_use(&kept, &chosen, &outputs, &mouse) && platform::is_open() {
                    changed();
                }
                let found = read(&chosen, &hidden, &mut memory, &mut listed, asked.load(Relaxed) == 0);
                let first = asked.swap(clock(), Relaxed) == 0;
                let (before, now, news) = {
                    let mut kept = kept.lock().unwrap();
                    let before = kept.clone();
                    let news = kept.hear(found, clock(), &chosen);
                    // Now it's known which are awake, and which are there at all.
                    kept.in_use(Device::Headset, &outputs);
                    kept.in_use(Device::Mouse, mouse.lock().unwrap().as_slice());
                    (before, kept.clone(), news)
                };
                // There was only one until now.
                let now = if outputs.is_empty() && now.has_several(Device::Headset, &chosen) && in_use(&kept, &chosen, &self::outputs(), &mouse) { kept.lock().unwrap().clone() } else { now };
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
                write_down(&now, &written, &file);
                // Whatever isn't so any more needn't be said, or be there any longer.
                said.retain(|told| {
                    let still = now.still(told, &chosen).is_some();
                    if !still {
                        popup::card::take_back(&about(told));
                    }
                    still
                });
                for told in news {
                    let (kept, prefs) = (kept.clone(), prefs.clone());
                    show(&told, &chosen, move |told| kept.lock().unwrap().still(told, &prefs.lock().unwrap()));
                    said.retain(|old: &Told| about(old) != about(&told));
                    said.push(told);
                }
                // Whatever couldn't be read is tried again soon.
                let minutes = if levels_unread || unread.load(Relaxed) { 1 } else { prefs.lock().unwrap().every };
                let every = Duration::from_secs(60 * minutes);
                match woken.recv_timeout(every) {
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Ok(Wake::Stirred) => settled(&woken, QUIET, LONGEST),
                    _ => {}
                }
                // Asked for several times meanwhile: once is enough.
                while woken.try_recv().is_ok() {}
                // It's awake now anyway, so a lost icon never stays away for long.
                platform::check_icon();
            }
        });
        reader
    }

    /// What to do right before the program ends: something may have changed since the last check, such as which devices are shown. Not
    /// at any price, as whoever ends it doesn't wait.
    pub fn last_word(&self) -> impl Fn() + Send + Sync + use<> {
        let (kept, written, file) = (self.kept.clone(), self.written.clone(), self.file.clone());
        move || {
            let now = kept.try_lock().map(|kept| kept.clone());
            if let Ok(now) = now {
                write_down(&now, &written, &file);
            }
        }
    }

    pub fn ask_again(&self) {
        let _ = self.wake.send(Wake::Asked);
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

    /// How many seconds the clock on the wall is ahead.
    pub fn east(&self) -> i64 {
        charge::windows::east()
    }

    pub fn asked(&self) -> Option<u64> {
        Some(self.asked.load(Relaxed)).filter(|at| *at > 0)
    }

    #[cfg(test)]
    pub fn choose(&self, change: impl FnOnce(&mut Prefs)) -> Result<(), String> {
        self.choose_for(|_, prefs| change(prefs))
    }

    /// Something else was chosen in the settings, maybe for a certain device.
    pub fn choose_for(&self, change: impl FnOnce(&mut Kept, &mut Prefs)) -> Result<(), String> {
        read_late(&self.prefs, &self.unread, &self.file);
        let asked = |kept: &Kept, prefs: &Prefs| (prefs.mouse, prefs.headset, prefs.controller, prefs.every, kept.devices.iter().filter(|item| item.hidden).map(|item| item.id).collect::<Vec<_>>());
        let (before, now, chosen) = {
            // Always in this order, or two could wait for each other.
            let mut kept = self.kept.lock().unwrap();
            let mut prefs = self.prefs.lock().unwrap();
            let before = asked(&kept, &prefs);
            change(&mut kept, &mut prefs);
            show_icon(&kept, &prefs);
            (before, asked(&kept, &prefs), prefs.clone())
        };
        if before != now {
            self.ask_again();
        }
        if self.unread.load(Relaxed) {
            return Err("Couldn’t save: another program has the settings open.".into());
        }
        chosen.save(&choices(&self.file))
    }

    /// Without devices, for tests.
    #[cfg(test)]
    pub fn still(file: PathBuf, kept: Kept) -> (Self, mpsc::Receiver<Wake>) {
        let (wake, woken) = mpsc::channel();
        let chosen = Prefs::read(&choices(&file));
        let unread = Arc::new(AtomicBool::new(chosen.is_err()));
        (Self { kept: Arc::new(Mutex::new(kept)), prefs: Arc::new(Mutex::new(chosen.unwrap_or_default())), file, asked: Arc::new(AtomicU64::new(clock())), unread, written: Arc::default(), wake }, woken)
    }
}

/// Why it should ask before it's time.
#[derive(Clone, Copy, PartialEq)]
pub enum Wake {
    /// Someone wants to know.
    Asked,
    /// Something was plugged in or out, or the PC woke up.
    Stirred,
}

/// One device can be several to Windows, and none of them answers right away. So it's only asked once nothing has come or gone for this long,
/// or after the second at the latest, if there's no end to it.
const QUIET: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(30);

fn settled(woken: &mpsc::Receiver<Wake>, quiet: Duration, longest: Duration) {
    let since = Instant::now();
    while woken.recv_timeout(quiet) == Ok(Wake::Stirred) && since.elapsed() < longest {}
}

/// True if another one is in use than before.
fn in_use(kept: &Mutex<Kept>, prefs: &Prefs, outputs: &[String], mouse: &Mutex<Option<String>>) -> bool {
    let mut kept = kept.lock().unwrap();
    let large = |kept: &Kept| kept.arranged(prefs).0.iter().map(|item| item.id).collect::<Vec<_>>();
    let before = large(&kept);
    kept.in_use(Device::Headset, outputs);
    kept.in_use(Device::Mouse, mouse.lock().unwrap().as_slice());
    large(&kept) != before
}

/// Finds out which mouse goes to the icon, if there's more than one.
fn watch_mouse(kept: &Arc<Mutex<Kept>>, prefs: &Arc<Mutex<Prefs>>, mouse: &Arc<Mutex<Option<String>>>, changed: &Arc<impl Fn() + Send + Sync + 'static>) {
    let (kept, prefs, mouse, changed) = (kept.clone(), prefs.clone(), mouse.clone(), changed.clone());
    platform::when_pointed(move || {
        let chosen = prefs.lock().unwrap().clone();
        if !kept.lock().unwrap().has_several(Device::Mouse, &chosen) {
            return;
        }
        let (kept, mouse, changed) = (kept.clone(), mouse.clone(), changed.clone());
        charge::using::mouse(move |place| {
            *mouse.lock().unwrap() = Some(place);
            if in_use(&kept, &chosen, &[], &mouse) && platform::is_open() {
                changed();
            }
        });
    });
}

#[cfg(not(feature = "pretend"))]
fn outputs() -> Vec<String> {
    charge::using::outputs()
}

/// The one with a star behind it.
#[cfg(feature = "pretend")]
fn outputs() -> Vec<String> {
    let text = std::env::var("CHARGE_PRETEND").unwrap_or_default();
    text.split_whitespace().enumerate().filter(|(_, word)| word.ends_with('*')).map(|(at, _)| format!("03F0/{at}")).collect()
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

/// If there's anything new, such as a level or where the popup was opened. One at a time, as two that write the same file at once get in
/// each other's way. What couldn't be written is tried again after the next check.
fn write_down(now: &Kept, written: &Mutex<Option<Kept>>, file: &Path) {
    let mut written = written.lock().unwrap();
    // A new version that's starting has the files to itself.
    if let Some(written) = &mut *written && now != written && !platform::is_aside() && now.save(file).is_ok() {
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
    pub static SHOWN: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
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

/// What a card is about: only one at a time for each device, and for each thing there's to say.
fn about(told: &Told) -> String {
    format!("{:?} {}", told.what, told.id)
}

/// The card by the clock. `still` is asked for what it should say right before it's shown, which can be after a long game.
pub fn show(told: &Told, prefs: &Prefs, still: impl Fn(&Told) -> Option<Told> + Send + 'static) {
    let (told, prefs, name) = (told.clone(), prefs.clone(), about(told));
    let mut heard = false;
    let make = move || {
        // A game can have gone on for hours.
        let told = still(&told).filter(|_| !platform::is_aside())?;
        // Once, also if a game comes in between and it's shown again.
        if !std::mem::replace(&mut heard, true) {
            play(if told.what == News::Low { Sound::Low } else { Sound::Full }, &prefs);
        }
        Some(crate::app::card::of(told, (prefs.amber, prefs.red)))
    };
    #[cfg(not(test))]
    popup::card::show(&name, make);
    #[cfg(test)]
    let mut make = make;
    #[cfg(test)]
    SHOWN.set(make().map(|card| (name, card.says)));
}

fn show_icon(kept: &Kept, prefs: &Prefs) {
    let size = platform::icon_size();
    platform::want_icon(prefs.icon);
    platform::set_dot_low(ring::is_number(kept, prefs));
    platform::set_icon(Picture { size, dots: ring::tray(size, kept, prefs) }, kept.words(prefs));
}

/// Nothing from what isn't shown: it isn't even asked. `anew` is for whoever has pressed a button to have it look.
#[cfg(not(feature = "pretend"))]
fn read(prefs: &Prefs, kept: &Kept, memory: &mut Memory, listed: &mut Listed, anew: bool) -> Vec<Found> {
    let Some(api) = listed.get(anew) else { return Vec::new() };
    let mut seen = charge::seen::Seen::default();
    let found = charge::find::scan(api, memory, &mut seen, &|kind| prefs.shows(kind), &|via| kept.skips(via));
    if found.is_empty() && kept.devices.is_empty() {
        seen.failed("nothing here that Charge knows how to ask".into());
    }
    seen.write(api, platform::documents().map(|folder| folder.join(charge::NAME).join("seen.txt")));
    if !seen.is_fine() {
        listed.doubt();
    }
    found
}

/// Words from `CHARGE_PRETEND`, such as "72 38+" for a mouse and a headset, or "mouse/MX_Master_3/72 headset/Arctis_7/38+" for any
/// number of them. After that comes a level, with a plus while it charges, or away, busy, filling or missing. A star at the very end is for
/// the headphones that Windows plays through.
#[cfg(feature = "pretend")]
fn read(prefs: &Prefs, _: &Kept, _: &mut Memory, _: &mut Listed, _: bool) -> Vec<Found> {
    use charge::{Device, Reading, find::Link};
    let text = std::env::var("CHARGE_PRETEND").unwrap_or_else(|_| "72 38".into());
    let mut found = Vec::new();
    for (at, word) in text.split_whitespace().enumerate() {
        let word = word.trim_end_matches('*');
        let parts: Vec<&str> = word.split('/').collect();
        let (kind, name, level) = match parts[..] {
            [kind, name, level] => (match kind { "mouse" => Device::Mouse, "controller" => Device::Controller, _ => Device::Headset }, name.replace('_', " "), level),
            _ if at == 0 => (Device::Mouse, "G Pro X Superlight".into(), word),
            _ => (Device::Headset, "Cloud Alpha Wireless".into(), word),
        };
        let reading = match level {
            "away" => Reading::Away,
            "busy" => Reading::Busy,
            "filling" => Reading::Filling,
            "missing" => continue,
            "on" => Reading::On,
            "empty" => Reading::Rough { step: charge::Step::Empty, charging: false },
            "low" => Reading::Rough { step: charge::Step::Low, charging: false },
            "medium" => Reading::Rough { step: charge::Step::Medium, charging: false },
            "full" => Reading::Rough { step: charge::Step::Full, charging: false },
            level => Reading::Level { percent: level.trim_end_matches('+').parse().unwrap_or(0), charging: level.ends_with('+') },
        };
        if prefs.shows(kind) {
            found.push(Found { via: format!("{}/{at}", match kind { Device::Mouse => "046D", Device::Headset => "03F0", Device::Controller => "045E" }), kind, name, link: Link::Radio, sure: true, reading });
        }
    }
    found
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
    fn it_waits_until_nothing_more_is_plugged_in() {
        let (tell, woken) = mpsc::channel();
        let quiet = Duration::from_millis(300);
        // Six parts of one device, one after the other.
        let parts = tell.clone();
        std::thread::spawn(move || {
            for _ in 0..6 {
                std::thread::sleep(Duration::from_millis(50));
                parts.send(Wake::Stirred).unwrap();
            }
        });
        let since = Instant::now();
        settled(&woken, quiet, Duration::from_secs(10));
        assert!(since.elapsed() >= quiet * 2 && woken.try_recv().is_err(), "all of them are one time of asking");
        // Whoever opens the popup meanwhile doesn't wait.
        tell.send(Wake::Asked).unwrap();
        let since = Instant::now();
        settled(&woken, Duration::from_secs(10), Duration::from_secs(10));
        assert!(since.elapsed() < Duration::from_secs(5));
        // One that comes and goes without end.
        (0..9).for_each(|_| tell.send(Wake::Stirred).unwrap());
        settled(&woken, quiet, Duration::ZERO);
        assert_eq!(woken.try_iter().count(), 8);
    }

    #[test]
    #[ignore = "Wine never says what is plugged in"]
    fn windows_says_what_is_plugged_in() {
        assert_eq!(charge::windows::when_stirred(|| {}), [true; 2]);
    }

    #[test]
    fn what_is_new_is_written_down_once() {
        let folder = std::env::temp_dir().join(format!("charge-written-{}", std::process::id()));
        let file = folder.join("charge.json");
        let written = Mutex::new(Some(Kept::default()));
        write_down(&Kept::default(), &written, &file);
        assert!(!file.exists(), "there's nothing to write yet");
        // Only the place has changed, and no level.
        let now = Kept { anchor: Some((10, 20)), ..Default::default() };
        write_down(&now, &written, &file);
        assert_eq!(Kept::load(&file), now);
        std::fs::remove_file(&file).unwrap();
        write_down(&now, &written, &file);
        assert!(!file.exists(), "it was written already");
        // Someone switches a device off and quits right away.
        let (reader, _woken) = Reader::still(file.clone(), now.clone());
        let last = reader.last_word();
        last();
        assert!(!file.exists(), "what was there couldn't be read, so it's left alone");
        *reader.written.lock().unwrap() = Some(now.clone());
        reader.kept.lock().unwrap().anchor = Some((50, 60));
        last();
        assert_eq!(Kept::load(&file).anchor, Some((50, 60)));
        std::fs::remove_file(&file).unwrap();
        // A folder of that name is in the way. Once it's gone, the same is written after all.
        std::fs::create_dir(&file).unwrap();
        let now = Kept { anchor: Some((30, 40)), ..Default::default() };
        write_down(&now, &written, &file);
        std::fs::remove_dir(&file).unwrap();
        write_down(&now, &written, &file);
        assert_eq!(Kept::load(&file), now);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
