//! How full a battery can really be while it charges, and shortly after.
//!
//! Most devices work out their percentage from the battery's voltage. The cable lifts that at once, so 76% can turn into 91% the moment it's
//! plugged in, and into 87% once it's out again, with hardly anything gone in. The devices don't say so, but a battery that small takes an
//! hour and a half or more to fill. So from the last level before the cable it goes up by a point a minute at most.

use crate::Reading;
use serde::{Deserialize, Serialize};

/// In seconds. None that Charge knows is much faster, and one that is shows its own level once it's off the cable for a while.
const A_POINT: u64 = 60;
/// For how long the voltage is still too high after the cable is out.
const SETTLES: u64 = 20 * 60;
/// A level can waver by this much without having been charged.
const WAVERS: u8 = 2;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settle {
    /// The last level before the cable, and since when it can have gone up.
    from: Option<(u8, u64)>,
    /// When it was first heard to be off the cable again.
    out: Option<u64>,
    /// When it was last asked, whatever came back.
    #[serde(skip)]
    asked: u64,
    /// For how long nobody could see whether it was charged, since its last level.
    #[serde(skip)]
    unseen: u64,
}

/// It only changes along with a level or when that came, so it makes no difference of its own to whether there's something to write down.
impl PartialEq for Settle {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// What was known before this reading.
#[derive(Clone, Copy, Debug)]
pub struct Before {
    /// The last level, and when it came.
    pub last: Option<(u8, u64)>,
    /// What it said or was the last time makes it certain that it wasn't charged since.
    pub seen: bool,
}

/// How it hangs on the cable, as far as that can be told without asking the battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    In,
    /// It says itself whether it charges.
    Says,
    /// It never says whether it charges, only how full it is.
    Hides,
}

impl Settle {
    /// The same reading with a level that can be true. `unbroken` is how far apart, in seconds, two times of asking are at most, as long as
    /// the PC is on.
    pub fn hear(&mut self, reading: Reading, cable: Cable, before: Before, when: u64, unbroken: u64) -> Reading {
        // The clock was put back: how long anything took can't be told.
        if when < self.asked.max(self.out.unwrap_or(0)).max(self.from.map_or(0, |(_, since)| since)) {
            *self = Self::default();
        }
        let asked = if self.asked == 0 { before.last.map_or(when, |(_, at)| at) } else { self.asked };
        let gap = when.saturating_sub(asked);
        if !before.seen || gap > unbroken {
            self.unseen += gap;
        }
        self.asked = when;
        let last = before.last.map(|(level, _)| level);
        let (percent, charging) = match reading {
            Reading::Level { percent, charging } => (percent, charging),
            Reading::Filling => {
                self.plug(last, when);
                return reading;
            }
            _ => return reading,
        };
        // Whoever doesn't say so can only be charging if it goes up.
        let rises = cable == Cable::Hides && last.is_some_and(|last| percent > last.saturating_add(if self.from.is_some() { 0 } else { WAVERS }));
        let percent = if charging || cable == Cable::In || rises {
            self.plug(last, when);
            percent.min(self.most(when))
        } else {
            self.unseen = 0;
            let out = *self.out.get_or_insert(when);
            if when.saturating_sub(out) < SETTLES {
                percent.min(self.most(out))
            } else {
                self.from = None;
                percent
            }
        };
        Reading::Level { percent, charging }
    }

    /// It's on the cable. If it was before, it still counts from there.
    fn plug(&mut self, last: Option<u8>, when: u64) {
        if self.from.is_none() || self.out.is_some() {
            self.from = last.map(|last| (last, when.saturating_sub(self.unseen)));
        }
        (self.out, self.unseen) = (None, 0);
    }

    /// The most it can hold by then.
    fn most(&self, when: u64) -> u8 {
        self.from.map_or(100, |(from, since)| (u64::from(from) + when.saturating_sub(since) / A_POINT).min(100) as u8)
    }
}
