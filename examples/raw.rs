//! The bare bytes to and from both devices, for when an answer makes no sense.
use std::time::{Duration, Instant};
fn listen(name: &str, path: &hidapi::HidDevice, ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    let mut b = [0u8; 64];
    while Instant::now() < until {
        if let Ok(n @ 1..) = path.read_timeout(&mut b, 50) { println!("  {name} < {:02X?}", &b[..n.min(20)]); }
    }
}
fn main() {
    let api = hidapi::HidApi::new().unwrap();
    let open = |v, p, page, usage| api.device_list().find(|d| (d.vendor_id(), d.product_id(), d.usage_page(), d.usage()) == (v, p, page, usage)).unwrap().open_device(&api).unwrap();
    let (long, short) = (open(0x046D, 0xC54D, 0xFF00, 2), open(0x046D, 0xC54D, 0xFF00, 1));
    // Questions only: where unified battery is, for each number a device may have.
    for device in [1u8, 2, 0xFF] {
        let mut q = [0u8; 20];
        q[..6].copy_from_slice(&[0x11, device, 0, 0x0A, 0x10, 0x04]);
        println!("mouse {device:02X}: {:?}", long.write(&q));
        listen("long", &long, 300);
        listen("short", &short, 300);
    }
    // Which devices the receiver knows of (a register read, HID++ 1.0).
    println!("receiver: {:?}", short.write(&[0x10, 0xFF, 0x81, 0x02, 0, 0, 0]));
    listen("short", &short, 300);
    let headset = open(0x03F0, 0x098D, 0xFF43, 0x0202);
    for what in [3u8, 0x0B, 0x0C] {
        let mut q = [0u8; 31];
        q[..3].copy_from_slice(&[0x21, 0xBB, what]);
        println!("headset {what:02X}: {:?}", headset.write(&q));
        listen("headset", &headset, 400);
    }
}
