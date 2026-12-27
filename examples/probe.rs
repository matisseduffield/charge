//! Asks the real mouse and headset once and prints what they say.
fn main() {
    let api = hidapi::HidApi::new().unwrap();
    let mut seen = charge::seen::Seen::default();
    println!("mouse   {:?}", charge::mouse::read(&api, &mut seen));
    println!("headset {:?}", charge::headset::read(&api, &mut seen));
    println!("{}", seen.report(&api));
}
