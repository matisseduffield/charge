//! What is known about each device, what of it is shown, and what is kept for next time.

use crate::{
    Device, Reading, Step,
    disk,
    family,
    find::{Found, Link},
    prefs::{Follow, Prefs},
    settle::{Before, Cable, Settle},
    week::Week,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// At this much there may be another message.
const LAST: u8 = 5;
/// Once it's this much above where the message came, the next discharge gets one of its own. A level can waver.
const REFILLED: u8 = 10;
/// From here on it counts as full. Many never say 100.
const FULL: u8 = 98;
/// How long it has to have been on, in seconds, and how much has to be gone, before guessing how long the rest will last.
const ENOUGH: (u64, u8) = (2 * 3600, 3);
/// Controllers count in tens or worse, and the first ten may have been nearly gone already.
const ROUGHLY: u8 = 15;
/// What hasn't been plugged in for this long, in seconds, is forgotten.
const FORGOTTEN: u64 = 60 * 24 * 3600;
/// More than anyone has.
const MOST: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// The last level it gave.
    pub last: Option<u8>,
    /// The same if that was only roughly.
    pub step: Option<Step>,
    /// The message has been shown for this discharge.
    warned: bool,
    /// So has the one for when it's nearly empty.
    last_call: bool,
    /// And the one for when it's full, for this charge.
    told_full: bool,
    /// When that last level came, in seconds since 1970.
    pub at: u64,
    /// The level this discharge is counted from, and for how many seconds it has been on since.
    from: u8,
    on: u64,
    /// How it went over the last days.
    pub week: Week,
    /// What it said the last time it was asked. Nothing yet, right after the start.
    #[serde(skip)]
    pub now: Option<Reading>,
    /// Whether its level can be true, going by the cable.
    settle: Settle,
}

/// Two readings further apart than this, in seconds, don't show what was in between.
fn unbroken(prefs: &Prefs) -> u64 {
    (2 * prefs.every + 1) * 60
}

/// What there's a message about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Low,
    Full,
}

impl Known {
    /// Takes in what it said, and when. Gives back what there should be a message about.
    pub fn hear(&mut self, reading: Reading, when: u64, prefs: &Prefs) -> Option<News> {
        let unbroken = unbroken(prefs);
        let before = self.now.replace(reading);
        if let Some((percent, charging)) = reading.level() {
            self.week.add(when, percent);
            // A level can waver by a point or two without having been charged.
            let refilled = self.last.is_none_or(|last| percent > last.saturating_add(2));
            if charging || refilled || percent > self.from {
                (self.from, self.on) = (percent, 0);
            } else if matches!(before.and_then(Reading::level), Some((_, false))) {
                let gone = when.saturating_sub(self.at);
                self.on += if gone <= unbroken { gone } else { 0 };
            }
            self.at = when;
        }
        match (reading.level(), reading) {
            (Some((percent, charging)), _) => {
                let before_that = self.step;
                (self.last, self.step) = (Some(percent), reading.step());
                // Also while it charges: nobody may have seen this charge begin.
                self.told_full &= percent >= FULL - 3;
                if charging && prefs.full && percent >= FULL && !self.told_full {
                    self.told_full = true;
                    return Some(News::Full);
                }
                // The rough ones are far apart, and each may waver to the next.
                let refilled = match reading.step() {
                    Some(step) => step == Step::Full || step == Step::Medium && before_that == Some(Step::Empty),
                    None => percent >= prefs.low_at + REFILLED,
                };
                if charging || refilled {
                    (self.warned, self.last_call) = (false, false);
                } else if !prefs.low {
                    // Switched on later, it still comes for this discharge.
                } else if percent <= LAST && !self.last_call {
                    // Whoever hasn't heard yet hears it now, and only once.
                    let first = !std::mem::replace(&mut self.warned, true);
                    self.last_call = true;
                    return (first || prefs.again).then_some(News::Low);
                } else if percent <= prefs.low_at && !self.warned {
                    self.warned = true;
                    return Some(News::Low);
                }
            }
            (_, Reading::Filling) => {
                (self.warned, self.last_call) = (false, false);
                // Whatever level comes next is where the next discharge begins.
                (self.from, self.on) = (0, 0);
            }
            _ => {}
        }
        None
    }

    /// How many hours of use are left, going by this discharge so far.
    pub fn hours(&self) -> Option<u32> {
        self.hours_after(ENOUGH.1)
    }

    fn hours_after(&self, enough: u8) -> Option<u32> {
        // Only for those that count: the rough ones are too far apart.
        let Some(Reading::Level { percent, charging: false }) = self.now else { return None };
        let gone = self.from.saturating_sub(percent);
        (self.on >= ENOUGH.0 && gone >= enough).then(|| (self.on as f64 / 3600.0 / f64::from(gone) * f64::from(percent)).round() as u32)
    }

    /// How long ago its last level came.
    pub fn ago(&self, when: u64) -> String {
        match when.saturating_sub(self.at) / 60 {
            0 => "Just now".into(),
            minutes @ 1..60 => format!("{minutes} min ago"),
            minutes @ 60..1440 => format!("{} h ago", minutes / 60),
            1440..2880 => "1 day ago".into(),
            minutes => format!("{} days ago", minutes / 1440),
        }
    }

    /// What the quiet line says instead while it's pointed at, if there's anything to add.
    pub fn more(&self, device: Device, when: u64) -> Option<String> {
        let hours = if device == Device::Controller { self.hours_after(ROUGHLY) } else { self.hours() };
        match self.now {
            Some(Reading::Level { .. }) => hours.map(|hours| if hours == 0 { "Under 1 h left".into() } else { format!("About {hours} h left") }),
            Some(Reading::Away | Reading::On | Reading::Missing) if self.last.is_some() && (device == Device::Controller || self.now == Some(Reading::Away)) && self.at > 0 => {
                let ago = self.ago(when);
                // The mouse still shows its level above this. The headset doesn't, so it comes along here.
                Some(if device == Device::Mouse { ago } else { format!("{}, {}", self.said()?, ago.to_lowercase()) })
            }
            _ => None,
        }
    }

    /// The last level in words.
    pub fn said(&self) -> Option<String> {
        self.last.map(|last| self.step.map_or_else(|| format!("{last}%"), |step| step.word().into()))
    }

    /// `name` is what stands below it, and `other` the program that may be holding it.
    pub fn face(&self, device: Device, name: &str, other: &str) -> Face {
        let name = || name.to_owned();
        let away = |word, line| Face { ring: None, number: Number::Word(word), bolt: false, awake: false, line };
        match self.now {
            Some(Reading::Level { percent, charging }) => Face { ring: Some(percent), number: Number::Percent(percent), bolt: charging, awake: true, line: name() },
            Some(Reading::Rough { step, charging }) => Face { ring: Some(step.percent()), number: Number::Step(step.word()), bolt: charging, awake: true, line: name() },
            Some(Reading::On) => Face { awake: true, ..away("On", name()) },
            // It's switched off after every game, and there's hardly a difference to being unplugged.
            Some(Reading::Away | Reading::Missing) if device == Device::Controller => away("Off", name()),
            // How far it is isn't known until it's unplugged, so there's no number to go by.
            Some(Reading::Filling) => Face { ring: self.last, number: Number::None, bolt: true, awake: true, line: "Charging".into() },
            // A mouse is hardly ever switched off, only asleep, and loses next to nothing meanwhile: its level still counts.
            Some(Reading::Away) if device == Device::Mouse => match self.last {
                Some(last) => Face { ring: Some(last), number: Number::Percent(last), ..away("", "Asleep".into()) },
                None => away("Asleep", name()),
            },
            Some(Reading::Away) => away("Off", name()),
            Some(Reading::Busy) => away("In use", format!("By {other}")),
            // It can only have been unplugged if it was ever there.
            Some(Reading::Missing) => away(if self.last.is_some() { "Unplugged" } else { "Not found" }, name()),
            // Something shows at once, and is put right within a second.
            None => match self.last {
                Some(last) => Face { ring: Some(last), number: self.step.map_or(Number::Percent(last), |step| Number::Step(step.word())), bolt: false, awake: true, line: name() },
                None => Face { number: Number::None, ..away("", name()) },
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Percent(u8),
    /// About how much, such as medium.
    Step(&'static str),
    /// Why there's no number, such as that it's off.
    Word(&'static str),
    /// Only the bolt, or nothing yet.
    None,
}

/// What the popup shows for one of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// How full the ring is. `None` leaves it dim.
    pub ring: Option<u8>,
    pub number: Number,
    pub bolt: bool,
    /// Its drawing is dimmed when it isn't.
    pub awake: bool,
    pub line: String,
}

/// A mouse, a headset or a controller that has been there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Device,
    /// What it calls itself. Empty if it never said.
    #[serde(default)]
    pub name: String,
    /// The path it was last found on.
    #[serde(default)]
    pub via: String,
    /// It wasn't there the last time.
    #[serde(default)]
    pub gone: bool,
    /// Switched off in the settings, while others of its kind aren't.
    #[serde(default)]
    pub hidden: bool,
    /// The one of its kind that was last seen in use.
    #[serde(default)]
    pub main: bool,
    /// Its own number, so that what's drawn can tell it from the others.
    #[serde(default)]
    pub id: u32,
    /// When it was last there, to the day.
    #[serde(default)]
    pub seen: u64,
    #[serde(flatten)]
    pub known: Known,
}

impl Item {
    pub fn new(kind: Device, name: &str, via: &str, known: Known) -> Self {
        Self { kind, name: name.into(), via: via.into(), gone: false, hidden: false, main: false, id: 0, seen: 0, known }
    }

    fn is_there(&self) -> bool {
        match self.known.now {
            Some(now) => now != Reading::Missing,
            None => !self.gone,
        }
    }

    /// Nothing speaks against it being in use now.
    fn is_awake(&self) -> bool {
        !matches!(self.known.now, Some(Reading::Away | Reading::Missing))
    }

    /// The program of its maker's, which may keep others from asking.
    fn program(&self) -> &'static str {
        match self.via.get(..4) {
            Some("046D" | "9886") => "G HUB",
            Some("03F0" | "0951") => "NGENUITY",
            Some("1532") => "Synapse",
            Some("1038") => "SteelSeries GG",
            Some("1B1C") => "iCUE",
            Some("0B05") => "Armoury Crate",
            _ => "another app",
        }
    }

    /// How many hours of use are left.
    pub fn hours(&self) -> Option<u32> {
        self.known.hours_after(if self.kind == Device::Controller { ROUGHLY } else { ENOUGH.1 })
    }

    /// What it says, but for a level that only the cable makes that high.
    fn settled(&mut self, reading: Reading, plugged: bool, when: u64, prefs: &Prefs) -> Reading {
        let cable = if plugged {
            Cable::In
        } else if family::hides_charging(&self.via) {
            Cable::Hides
        } else {
            Cable::Says
        };
        let known = &mut self.known;
        let before = Before {
            // One of four steps is no level to count from.
            last: known.last.filter(|_| known.step.is_none()).map(|last| (last, known.at)),
            // A mouse that's silent is asleep. The others are switched off, and that's when they're charged.
            seen: match known.now {
                Some(Reading::Level { .. } | Reading::Rough { .. } | Reading::Filling) => true,
                Some(Reading::Away) => self.kind == Device::Mouse,
                // It has only just started. If that took a while it counts anyway.
                None => true,
                _ => false,
            },
        };
        known.settle.hear(reading, cable, before, when, unbroken(prefs))
    }

    pub fn face(&self, label: &str) -> Face {
        self.known.face(self.kind, label, self.program())
    }

    /// Its name, or what it is if that's all there is to say.
    pub fn title(&self) -> &str {
        if self.name.is_empty() { self.kind.name() } else { &self.name }
    }
}

/// Something there should be a message about.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub id: u32,
    pub kind: Device,
    pub label: String,
    pub percent: u8,
    /// If that's only roughly.
    pub step: Option<Step>,
    pub what: News,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub devices: Vec<Item>,
    /// Where the popup was opened last.
    pub anchor: Option<(i32, i32)>,
}

impl Kept {
    /// The same message as it should be by now, for one that had to wait. None if it's no longer so: it has been put on the cable, or taken off.
    pub fn still(&self, told: &Told, prefs: &Prefs) -> Option<Told> {
        if !(if told.what == News::Low { prefs.low } else { prefs.full }) {
            return None;
        }
        let mut told = told.clone();
        // One that isn't there just now, or doesn't say, is as it was.
        if let Some(item) = self.devices.iter().find(|item| item.id == told.id)
            && let Some(Reading::Level { charging, .. } | Reading::Rough { charging, .. }) = item.known.now
        {
            if charging == (told.what == News::Low) {
                return None;
            }
            let before = told.percent;
            (told.percent, _) = item.known.now?.level()?;
            told.step = item.known.now?.step();
            // Someone has put another battery in.
            if told.what == News::Low && told.percent > before + 10 {
                return None;
            }
        } else if told.what == News::Low && self.devices.iter().any(|item| item.id == told.id && item.known.now == Some(Reading::Filling)) {
            return None;
        }
        Some(told)
    }

    /// What the popup shows: everything that's there, and what's gone only if nothing of its kind is. Mice come first.
    pub fn shown(&self, prefs: &Prefs) -> Vec<&Item> {
        let mut all = Vec::new();
        for kind in Device::ALL.into_iter().filter(|kind| prefs.shows(*kind)) {
            let mine = || self.devices.iter().filter(move |item| item.kind == kind && !item.hidden);
            if mine().any(Item::is_there) {
                all.extend(mine().filter(|item| item.is_there()));
            } else {
                // The first of those that were there last.
                all.extend(mine().rev().max_by_key(|item| item.seen.max(item.known.at)));
            }
        }
        all
    }

    /// The same for the popup: the two that are large, and then the rest. The large ones are the mouse and the headphones in use, and a
    /// controller only if one of those is missing.
    pub fn arranged(&self, prefs: &Prefs) -> (Vec<&Item>, Vec<&Item>) {
        let shown = self.shown(prefs);
        let [mut mice, mut headsets, mut controllers] = Device::ALL.map(|kind| Self::of(&shown, kind));
        // A mouse falls asleep while it's in use. Windows goes on playing to a headset that was switched off.
        mice.sort_by_key(|item| (!item.main, !item.is_awake()));
        headsets.sort_by_key(|item| (!item.is_awake(), !item.main));
        controllers.sort_by_key(|item| !item.is_awake());
        // One of each kind first, and then more of the same.
        let mut room = 2usize;
        let mut many = [&mice, &headsets, &controllers].map(|all| {
            let one = all.len().min(1).min(room);
            room -= one;
            one
        });
        for (many, all) in many.iter_mut().zip([&mice, &headsets, &controllers]) {
            let more = room.min(all.len() - *many);
            *many += more;
            room -= more;
        }
        let rest = [mice.split_off(many[0]), headsets.split_off(many[1]), controllers.split_off(many[2])];
        ([mice, headsets, controllers].concat(), rest.concat())
    }

    /// There's more than one to choose between.
    pub fn has_several(&self, kind: Device, prefs: &Prefs) -> bool {
        Self::of(&self.shown(prefs), kind).len() > 1
    }

    /// Takes in where the one that's in use is, the likeliest place first. See `using::place`. If none of them is there it stays as it was.
    pub fn in_use(&mut self, kind: Device, places: &[String]) {
        if let Some(id) = places.iter().find_map(|place| self.at(kind, place)) {
            for item in self.devices.iter_mut().filter(|item| item.kind == kind) {
                item.main = item.id == id;
            }
        }
    }

    fn at(&self, kind: Device, place: &str) -> Option<u32> {
        let mine = || self.devices.iter().filter(|item| item.kind == kind && !item.hidden && item.is_there());
        let here: Vec<&Item> = mine().filter(|item| item.via.strip_prefix(place).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '#']))).collect();
        if here.is_empty() {
            // A mouse on its cable is another product than behind its receiver. That's it, if nothing else of that maker's can be meant.
            let mut near = mine().filter(|item| !place.starts_with("bt/") && item.via.get(..4) == place.get(..4) && item.is_awake());
            return near.next().filter(|_| near.next().is_none()).map(|item| item.id);
        }
        // Of several behind one receiver it's one that's awake, and the same as before if that can be.
        let best = here.iter().min_by_key(|item| (!item.is_awake(), !item.main))?;
        (here.len() == 1 || best.is_awake() || best.main).then_some(best.id)
    }

    /// What the settings show: those that are switched off as well.
    pub fn listed(&self) -> Vec<&Item> {
        let all = Prefs { mouse: true, headset: true, controller: true, ..Default::default() };
        let there = Self { devices: self.devices.iter().map(|item| Item { hidden: false, ..item.clone() }).collect(), anchor: None };
        let ids: Vec<u32> = there.shown(&all).iter().map(|item| item.id).collect();
        ids.into_iter().filter_map(|id| self.devices.iter().find(|item| item.id == id)).collect()
    }

    /// What it's called next to these: only what it is, as long as there's no other of its kind.
    pub fn label(item: &Item, among: &[&Item]) -> String {
        if among.iter().filter(|other| other.kind == item.kind).count() > 1 { item.title().into() } else { item.kind.name().into() }
    }

    pub fn is_on(item: &Item, prefs: &Prefs) -> bool {
        prefs.shows(item.kind) && !item.hidden
    }

    /// Switches one on or off. One of them always stays: with two, it's the other.
    pub fn flip(&mut self, id: u32, prefs: &mut Prefs) {
        let listed: Vec<(u32, Device)> = self.listed().iter().map(|item| (item.id, item.kind)).collect();
        let Some((_, kind)) = listed.iter().find(|(other, _)| *other == id).copied() else { return };
        let was_on = |kept: &Self, prefs: &Prefs| kept.devices.iter().any(|item| item.id == id && Self::is_on(item, prefs));
        self.turn(id, kind, !was_on(self, prefs), prefs);
        if !self.listed().iter().any(|item| Self::is_on(item, prefs)) {
            let (id, kind) = match listed.iter().find(|(other, _)| *other != id) {
                Some(other) if listed.len() == 2 => *other,
                _ => (id, kind),
            };
            self.turn(id, kind, true, prefs);
        }
    }

    fn turn(&mut self, id: u32, kind: Device, on: bool, prefs: &mut Prefs) {
        let alone = self.listed().iter().filter(|item| item.kind == kind).count() == 1;
        let whole = match kind {
            Device::Mouse => &mut prefs.mouse,
            Device::Headset => &mut prefs.headset,
            Device::Controller => &mut prefs.controller,
        };
        // The switch for all of a kind also counts for those that are yet to come.
        let others_too = on && !*whole && !alone;
        if alone || on {
            *whole = on;
        }
        for item in self.devices.iter_mut().filter(|item| item.kind == kind) {
            if item.id == id {
                item.hidden = !alone && !on;
            } else if others_too {
                item.hidden = true;
            }
        }
    }

    /// Another level was chosen for the message. Where it isn't down to that yet, it's still to come.
    pub fn put_off(&mut self, prefs: &Prefs) {
        for item in self.devices.iter_mut().filter(|item| item.known.last.is_some_and(|last| last > prefs.low_at)) {
            item.known.warned = false;
        }
    }

    /// Whether this path is left alone, because what's on it is switched off.
    pub fn skips(&self, via: &str) -> bool {
        self.devices.iter().any(|item| item.hidden && item.via == via)
    }

    /// Takes in everything that was found, and when. What was there before and wasn't found now is gone.
    pub fn hear(&mut self, found: Vec<Found>, when: u64, prefs: &Prefs) -> Vec<Told> {
        let (found, plugged) = self.joined(found);
        let places = self.places(found.iter().map(|new| (new.kind, new.name.as_str(), new.via.as_str())));
        let mut here = vec![false; self.devices.len()];
        let mut news = Vec::new();
        for ((new, place), plugged) in found.into_iter().zip(places).zip(plugged) {
            let place = match place {
                Some(place) => place,
                // Whether anything's behind a receiver that says nothing isn't known until it answers.
                None if !new.sure && !new.is_live() || self.devices.len() >= MOST => continue,
                None => self.add(Item::new(new.kind, "", "", Known::default())),
            };
            here.resize(self.devices.len(), false);
            here[place] = true;
            let item = &mut self.devices[place];
            if !new.name.is_empty() && (item.name.is_empty() || !family::says_little(&new.via, &new.name)) {
                item.name = new.name;
            }
            if item.via.is_empty() || new.link != Link::Cable {
                item.via = new.via;
            }
            item.gone = false;
            // Not at each check, as it's written down each time.
            if when.abs_diff(item.seen) > 24 * 3600 {
                item.seen = when;
            }
            if Self::is_on(item, prefs) {
                let reading = item.settled(new.reading, plugged, when, prefs);
                if let Some(what) = item.known.hear(reading, when, prefs)
                    && let Some((percent, _)) = reading.level()
                {
                    news.push((item.id, percent, reading.step(), what));
                }
            }
        }
        for (item, here) in self.devices.iter_mut().zip(here) {
            if !here && Self::is_on(item, prefs) {
                item.known.hear(Reading::Missing, when, prefs);
                item.gone = true;
            }
        }
        let newest = self.devices.iter().map(|item| item.seen.max(item.known.at)).max();
        self.devices.retain(|item| {
            let last = item.seen.max(item.known.at);
            !item.gone || Some(last) == newest || when.saturating_sub(last) < FORGOTTEN
        });
        let shown = self.shown(prefs);
        let of = |id| shown.iter().find(|item| item.id == id).map(|item| (item.kind, Self::label(item, &shown)));
        news.into_iter().filter_map(|(id, percent, step, what)| of(id).map(|(kind, label)| Told { id, kind, label, percent, step, what })).collect()
    }

    /// Which of the known ones each of these is.
    fn places<'a>(&self, new: impl Iterator<Item = (Device, &'a str, &'a str)>) -> Vec<Option<usize>> {
        let ways: [fn(&Item, &str, &str) -> bool; 4] = [
            |item, name, via| item.via == via && item.name == name,
            // It may not have said its name this time, or never before. A Bluetooth address is only one device's, whatever it's called.
            |item, name, via| item.via == via && (via.starts_with("bt/") || item.name.is_empty() || name.is_empty() || family::says_little(via, name) || family::says_little(via, &item.name)),
            // By cable now, or on another receiver.
            |item, name, _| !name.is_empty() && item.name == name,
            // From before there were names.
            |item, _, _| item.via.is_empty() && item.name.is_empty(),
        ];
        let new: Vec<_> = new.collect();
        let mut places = vec![None; new.len()];
        for fits in ways {
            for (at, (kind, name, via)) in new.iter().enumerate() {
                if places[at].is_none() {
                    let mut fitting = (0..self.devices.len()).filter(|place| self.devices[*place].kind == *kind && !places.contains(&Some(*place)) && fits(&self.devices[*place], name, via));
                    // Several may have been on the same path, one after the other. It's the one that was there last, if there's nothing else to go by.
                    places[at] = fitting.clone().find(|place| !self.devices[*place].gone).or_else(|| fitting.next());
                }
            }
        }
        places
    }

    fn add(&mut self, item: Item) -> usize {
        let id = self.devices.iter().map(|item| item.id).max().unwrap_or(0) + 1;
        self.devices.push(Item { id, ..item });
        self.devices.len() - 1
    }

    /// While it charges, a mouse is there by cable as well as behind its receiver. That's one mouse. Also which of them are on a cable.
    fn joined(&self, mut found: Vec<Found>) -> (Vec<Found>, Vec<bool>) {
        let mut plugged: Vec<bool> = found.iter().map(|one| one.link == Link::Cable).collect();
        let mut at = 0;
        while at < found.len() {
            let Some(other) = (found[at].link == Link::Cable).then(|| self.other_half(&found, at)).flatten() else {
                at += 1;
                continue;
            };
            let cable = found.remove(at);
            plugged.remove(at);
            let other = other - usize::from(other > at);
            plugged[other] = true;
            let radio = &mut found[other];
            if cable.is_live() {
                radio.reading = cable.reading;
            }
            if !cable.name.is_empty() {
                radio.name = cable.name;
            }
            radio.sure |= cable.sure;
        }
        (found, plugged)
    }

    /// The same one as this, which is on a cable, but behind its receiver.
    fn other_half(&self, found: &[Found], at: usize) -> Option<usize> {
        let cable = &found[at];
        let others = || (0..found.len()).filter(|i| found[*i].link != Link::Cable && found[*i].kind == cable.kind);
        if !cable.name.is_empty()
            && let Some(same) = others().find(|i| found[*i].name == cable.name)
        {
            return Some(same);
        }
        // Its receiver doesn't say who's away. If it's the only one from the same maker, it's this one, unless it's known to be another.
        let unnamed = |via: &str, name: &str| name.is_empty() || name == cable.name || family::says_little(via, name);
        let mut away = others().filter(|i| {
            let new = &found[*i];
            new.reading == Reading::Away && new.via.get(..4) == cable.via.get(..4) && unnamed(&new.via, &new.name) && self.devices.iter().filter(|item| item.via == new.via).all(|item| unnamed(&item.via, &item.name))
        });
        let one = away.next().filter(|_| cable.is_live())?;
        away.next().is_none().then_some(one)
    }

    /// There's a mouse as well as a headset to choose between.
    pub fn has_both(&self, prefs: &Prefs) -> bool {
        let shown = self.shown(prefs);
        [Device::Mouse, Device::Headset].into_iter().all(|kind| shown.iter().any(|item| item.kind == kind))
    }

    /// There's nothing to say about anything.
    pub fn is_bare(&self, prefs: &Prefs) -> bool {
        self.shown(prefs).is_empty()
    }

    /// The level the icon shows.
    pub fn level(&self, prefs: &Prefs) -> Option<u8> {
        self.on_icon(prefs).map(|(percent, _)| percent)
    }

    /// Whether that's one of four steps rather than a percent.
    pub fn is_rough(&self, prefs: &Prefs) -> bool {
        self.on_icon(prefs).is_some_and(|(_, rough)| rough)
    }

    fn on_icon(&self, prefs: &Prefs) -> Option<(u8, bool)> {
        let shown = self.shown(prefs);
        let only = match prefs.follow {
            Follow::Mouse => Self::of(&shown, Device::Mouse),
            Follow::Headset => Self::of(&shown, Device::Headset),
            Follow::Lowest => Vec::new(),
        };
        Self::least(if only.is_empty() { &shown } else { &only })
    }

    pub fn of<'a>(all: &[&'a Item], kind: Device) -> Vec<&'a Item> {
        all.iter().copied().filter(|item| item.kind == kind).collect()
    }

    /// The lowest: of those that are on, a sleeping mouse included, or else of what was last known.
    pub fn lowest(of: &[&Item]) -> Option<u8> {
        Self::least(of).map(|(percent, _)| percent)
    }

    /// The same, and whether it's only a step.
    fn least(of: &[&Item]) -> Option<(u8, bool)> {
        let last = |item: &Item| item.known.last.map(|percent| (percent, item.known.step.is_some()));
        let on = of.iter().filter_map(|item| match (item.known.now, item.kind) {
            (Some(Reading::Away), Device::Mouse) => last(item),
            (now, _) => now.and_then(|now| now.level().map(|(percent, _)| (percent, now.step().is_some()))),
        });
        on.min().or_else(|| of.iter().filter_map(|item| last(item)).min())
    }

    /// When pointing at the icon.
    pub fn words(&self, prefs: &Prefs) -> String {
        let shown = self.shown(prefs);
        // There's only room for the first few.
        let (large, rest) = self.arranged(prefs);
        let one = |item: &&Item| {
            let name = Self::label(item, &shown);
            let face = item.face(&name);
            match face.number {
                Number::Percent(p) if face.bolt => format!("{name} {p}%, charging"),
                Number::Percent(p) => format!("{name} {p}%"),
                Number::Step(step) => format!("{name} {}{}", step.to_lowercase(), if face.bolt { ", charging" } else { "" }),
                Number::None if face.bolt => format!("{name} charging"),
                Number::Word(_) | Number::None => {
                    let why = if let Number::Word(word) = face.number { word.to_lowercase() } else { "off".into() };
                    match item.known.said() {
                        Some(last) => format!("{name} {why}, last {}", last.to_lowercase()),
                        None => format!("{name} {why}"),
                    }
                }
            }
        };
        if shown.is_empty() { "No mouse or headset found".into() } else { large.iter().chain(&rest).map(one).collect::<Vec<_>>().join("\n") }
    }

    /// Whatever can't be read, such as something a later version wrote, is left out and the rest still counts.
    pub fn load(path: &Path) -> Self {
        Self::read(path).unwrap_or_default()
    }

    /// An error if the file is there but can't be opened.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let Some(all) = disk::read(path)? else { return Ok(Self::default()) };
        let anchor = all.get("anchor").and_then(|v| serde_json::from_value(v.clone()).ok()).flatten();
        let mut kept = Self { devices: Vec::new(), anchor };
        if let Some(devices) = all.get("devices").and_then(|v| v.as_array()) {
            for item in devices.iter().filter_map(|v| serde_json::from_value::<Item>(v.clone()).ok()).take(MOST) {
                if kept.devices.iter().any(|other| other.id == item.id) {
                    kept.add(item);
                } else {
                    kept.devices.push(item);
                }
            }
        } else {
            // Up to 0.4 there was one of each, and nothing was said about which.
            for (kind, name) in [(Device::Mouse, "mouse"), (Device::Headset, "headset")] {
                if let Some(known) = all.get(name).and_then(|v| serde_json::from_value::<Known>(v.clone()).ok()).filter(|known| known.last.is_some()) {
                    kept.add(Item::new(kind, "", "", known));
                }
            }
        }
        for item in &mut kept.devices {
            // The line begins with the last level from before there was one.
            if let Some(last) = item.known.last.filter(|last| *last <= 100 && item.known.at > 0 && item.known.week.is_empty()) {
                item.known.week.add(item.known.at, last);
            }
            item.known.last = item.known.last.filter(|last| *last <= 100);
        }
        Ok(kept)
    }

    /// Read later than it should have been: what was heard or done meanwhile still counts.
    pub fn after(mut self, meanwhile: &Self) -> Self {
        let places = self.places(meanwhile.devices.iter().map(|item| (item.kind, item.name.as_str(), item.via.as_str())));
        for (new, place) in meanwhile.devices.iter().zip(places) {
            let Some(place) = place else {
                self.add(new.clone());
                continue;
            };
            let old = self.devices[place].clone();
            let known = match new.known.at {
                0 => Known { now: new.known.now, ..old.known },
                at => Known {
                    settle: new.known.settle,
                    last: new.known.last,
                    step: new.known.step,
                    warned: old.known.warned || new.known.warned,
                    last_call: old.known.last_call || new.known.last_call,
                    told_full: old.known.told_full || new.known.told_full,
                    at,
                    now: new.known.now,
                    week: old.known.week.then(&new.known.week),
                    ..old.known
                },
            };
            self.devices[place] = Item { id: old.id, hidden: old.hidden || new.hidden, main: old.main, known, ..new.clone() };
        }
        self.anchor = meanwhile.anchor.or(self.anchor);
        self
    }

    /// Written beside the old one first, so there's always a whole one.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        // One of each also stands where versions up to 0.4 look for it, should one of those be put back.
        let first = |kind| self.devices.iter().filter(|item| item.kind == kind).min_by_key(|item| (item.gone, item.hidden, !item.main)).map(|item| item.known.clone()).unwrap_or_default();
        let all = serde_json::json!({ "devices": self.devices, "mouse": first(Device::Mouse), "headset": first(Device::Headset), "anchor": self.anchor });
        disk::write(path, &serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?)
    }
}
