//! A connection to a device: bytes out, bytes in. Tests put something made up at the other end.

use std::time::{Duration, Instant};

pub trait Line {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
    /// The next report, if one comes within this time.
    fn receive(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String>;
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

/// Real devices. Answers may come in on another path than the one questions go out on.
pub struct Hid {
    pub to: hidapi::HidDevice,
    pub also: Option<hidapi::HidDevice>,
}

impl Line for Hid {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.to.write(bytes).map(|_| ()).map_err(|e| e.to_string())
    }

    fn receive(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let until = Instant::now() + wait;
        let mut buffer = [0u8; 64];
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
}
