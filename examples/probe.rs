//! Asks every real device once and prints what they say.
fn main() {
    let api = hidapi::HidApi::new().unwrap();
    let mut seen = charge::seen::Seen::default();
    for found in charge::find::scan(&api, &mut Default::default(), &mut seen, &|_| true, &|_| false) {
        println!("{found:?}");
    }
    println!("Windows plays through {:?}", charge::using::outputs());
    println!("Move the mouse: {:?}", charge::windows::moved().map(|id| (charge::using::place(&id), id)));
    println!("{}", seen.report(&api));
}
