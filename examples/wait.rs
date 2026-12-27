//! Asks now and then until both have given a level, for at most the given number of minutes.
fn main() {
    let minutes: u32 = std::env::args().nth(1).and_then(|m| m.parse().ok()).unwrap_or(1);
    let mut last = Vec::new();
    for _ in 0..minutes * 2 {
        let api = hidapi::HidApi::new().unwrap();
        let mut seen = charge::seen::Seen::default();
        let now = vec![charge::mouse::read(&api, &mut seen), charge::headset::read(&api, &mut seen)];
        if now != last { println!("{now:?} {}", if seen.is_fine() { String::new() } else { seen.report(&api) }); }
        if now.iter().all(|r| matches!(r, charge::Reading::Level { .. } | charge::Reading::Filling)) { return; }
        last = now;
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}
