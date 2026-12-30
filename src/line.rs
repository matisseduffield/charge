//! A connection to a device: bytes out, bytes in. Tests put something made up at the other end.

use std::time::{Duration, Instant};

pub trait Line {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
    /// The next report, if one comes within this time.
    fn receive(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String>;
    /// Some are asked with a feature report, and hold the answer ready until it's fetched with the next one.
    fn put(&mut self, _bytes: &[u8]) -> Result<(), String> {
        Err("no feature reports here".into())
    }
    /// A feature report of this many bytes, its number included.
    fn get(&mut self, _number: u8, _long: usize) -> Result<Vec<u8>, String> {
        Err("no feature reports here".into())
    }
    /// The input report it would send next, fetched instead of waited for.
    fn fetch(&mut self, _number: u8, _long: usize) -> Result<Vec<u8>, String> {
        Err("no reports to fetch here".into())
    }
}

/// Sends a question and goes through what comes back until `pick` recognises the answer. `None` if it never comes.
pub fn ask<T>(line: &mut dyn Line, question: &[u8], wait: Duration, pick: impl Fn(&[u8]) -> Option<T>) -> Result<Option<T>, String> {
    line.send(question)?;
    listen(line, wait, pick)
}

/// The same for what's still to come, without asking anything.
pub fn listen<T>(line: &mut dyn Line, wait: Duration, pick: impl Fn(&[u8]) -> Option<T>) -> Result<Option<T>, String> {
    let until = Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match line.receive(left)? {
            Some(report) => {
                if let Some(answer) = pick(&report) {
                    return Ok(Some(answer));
                }
                // Other programs' answers come by as well, and may never stop.
                if left.is_zero() {
                    return Ok(None);
                }
            }
            None => return Ok(None),
        }
    }
}

/// A question with a feature report, and its answer: up to `times` looks, with `pause` before each, until `pick` recognises it.
pub fn ask_feature<T>(line: &mut dyn Line, question: &[u8], long: usize, (times, pause): (usize, u64), pick: impl Fn(&[u8]) -> Option<T>) -> Result<Option<T>, String> {
    line.put(question)?;
    for _ in 0..times {
        std::thread::sleep(Duration::from_millis(pause));
        if let Some(answer) = pick(&line.get(question[0], long)?) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// Bytes with nothing after them, up to this many.
pub fn padded(start: &[u8], long: usize) -> Vec<u8> {
    let mut all = start.to_vec();
    all.resize(long.max(start.len()), 0);
    all
}

/// How long to wait before it's tried once more.
const STUMBLE: Duration = Duration::from_millis(150);

/// Real devices. Some take short questions on another path than long ones, and answers may come in on either.
pub struct Hid {
    pub to: hidapi::HidDevice,
    pub also: Option<hidapi::HidDevice>,
    /// The number of the reports that go out on the second path.
    pub by_the_other: Option<u8>,
    /// Where Windows has it, for what hidapi can't do.
    pub path: String,
}

impl Hid {
    pub fn open(api: &hidapi::HidApi, info: &hidapi::DeviceInfo) -> Result<Self, String> {
        let to = info.open_device(api).map_err(|e| e.to_string())?;
        Ok(Self { to, also: None, by_the_other: None, path: info.path().to_string_lossy().into_owned() })
    }
}

impl Line for Hid {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let path = match &self.also {
            Some(also) if self.by_the_other == Some(bytes[0]) => also,
            _ => &self.to,
        };
        let since = Instant::now();
        let sent = path.write(bytes).or_else(|why| {
            // A receiver that's busy may turn one away at once, and take it a moment later. One that keeps it waiting isn't asked again.
            if since.elapsed() > STUMBLE {
                return Err(why);
            }
            std::thread::sleep(STUMBLE);
            path.write(bytes)
        });
        sent.map(|_| ()).map_err(|e| e.to_string())
    }

    fn receive(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let until = Instant::now() + wait;
        // Reports by Bluetooth and those of some receivers are longer than the usual 64.
        let mut buffer = [0u8; 1025];
        // With two paths to listen on, they take turns.
        let turn = if self.also.is_some() { 15 } else { wait.as_millis() as i32 };
        loop {
            for path in std::iter::once(&self.to).chain(&self.also) {
                let long = path.read_timeout(&mut buffer, turn).map_err(|e| e.to_string())?;
                if long > 0 {
                    return Ok(Some(buffer[..long].to_vec()));
                }
            }
            if Instant::now() >= until {
                return Ok(None);
            }
        }
    }

    fn put(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.to.send_feature_report(bytes).map_err(|e| e.to_string())
    }

    fn get(&mut self, number: u8, long: usize) -> Result<Vec<u8>, String> {
        let mut buffer = vec![0u8; long];
        buffer[0] = number;
        let came = self.to.get_feature_report(&mut buffer).map_err(|e| e.to_string())?;
        buffer.truncate(came.max(1));
        // Nobody has to check how much there is before looking at a byte.
        Ok(padded(&buffer, long))
    }

    fn fetch(&mut self, number: u8, long: usize) -> Result<Vec<u8>, String> {
        crate::windows::fetch(&self.path, number, long)
    }
}
