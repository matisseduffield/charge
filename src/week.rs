//! How a battery went over the last seven days: a few points, never more than one for each hour, and what can be told from them.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

const HOUR: u64 = 3600;
pub const DAY: u64 = 24 * HOUR;
/// As many days as there are letters below the line.
pub const DAYS: u64 = 7;
/// It went up by at least this much: that was a charge, and not a level that wavers.
const CHARGED: u8 = 10;
/// More than this can't have come from here.
const MOST: usize = 400;

/// When, in seconds since 1970, and how full. The oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    points: Vec<(u64, u8)>,
}

impl Week {
    pub fn add(&mut self, when: u64, percent: u8) {
        // The clock was put back: what came after now can't be.
        self.points.retain(|(at, _)| *at <= when);
        match self.points[..] {
            // It stayed the same, so only the end of it moves on.
            [.., (_, before), (_, last)] if before == percent && last == percent => _ = self.points.pop(),
            // Within an hour only the newest counts, but for where a charge began or ended. A level can waver by a point or two.
            [.., (_, before), (at, last)] if at / HOUR == when / HOUR && (before >= last && last >= percent || before <= last && last <= percent || before.abs_diff(last) <= 2) => _ = self.points.pop(),
            _ => {}
        }
        self.points.push((when, percent));
        // One from before stays, for where the line comes in.
        let from = when.saturating_sub(DAYS * DAY);
        let old = self.points.iter().take_while(|(at, _)| *at < from).count();
        self.points.drain(..old.saturating_sub(1));
        let much = self.points.len().saturating_sub(MOST);
        self.points.drain(..much);
    }

    /// This, and what came after it.
    pub fn then(mut self, later: &Self) -> Self {
        later.points.iter().for_each(|(at, percent)| self.add(*at, *percent));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The seven days that end tonight, as where along them, from 0 to 1, and how full. `east` is how many seconds the clock on the wall is
    /// ahead of the one the points go by.
    pub fn line(&self, now: u64, east: i64) -> Vec<(f32, f32)> {
        let from = midnight(now, east) - ((DAYS - 1) * DAY) as i64;
        let along = |at: i64| (at - from) as f32 / (DAYS * DAY) as f32;
        let mut line: Vec<(f32, f32)> = Vec::new();
        let mut before: Option<(i64, u8)> = None;
        for (at, percent) in self.points.iter().map(|(at, percent)| (*at as i64, *percent)).filter(|(at, _)| *at <= now as i64) {
            if at >= from {
                if let Some((was, level)) = before.filter(|(was, _)| *was < from) {
                    let part = (from - was) as f32 / (at - was) as f32;
                    line.push((0.0, f32::from(level) + part * (f32::from(percent) - f32::from(level))));
                }
                line.push((along(at), f32::from(percent)));
            }
            before = Some((at, percent));
        }
        // Since then it was off, or nobody has asked: it's still about as full.
        if let Some((_, percent)) = before {
            if line.is_empty() {
                line.push((0.0, f32::from(percent)));
            }
            line.push((along(now as i64), f32::from(percent)));
        }
        line
    }

    /// The last time it was charged, if that was within the week.
    pub fn charged(&self) -> Option<u64> {
        // It goes up in many small steps while someone looks, so it's from the lowest up to the highest after it.
        let (mut low, mut high, mut found) = (*self.points.first()?, *self.points.first()?, None);
        for point in &self.points {
            if point.1 > high.1 {
                high = *point;
                if high.1 >= low.1.saturating_add(CHARGED) {
                    found = Some(high.0);
                }
            } else if point.1.saturating_add(2) < high.1 {
                (low, high) = (*point, *point);
            }
        }
        found
    }

    /// The same in a word or two.
    pub fn words(&self, now: u64, east: i64) -> Option<String> {
        let at = self.charged()?;
        let day = |when: u64| (when as i64 + east).div_euclid(DAY as i64);
        Some(match day(now) - day(at) {
            ..=0 => "Charged today".into(),
            1 => "Charged yesterday".into(),
            ago @ 2..=6 => format!("Charged {}", NAMES[weekday(day(now) - ago)]),
            _ => return None,
        })
    }
}

const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// The first day of 1970 was a Thursday.
fn weekday(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

fn midnight(now: u64, east: i64) -> i64 {
    let here = now as i64 + east;
    here - here.rem_euclid(DAY as i64) - east
}

/// The first letter of each of the seven days. Today is the last.
pub fn letters(now: u64, east: i64) -> [&'static str; DAYS as usize] {
    let today = (now as i64 + east).div_euclid(DAY as i64);
    std::array::from_fn(|at| &NAMES[weekday(today - (DAYS as i64 - 1) + at as i64)][..1])
}

/// In one short text, as it's written down at every check.
impl Serialize for Week {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let all: Vec<String> = self.points.iter().map(|(at, percent)| format!("{at}:{percent}")).collect();
        to.serialize_str(&all.join(" "))
    }
}

/// Whatever can't be read is left out: a line with a gap is no reason to lose the device.
impl<'de> Deserialize<'de> for Week {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(from)?;
        let one = |word: &str| {
            let (at, percent) = word.split_once(':')?;
            Some((at.parse().ok().filter(|at| *at < 1 << 40)?, percent.parse().ok().filter(|percent| *percent <= 100)?))
        };
        let mut points: Vec<(u64, u8)> = value.as_str().unwrap_or_default().split_whitespace().filter_map(one).take(MOST).collect();
        points.sort_by_key(|(at, _)| *at);
        Ok(Self { points })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wednesday, 30 December 2026, 02:00 where the clock is right.
    const NOW: u64 = 1_798_596_000;

    fn made(points: &[(f32, u8)]) -> Week {
        let mut week = Week::default();
        points.iter().for_each(|(ago, percent)| week.add(NOW - (ago * DAY as f32) as u64, *percent));
        week
    }

    #[test]
    fn a_month_of_asking_every_minute_stays_short() {
        let mut week = Week::default();
        for minute in 0..30 * 24 * 60u64 {
            week.add(NOW + minute * 60, 100 - (minute / 30 % 100) as u8);
        }
        assert!(week.points.len() <= 7 * 24 + 12, "{}", week.points.len());
        let now = NOW + 30 * DAY;
        let line = week.line(now, 0);
        assert!(line.iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=100.0).contains(y)) && line.is_sorted_by_key(|(x, _)| *x));
        assert_eq!(line[0].0, 0.0);
        // Resting takes no room at all.
        (0..1000).for_each(|hour| week.add(now + hour * HOUR, 50));
        assert_eq!(week.points.iter().filter(|(_, percent)| *percent == 50).count(), 2);
    }

    /// Some levels are worked out from a voltage, and go to and fro between two.
    #[test]
    fn a_level_that_wavers_keeps_all_seven_days() {
        let mut week = Week::default();
        for minute in 0..7 * 24 * 60u64 {
            week.add(NOW + minute * 60, 90 - (minute / 200) as u8 - (minute % 2) as u8);
        }
        assert!(week.points.len() <= 7 * 24 + 1, "{}", week.points.len());
        assert_eq!(week.points[0].0 / HOUR, NOW / HOUR);
        assert_eq!(week.charged(), None);
    }

    #[test]
    fn the_line_covers_seven_days_and_ends_now() {
        // Two in the morning: a twelfth of today is gone.
        let line = made(&[(3.0, 80), (1.0, 60)]).line(NOW, 0);
        let end = (6.0 + 2.0 / 24.0) / 7.0;
        for (point, wanted) in line.iter().zip([(end - 3.0 / 7.0, 80.0), (end - 1.0 / 7.0, 60.0), (end, 60.0)]) {
            assert!((point.0 - wanted.0).abs() < 1e-4 && point.1 == wanted.1, "{line:?}");
        }
        // What came before it is where the line comes in, and what hasn't changed since is a level line.
        assert_eq!(made(&[(6.5, 90), (6.0, 80)]).line(NOW, 0)[0], (0.0, 90.0 - 10.0 * (6.5 - 6.0 - 2.0 / 24.0) / 0.5));
        assert_eq!(made(&[(9.0, 44)]).line(NOW, 0).len(), 2);
        assert_eq!(Week::default().line(NOW, 0), []);
        // Ten and a half hours ahead it's the afternoon of the same day.
        assert!((made(&[(1.0, 60)]).line(NOW, 37800).last().unwrap().0 - (6.0 + 12.5 / 24.0) / 7.0).abs() < 1e-4);
    }

    #[test]
    fn a_clock_that_was_wrong_does_not_stay() {
        let mut week = made(&[(0.0, 50)]);
        week.add(NOW - 3 * DAY, 60);
        assert_eq!(week.points, [(NOW - 3 * DAY, 60)]);
    }

    #[test]
    fn days_have_their_names() {
        assert_eq!(letters(NOW, 0), ["T", "F", "S", "S", "M", "T", "W"]);
        // Still Tuesday there.
        assert_eq!(letters(NOW, -5 * 3600), ["W", "T", "F", "S", "S", "M", "T"]);
        let said = |ago: f32| made(&[(ago + 0.02, 20), (ago, 100), (0.0, 90)]).words(NOW, 0);
        assert_eq!([0.01, 0.5, 1.5, 5.5].map(said).map(Option::unwrap), ["Charged today", "Charged yesterday", "Charged Monday", "Charged Thursday"]);
        assert_eq!((said(6.8), made(&[(3.0, 80), (1.0, 82), (0.5, 79)]).words(NOW, 0)), (None, None));
        // In many small steps.
        let slowly: Vec<(f32, u8)> = (0..=40).map(|i| (3.0 - i as f32 * 0.002, 30 + i as u8)).collect();
        assert_eq!(made(&slowly).words(NOW, 0).unwrap(), "Charged Sunday");
    }

    #[test]
    fn written_and_read_back() {
        let week = made(&[(3.0, 80), (1.0, 60)]);
        let text = serde_json::to_string(&week).unwrap();
        assert_eq!(serde_json::from_str::<Week>(&text).unwrap(), week);
        assert_eq!(serde_json::from_str::<Week>(r#""5:50 x 3:20 7:101 8:-1 9""#).unwrap().points, [(3, 20), (5, 50)]);
        assert_eq!(serde_json::from_str::<Week>("[1,2]").unwrap(), Week::default());
    }
}
