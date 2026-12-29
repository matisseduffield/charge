//! Glorious, Lamzu's newer mice, G-Wolves, Hitscan and WLmouse, which have the same maker's part inside. What it says was worked out
//! by the people behind mow (korkje, MIT), mxw and BatteryHub. Only questions are asked.

use crate::{
    Device, Reading,
    family::{At, Family, Told, at, level},
    find::Link,
    line::{Line, padded},
};
use std::time::Duration;

const LONG: usize = 65;
const ANSWERED: u8 = 0xA1;
/// The same from WLmouse, now and then.
const ALSO: u8 = 0xA2;
const WAKING: u8 = 0xA0;

/// The number of the report comes first, but some leave it out of the answer.
fn read(answer: &[u8]) -> (u8, bool, u8, u8) {
    let at = if answer[0] == 0 { &answer[1..] } else { answer };
    (at[0], at[5] == 0x83, at[6], at[7])
}

fn ask(line: &mut dyn Line, pause: u64, looks: usize) -> Told {
    let question = padded(&[0x00, 0x00, 0x00, 0x02, 0x02, 0x00, 0x83], LONG);
    for again in [false, true] {
        if again {
            std::thread::sleep(Duration::from_millis(400));
        }
        line.put(&question)?;
        for _ in 0..looks {
            std::thread::sleep(Duration::from_millis(pause));
            match read(&line.get(0x00, LONG)?) {
                // It doesn't go down to nought: one that's empty says so as well as one that isn't there.
                (ANSWERED | ALSO, true, charging, percent @ 1..=100) => return Ok(level(percent, charging == 1)),
                (ANSWERED | ALSO, true, 1, 0) => return Ok(level(1, true)),
                (ANSWERED | ALSO, true, ..) => return Ok(Reading::Away),
                (WAKING, ..) => break,
                _ => {}
            }
        }
    }
    Ok(Reading::Away)
}

pub fn glorious(line: &mut dyn Line, _: u16) -> Told {
    ask(line, 50, 2)
}

pub fn slower(line: &mut dyn Line, _: u16) -> Told {
    ask(line, 100, 2)
}

pub fn slowest(line: &mut dyn Line, _: u16) -> Told {
    ask(line, 200, 2)
}

pub fn wlmouse(line: &mut dyn Line, _: u16) -> Told {
    ask(line, 60, 6)
}

/// They have several paths, and only one of them holds a report this long.
const SECOND: &[At] = &[At { page: 0, usage: 0, interface: 2 }];
const OWN: &[At] = &[crate::family::ANY];

#[rustfmt::skip]
pub const FAMILIES: &[Family] = &[
    Family {
        maker: 0x258A, kind: Device::Mouse, at: SECOND, ask: glorious, seldom: false,
        products: &[
            (0x2011, Link::Cable, "Model O"),
            (0x2022, Link::Radio, "Model O"),
            (0x2012, Link::Cable, "Model D"),
            (0x2023, Link::Radio, "Model D"),
            (0x2013, Link::Cable, "Model O-"),
            (0x2024, Link::Radio, "Model O-"),
            (0x2014, Link::Cable, "Model D-"),
            (0x2025, Link::Radio, "Model D-"),
            (0x2033, Link::Radio, "Model O 2"),
            (0x201A, Link::Cable, "Model D 2 Pro"),
            (0x2034, Link::Radio, "Model D 2 Pro"),
            (0x2036, Link::Radio, "Model D 2 Pro"),
        ],
    },
    Family {
        maker: 0x3770, kind: Device::Mouse, at: OWN, ask: slowest, seldom: false,
        products: &[
            (0x0136, Link::Cable, "Hyperlight X"),
            (0x0194, Link::Cable, "Hyperlight N"),
        ],
    },
    Family {
        maker: 0x33E4, kind: Device::Mouse, at: OWN, ask: slower, seldom: false,
        products: &[
            (0x3808, Link::Cable, "HTM Plus"),
            (0x3817, Link::Radio, "HTM Plus"),
            (0x6808, Link::Cable, "HSK Pro 2.0"),
            (0x6817, Link::Radio, "HSK Pro 2.0"),
            (0x5608, Link::Cable, "HTX Ultra"),
            (0x5617, Link::Radio, "HTX Ultra"),
            (0x3608, Link::Cable, "Fenrir Pro"),
            (0x3617, Link::Radio, "Fenrir Pro"),
            (0x3908, Link::Cable, "VUK"),
            (0x3917, Link::Radio, "VUK"),
            (0x7904, Link::Cable, "HT-S2"),
            (0x7913, Link::Radio, "HT-S2"),
            (0x3708, Link::Cable, "Fenrir Max"),
            (0x3717, Link::Radio, "Fenrir Max"),
            (0x5308, Link::Cable, "HTS Ultra"),
            (0x5317, Link::Radio, "HTS Ultra"),
            (0x7704, Link::Cable, "HTR"),
            (0x7713, Link::Radio, "HTR"),
            (0x3508, Link::Cable, "Fenrir"),
            (0x3517, Link::Radio, "Fenrir"),
            (0x7908, Link::Cable, "HT-S2 Pro"),
            (0x7917, Link::Radio, "HT-S2 Pro"),
            (0x5808, Link::Cable, "HSK Pro"),
            (0x5817, Link::Radio, "HSK Pro"),
            (0x5807, Link::Radio, "HSK Pro"),
            (0x2708, Link::Cable, "HTX Mini"),
            (0x2717, Link::Radio, "HTX Mini"),
            (0x5408, Link::Cable, "HTS Plus"),
            (0x5417, Link::Radio, "HTS Plus"),
            (0x5407, Link::Radio, "HTS Plus"),
            (0x5708, Link::Cable, "HTX"),
            (0x5717, Link::Radio, "HTX"),
            (0x5707, Link::Radio, "HTX"),
            (0x5908, Link::Cable, "HSK Plus"),
            (0x5917, Link::Radio, "HSK Plus"),
            (0x5907, Link::Radio, "HSK Plus"),
            (0x7204, Link::Cable, "HSK Lite"),
            (0x7203, Link::Radio, "HSK Lite"),
            (0x7708, Link::Cable, "HTR Pro"),
            (0x7717, Link::Radio, "HTR Pro"),
            (0x5804, Link::Cable, "HSK Pro ACE"),
            (0x5803, Link::Radio, "HSK Pro ACE"),
            (0x5404, Link::Cable, "HTS Plus ACE"),
            (0x5403, Link::Radio, "HTS Plus ACE"),
            (0x5704, Link::Cable, "HTX ACE"),
            (0x5703, Link::Radio, "HTX ACE"),
            (0x5904, Link::Cable, "HSK Plus ACE"),
            (0x5903, Link::Radio, "HSK Plus ACE"),
        ],
    },
    Family {
        maker: 0x373E, kind: Device::Mouse, at: OWN, ask: slower, seldom: false,
        products: &[
            (0x001C, Link::Cable, "Maya X"),
            (0x001D, Link::Radio, "Maya X"),
            (0x001E, Link::Radio, "Maya X"),
            (0x0016, Link::Radio, "Maya X V2"),
        ],
    },
    Family {
        maker: 0x37B0, kind: Device::Mouse, at: OWN, ask: slower, seldom: false,
        products: &[
            (0x0005, Link::Cable, "Tachi"),
            (0x000B, Link::Radio, "Tachi"),
            (0x000C, Link::Radio, "Tachi"),
            (0x001C, Link::Cable, "Tachi Lite"),
            (0x001E, Link::Radio, "Tachi Lite"),
            (0x0009, Link::Cable, "Inca"),
            (0x000F, Link::Radio, "Inca"),
            (0x0010, Link::Radio, "Inca"),
            (0x0011, Link::Cable, "Maya"),
            (0x0013, Link::Radio, "Maya"),
            (0x0015, Link::Radio, "Maya"),
            (0x0007, Link::Cable, "Paro"),
            (0x000D, Link::Radio, "Paro"),
            (0x000E, Link::Radio, "Paro"),
            (0x0017, Link::Cable, "Thorn"),
            (0x0019, Link::Radio, "Thorn"),
            (0x001B, Link::Radio, "Thorn"),
            (0x0021, Link::Cable, "Thorn V2"),
            (0x0030, Link::Cable, "Thorn V2"),
            (0x0040, Link::Cable, "Thorn V2"),
            (0x0003, Link::Radio, "Thorn V2"),
            (0x0023, Link::Radio, "Thorn V2"),
            (0x0032, Link::Radio, "Thorn V2"),
            (0x0025, Link::Cable, "Atlantis OG"),
            (0x0027, Link::Radio, "Atlantis OG"),
            (0x0028, Link::Cable, "Atlantis Mini"),
            (0x003E, Link::Cable, "Atlantis Mini"),
            (0x002B, Link::Radio, "Atlantis Mini"),
            (0x002A, Link::Radio, "Atlantis Mini"),
            (0x003F, Link::Radio, "Atlantis Mini"),
            (0x001F, Link::Cable, "Maya X V2"),
            (0x002C, Link::Cable, "Maya M"),
            (0x0052, Link::Cable, "Maya M"),
            (0x003A, Link::Cable, "Maya X"),
            (0x0044, Link::Cable, "Maya X"),
            (0x003B, Link::Radio, "Maya X"),
            (0x003C, Link::Cable, "Maya"),
            (0x0050, Link::Cable, "Maya"),
            (0x0042, Link::Cable, "Orcus"),
            (0x0056, Link::Cable, "Orcus"),
            (0x0046, Link::Cable, "Mini"),
            (0x0054, Link::Radio, "Mini"),
        ],
    },
    Family {
        maker: 0x36A7, kind: Device::Mouse, at: &[at(0xFFFF, 0x0000)], ask: wlmouse, seldom: false,
        products: &[
            (0xA879, Link::Cable, "Sword X"),
            (0xA878, Link::Radio, "Sword X"),
            (0xA884, Link::Cable, "Beast X"),
            (0xA883, Link::Radio, "Beast X"),
            (0xA861, Link::Cable, "Beast G"),
            (0xA860, Link::Radio, "Beast G"),
            (0xA869, Link::Cable, "Beast X Mini Pro"),
            (0xA868, Link::Radio, "Beast X Mini Pro"),
            (0xA871, Link::Cable, "Beast X Pro"),
            (0xA870, Link::Radio, "Beast X Pro"),
            (0xA886, Link::Cable, "Beast X Mini"),
            (0xA885, Link::Radio, "Beast X Mini"),
            (0xA864, Link::Cable, "Huan"),
            (0xA863, Link::Radio, "Huan"),
            (0xA859, Link::Radio, "Huan M"),
            (0xA873, Link::Cable, "Strider"),
            (0xA872, Link::Radio, "Strider"),
            (0xA881, Link::Cable, "Beast Max"),
            (0xA880, Link::Radio, "Beast Max"),
            (0xA875, Link::Cable, "Ying"),
            (0xA874, Link::Radio, "Ying"),
            (0xA856, Link::Radio, "Beast X V2"),
            (0xA866, Link::Shared, "WLmouse"),
            (0xA867, Link::Shared, "WLmouse"),
            (0xA882, Link::Shared, "WLmouse"),
        ],
    },
];
