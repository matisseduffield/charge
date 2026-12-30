//! Writes docs/devices.md: every model that Charge knows by name, straight from the lists it goes by.
use charge::{Device, controller, family};
use std::collections::{BTreeMap, BTreeSet};

const TRIED: [&str; 2] = ["Logitech G Pro X Superlight", "HyperX Cloud Alpha Wireless"];

fn maker(number: u16) -> &'static str {
    match number {
        0x046D | 0x9886 => "Logitech and ASTRO",
        0x1532 => "Razer",
        0x1038 => "SteelSeries",
        0x1B1C => "Corsair",
        0x03F0 | 0x0951 => "HyperX",
        0x0B05 => "ASUS",
        0x258A => "Glorious",
        0x33E4 => "G-Wolves",
        0x373E | 0x37B0 => "Lamzu",
        0x36A7 => "WLmouse",
        0x3770 => "Hitscan",
        0x373B => "ATK and VXE",
        0x3329 => "Audeze",
        _ => "Others",
    }
}

fn main() {
    let mut all: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    for family in family::every() {
        for (_, _, name) in family.products {
            // Only the maker's name, for a receiver that goes with several.
            if ["ATK mouse", "Razer mouse", "WLmouse", "G-Wolves"].contains(name) {
                continue;
            }
            all.entry((maker(family.maker), family.kind.name())).or_default().insert(name);
        }
    }
    println!("# Mice, headsets and controllers\n\n<!-- Made by `cargo run --example devices`. -->\n");
    println!("**Tried on the real thing:** {}.\n", TRIED.join(", "));
    println!("Everything below is built from what others have worked out about each model, and tested with made-up answers only. It should work,");
    println!("but nobody has told us yet that it does. If you have one, [say how it goes](https://github.com/matisseduffield/charge/issues/new).\n");
    println!("## Any maker\n\n- Mice, headphones and earbuds connected by Bluetooth, if Windows shows their battery in its own settings.");
    println!("- Anything with the battery field of the USB standard.");
    println!("- Logitech mice with a Lightspeed, Bolt or Unifying receiver, a cable or Bluetooth. They say themselves what they are, so there's no list.");
    println!("- Corsair mice and headsets with a Slipstream receiver, the same way.\n\n## By name\n");
    let listened: BTreeSet<&str> = controller::LISTENED.iter().map(|one| one.2).collect();
    println!("**Controllers:** Xbox and all others that Windows takes for one, and {}.\n", listened.into_iter().collect::<Vec<_>>().join(", "));
    println!("- With Xbox's own receiver or another maker's, Windows only knows four levels: full, medium, low and empty. The same goes for the Switch ones.");
    println!("- By Bluetooth a newer Xbox controller says it to the percent. A PlayStation or Switch one tells its level there once Steam or a game uses it.");
    println!("- Razer's always say they're nearly empty, so theirs isn't shown. Steam's own controllers can't be asked yet.\n");
    for ((maker, kind), names) in all {
        let kind = if kind == Device::Mouse.name() { "mice" } else { "headsets" };
        println!("**{maker}, {kind}:** {}.\n", names.into_iter().collect::<Vec<_>>().join(", "));
    }
    println!("## Not yet\n\nRazer BlackShark V2 Pro (2023) and Barracuda X (2022), Logitech G930, Sony INZONE, Sennheiser, Turtle Beach, Poly and Rapoo by their own receivers: they have to be");
    println!("switched over first, which Charge doesn't do, or nobody has written down how they answer. By Bluetooth they should work.");
}
