//! What goes along when someone presses the button to say that a device is missing, or that one works: a page on GitHub with a few
//! lines filled in. Nothing is sent by Charge. Whoever pressed it sees all of it there first, and sends it or doesn't.

use hidapi::HidApi;
use std::collections::BTreeSet;

const PAGE: &str = "https://github.com/matisseduffield/charge/issues/new";
/// Windows cuts off addresses longer than about two thousand letters.
const LONGEST: usize = 1900;

/// The numbers of the mice and headsets that are plugged in, and of the paths they have. No names, and no keyboards.
pub fn plugged(api: &HidApi) -> Vec<String> {
    let all: Vec<_> = api.device_list().map(|d| ((d.vendor_id(), d.product_id()), (d.usage_page(), d.usage()))).collect();
    choose(&all)
}

type Numbers = ((u16, u16), (u16, u16));

pub fn choose(all: &[Numbers]) -> Vec<String> {
    let has = |device: (u16, u16), test: &dyn Fn((u16, u16)) -> bool| all.iter().any(|(other, path)| *other == device && test(*path));
    let devices: BTreeSet<_> = all.iter().map(|(device, _)| *device).collect();
    let of_interest = |device: &(u16, u16)| {
        let mouse = has(*device, &|path| path == (1, 2));
        let keyboard = has(*device, &|path| path == (1, 6));
        let own = has(*device, &|path| path.0 >= 0xFF00);
        // A receiver may have both. A keyboard alone isn't what this is about, nor is what has no path of its own to ask on.
        let controller = has(*device, &|path| matches!(path, (1, 4 | 5)));
        mouse || controller || own && !keyboard
    };
    devices
        .into_iter()
        .filter(of_interest)
        .map(|device| {
            let paths: BTreeSet<String> = all.iter().filter(|(other, path)| *other == device && path.0 != 1).map(|(_, (page, usage))| format!("{page:X}/{usage:X}")).collect();
            format!("{:04X}:{:04X} {}", device.0, device.1, paths.into_iter().collect::<Vec<_>>().join(" ")).trim_end().to_owned()
        })
        .collect()
}

/// The page, with as many of them as fit.
pub fn address(version: &str, plugged: &[String]) -> String {
    let mut text = format!("Maker and model: \n\nWhat Charge does with it (nothing, a wrong level, or it works): \n\nCharge {version}\n");
    let start = |text: &str| format!("{PAGE}?title={}&body={}", escaped("My device: "), escaped(text));
    for (at, one) in plugged.iter().enumerate() {
        let more = format!("{text}{}{one}\n", if at == 0 { "Mice and headsets plugged in:\n" } else { "" });
        if start(&more).len() > LONGEST {
            break;
        }
        text = more;
    }
    start(&text)
}

fn escaped(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_go_along_and_no_keyboards() {
        let all = [((0x046D, 0xC54D), (1, 2)), ((0x046D, 0xC54D), (1, 6)), ((0x046D, 0xC54D), (0xFF00, 2)), ((0x1234, 1), (1, 6)), ((0x1234, 1), (0xFF00, 1)), ((0x03F0, 0x098D), (0xFF43, 0x202)), ((0x5555, 5), (0xC, 1))];
        assert_eq!(choose(&all), ["03F0:098D FF43/202", "046D:C54D FF00/2"]);
    }

    #[test]
    fn the_address_is_never_too_long() {
        let many: Vec<String> = (0..500).map(|i| format!("046D:{i:04X} FF00/1 FF00/2")).collect();
        let address = address("0.5.0", &many);
        assert!(address.len() <= LONGEST && address.contains("046D%3A0000") && address.is_ascii() && !address.contains(' '));
    }
}
