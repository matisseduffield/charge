//! Asks now and then until everything that's found has given a level, for at most the given number of minutes.
fn main() {
    let minutes: u32 = std::env::args().nth(1).and_then(|m| m.parse().ok()).unwrap_or(1);
    let (mut last, mut memory) = (Vec::new(), charge::find::Memory::default());
    for _ in 0..minutes * 2 {
        let api = hidapi::HidApi::new().unwrap();
        let mut seen = charge::seen::Seen::default();
        let now = charge::find::scan(&api, &mut memory, &mut seen, &|_| true, &|_| false);
        if now != last { println!("{now:?} {}", if seen.is_fine() { String::new() } else { seen.report(&api) }); }
        if !now.is_empty() && now.iter().all(|found| found.is_live()) { return; }
        last = now;
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}
