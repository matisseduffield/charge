//! Everything that's plugged in, from one check to the next. Looking at each device anew is most of the work of a check, and it's hardly
//! ever another one than five minutes ago. Windows says in no time which are there, so they're only looked at again if that has changed.

use hidapi::HidApi;
use std::time::{Duration, Instant};

/// After this long they're looked at again anyway, as one may call itself something else since.
const LONGEST: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub struct Listed {
    api: Option<HidApi>,
    /// The paths that were there, as Windows writes them, and since when.
    paths: Vec<u16>,
    since: Option<Instant>,
    /// They're new. One that was plugged in only just now may not have said its name yet, so they're looked at once more.
    new: bool,
}

impl Listed {
    /// `anew` looks at all of them again, whatever Windows says.
    pub fn get(&mut self, anew: bool) -> Option<&HidApi> {
        // First the paths: whatever is plugged in between the two is another path the next time.
        let paths = crate::windows::plugged();
        let same = self.since.is_some_and(|since| still(&self.paths, paths.as_deref(), since.elapsed()));
        let new = paths.as_ref().is_some_and(|paths| *paths != self.paths);
        if anew || !same || std::mem::take(&mut self.new) {
            self.api = HidApi::new().ok();
            // One that couldn't be looked at just now is tried again the next time.
            let whole = self.api.as_ref().is_some_and(|api| paths.as_deref().is_some_and(|paths| many(paths) == api.device_list().count()));
            self.since = whole.then(Instant::now);
            self.paths = paths.unwrap_or_default();
            self.new = new;
        }
        self.api.as_ref()
    }

    /// Something went wrong with one of them, so the next check looks at them all.
    pub fn doubt(&mut self) {
        self.since = None;
    }
}

fn still(before: &[u16], now: Option<&[u16]>, gone: Duration) -> bool {
    now == Some(before) && gone < LONGEST
}

/// How many there are. Each ends in a nought.
fn many(paths: &[u16]) -> usize {
    paths.split(|letter| *letter == 0).filter(|path| !path.is_empty()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_only_kept_while_nothing_has_changed() {
        let list = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let (one, two) = (list("a\0\0"), list("a\0b\0\0"));
        assert_eq!([&one, &two, &list("\0"), &Vec::new()].map(|paths| many(paths)), [1, 2, 0, 0]);
        let soon = Duration::from_secs(300);
        assert!(still(&two, Some(&two), soon));
        // One was plugged in, one was taken out, Windows wouldn't say, and it's been a while.
        assert!(!still(&one, Some(&two), soon) && !still(&two, Some(&one), soon) && !still(&two, None, soon) && !still(&two, Some(&two), LONGEST));
    }

    #[test]
    fn a_doubt_or_a_wish_looks_again() {
        let mut listed = Listed::default();
        let many = |listed: &mut Listed, anew| listed.get(anew).map(|api| api.device_list().count());
        let first = many(&mut listed, false);
        assert_eq!((many(&mut listed, false), many(&mut listed, true)), (first, first));
        // The first of these was the second look at what was new.
        assert!(!listed.new);
        listed.doubt();
        assert!(listed.since.is_none());
        assert_eq!(many(&mut listed, false), first);
    }
}
