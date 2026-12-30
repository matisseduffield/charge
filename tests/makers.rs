//! Each maker's language, with something made up at the other end that answers as its papers say. It also makes sure that nothing but
//! questions ever goes out: whatever is sent has to be known here, or the test fails.

use charge::{Device, Reading, asus, bluetooth, compx, corsair::Bragi, family, find::Link, line::Line, logitech, standard};
use std::{collections::{BTreeSet, HashSet, VecDeque}, time::Duration};

type Answers = Vec<Vec<u8>>;

/// It gets a question, and says what comes back. `F` stands for a feature report.
struct Made<'a> {
    answer: Box<dyn FnMut(&[u8]) -> Answers + 'a>,
    waiting: VecDeque<Vec<u8>>,
    asked: Vec<Vec<u8>>,
    held: Vec<u8>,
    fetched: Vec<u8>,
}

impl<'a> Made<'a> {
    fn new(answer: impl FnMut(&[u8]) -> Answers + 'a) -> Self {
        Self { answer: Box::new(answer), waiting: VecDeque::new(), asked: Vec::new(), held: Vec::new(), fetched: Vec::new() }
    }
}

impl Line for Made<'_> {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.asked.push(bytes.to_vec());
        let answers = (self.answer)(bytes);
        self.waiting.extend(answers);
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
        Ok(self.waiting.pop_front())
    }
    fn put(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.asked.push(bytes.to_vec());
        self.held = (self.answer)(bytes).pop().unwrap_or_default();
        Ok(())
    }
    fn get(&mut self, number: u8, long: usize) -> Result<Vec<u8>, String> {
        let mut held = self.held.clone();
        if held.is_empty() {
            held = vec![number];
        }
        assert!(held.len() <= long, "the answer is longer than what was asked for");
        held.resize(long, 0);
        Ok(held)
    }
    fn fetch(&mut self, number: u8, long: usize) -> Result<Vec<u8>, String> {
        let mut report = if self.fetched.is_empty() { vec![number] } else { self.fetched.clone() };
        report.resize(long, 0);
        Ok(report)
    }
}

/// `at`: which byte is what.
fn report(long: usize, at: &[(usize, u8)]) -> Vec<u8> {
    let mut bytes = vec![0; long];
    at.iter().for_each(|(at, value)| bytes[*at] = *value);
    bytes
}

fn starts(start: &[u8], long: usize) -> Vec<u8> {
    let mut bytes = start.to_vec();
    bytes.resize(long, 0);
    bytes
}

/// Asks this product the way Charge does.
fn ask(maker: u16, product: u16, answer: impl FnMut(&[u8]) -> Answers) -> Reading {
    ask_line(maker, product, &mut Made::new(answer))
}

fn ask_line(maker: u16, product: u16, line: &mut dyn Line) -> Reading {
    let family = family::every().find(|f| f.maker == maker && f.product(product).is_some()).unwrap_or_else(|| panic!("{maker:04X}:{product:04X} isn't known"));
    (family.ask)(line, product).unwrap()
}

fn full(percent: u8) -> Reading {
    Reading::Level { percent, charging: false }
}

fn charging(percent: u8) -> Reading {
    Reading::Level { percent, charging: true }
}

// ------------------------------------------------------------ all of them

#[test]
fn nothing_is_listed_twice_and_everything_has_a_name() {
    let mut all = HashSet::new();
    for family in family::every() {
        for (product, _, name) in family.products {
            // The same number may be a mouse on one path and something else on another, but none of these is.
            assert!(all.insert((family.maker, *product)), "{:04X}:{product:04X} is there twice", family.maker);
            assert!((2..=26).contains(&name.len()) && name.trim() == *name, "{name:?}");
        }
        assert!(!family.at.is_empty());
    }
    assert!(all.len() > 600, "only {}", all.len());
    // Keyboards and others that take the same question for something else, and those that would have to be switched over first.
    for not in [(0x3554, 0xFA09), (0x3554, 0xFB40), (0x3710, 0x5402), (0x3710, 0x7401), (0x36A7, 0xA887), (0x36A7, 0xA888), (0x1532, 0x0555), (0x1532, 0x0A1F), (0x046D, 0x0A1F)] {
        assert!(!all.contains(&not), "{not:04X?}");
    }
}

/// Every first question, one for each line of the list beside this. Whoever adds one adds it there, and says what it's for.
#[test]
fn only_known_questions_go_out_and_silence_is_away() {
    let list = include_str!("questions.txt");
    let mut asked = BTreeSet::new();
    std::thread::scope(|threads| {
        let all: Vec<_> = family::every()
            .map(|family| {
                threads.spawn(move || {
                    let mut line = Made::new(|_| vec![]);
                    let reading = (family.ask)(&mut line, family.products[0].0);
                    assert_eq!(reading, Ok(Reading::Away), "{:04X}", family.maker);
                    let first = &line.asked[0];
                    let long = first.iter().rposition(|b| *b != 0).unwrap() + 1;
                    let bytes: Vec<String> = first[..long].iter().map(|b| format!("{b:02X}")).collect();
                    format!("{:04X} {}: {}", family.maker, family.kind.name(), bytes.join(" "))
                })
            })
            .collect();
        asked.extend(all.into_iter().map(|thread| thread.join().unwrap()));
    });
    let known: BTreeSet<String> = list.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).map(|line| line.trim_end().to_owned()).collect();
    assert_eq!(asked, known, "{}", asked.iter().cloned().collect::<Vec<_>>().join("\n"));
}

// ------------------------------------------------------------ one by one

fn razer(product: u16, percent: u8, plugged: u8, busy: u8) -> Reading {
    let mut left = busy;
    ask(0x1532, product, move |q| {
        assert_eq!((q.len(), q[0], q[6], q[7]), (91, 0, 2, 7));
        assert_eq!(q[89], q[3..89].iter().fold(0, |a, b| a ^ b));
        let value = match q[8] {
            0x80 => (f32::from(percent) * 2.55).round() as u8,
            0x84 => plugged,
            other => panic!("asked for {other:02X}"),
        };
        let mut r = q.to_vec();
        (r[1], r[10]) = (if left > 0 { 0x04 } else { 0x02 }, value);
        left = left.saturating_sub(1);
        r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
        vec![r]
    })
}

#[test]
fn razer_mice() {
    assert_eq!(razer(0x00C1, 72, 0, 0), full(72));
    assert_eq!(razer(0x00C0, 72, 1, 2), charging(72));
    // Its battery comes out, so it isn't asked whether it charges.
    assert_eq!(razer(0x0083, 40, 9, 0), full(40));
    assert_eq!(razer(0x00C1, 0, 0, 0), Reading::Away);
    assert_eq!(razer(0x00C1, 72, 0, 9), Reading::Away, "it stays asleep");
}

#[test]
fn razer_headsets() {
    let one = |product, level: u8, on: u8| {
        ask(0x1532, product, move |q| {
            assert_eq!((q.len(), q[0]), (64, 2));
            let mut r = q.to_vec();
            (r[12], r[13]) = (1, if q[10] == 0x21 { level } else { on });
            assert!(matches!(q[10], 0x21 | 0x2A));
            r[62] = r[..62].iter().fold(0, |a, b| a ^ b);
            // The same for another program comes first.
            let mut theirs = r.clone();
            (theirs[2], theirs[13]) = (0x7F & !q[2], 99);
            vec![theirs, r]
        })
    };
    assert_eq!([one(0x0565, 64, 0), one(0x0574, 64, 1), one(0x056E, 0, 0)], [full(64), charging(64), Reading::Away]);
    let v3 = ask(0x1532, 0x0577, |q| vec![report(64, &[(0, 2), (2, 0x60), (10, q[10]), (12, 2), (13, 55), (14, 1)])]);
    assert_eq!(v3, charging(55));
}

#[test]
fn steelseries() {
    let answers = |r: Vec<u8>| move |_: &[u8]| vec![r.clone()];
    let one = |product, r: Vec<u8>| ask(0x1038, product, answers(r));
    assert_eq!(one(0x12B3, vec![6, 0x12, 3, 80]), full(80));
    assert_eq!(one(0x12B3, vec![6, 0x12, 1, 80]), Reading::Away);
    assert_eq!(one(0x12AD, vec![6, 0x18, 45]), full(45));
    assert_eq!(one(0x12C2, vec![0xAA, 1, 0, 0x7F, 1]), charging(50));
    assert_eq!(one(0x12E0, report(64, &[(6, 4), (15, 8)])), full(50));
    assert_eq!(one(0x12E0, report(64, &[(6, 8), (15, 2)])), charging(100));
    assert_eq!(one(0x12E0, report(64, &[(6, 4), (15, 1)])), Reading::Away);
    assert_eq!(one(0x2290, report(64, &[(6, 77), (15, 8)])), full(77));
    assert_eq!(one(0x220E, starts(&[0xB0, 3, 3, 0], 64)), full(75));
    assert_eq!(one(0x220E, starts(&[0xB0, 1, 3, 0], 64)), Reading::Away);
    assert_eq!(one(0x2232, starts(&[0xB0, 3, 0, 66, 1], 64)), charging(66));
    assert_eq!(one(0x2202, starts(&[0xB0, 0, 2, 3], 64)), full(50));
    assert_eq!(one(0x22A1, starts(&[0xB0, 0, 83, 1], 64)), charging(83));
    assert_eq!(one(0x22A1, starts(&[0xB0, 0, 83, 0], 64)), Reading::Away);
    assert_eq!(one(0x230A, starts(&[0xB0, 0, 0, 3, 3, 90, 40], 64)), full(40));
    // Mice. The first counts in steps of five, with a mark for the cable.
    assert_eq!(one(0x1838, vec![0xD2, 11, 0]), full(50));
    assert_eq!(one(0x183A, vec![0x92, 0x80 | 21, 0]), charging(100));
    assert_eq!(one(0x1838, vec![0x40, 0xFF]), Reading::Away);
    assert_eq!(one(0x1890, vec![0xD2, 0, 42]), full(42));
    assert_eq!(one(0x1830, vec![70, 0, 0]), full(70));
    assert_eq!(one(0x1880, vec![0x92, 0, 33]), full(33));
}

#[test]
fn hyperx() {
    let cloud_3 = |on, plugged, percent| {
        ask(0x03F0, 0x05B7, move |q| {
            assert_eq!(q[0], 0x66);
            vec![match q[1] {
                0x82 => starts(&[0x66, 0x82, on], 62),
                0x8A => starts(&[0x66, 0x8A, plugged], 62),
                0x89 => starts(&[0x66, 0x89, 0, 0, percent], 62),
                other => panic!("asked for {other:02X}"),
            }]
        })
    };
    assert_eq!([cloud_3(1, 0, 61), cloud_3(1, 1, 61), cloud_3(0, 0, 61)], [full(61), charging(61), Reading::Away]);
    let cloud_2 = ask(0x03F0, 0x018B, |q| {
        assert_eq!(&q[..3], [6, 0xFF, 0xBB]);
        vec![if q[3] == 2 { report(62, &[(0, 6), (1, 0xFF), (2, 0xBB), (3, 2), (7, 48)]) } else { report(62, &[(0, 6), (1, 0xFF), (2, 0xBB), (3, 3), (4, 1)]) }]
    });
    assert_eq!(cloud_2, charging(48));
    let kingston = ask(0x0951, 0x1718, |q| {
        assert_eq!((q[0], q[14], q[15]), (6, 0xBB, 2));
        vec![report(62, &[(0, 0x0B), (2, 0xBB), (3, 2), (7, 91)])]
    });
    assert_eq!(kingston, full(91));
    let haste = |linked, state| {
        ask(0x03F0, 0x0F98, move |q| {
            vec![if q[..2] == [0x52, 1] { starts(&[0x53, 1, linked], 64) } else { assert_eq!(q[..2], [0x50, 2]); starts(&[0x51, 2, 57, state], 64) }]
        })
    };
    assert_eq!([haste(1, 0), haste(1, 1), haste(0, 0)], [full(57), charging(57), Reading::Away]);
    assert_eq!(ask(0x03F0, 0x028E, |_| vec![starts(&[0x51, 0, 0, 0, 82, 0], 64)]), full(82));
    // The first Cloud Flight says millivolts.
    let flight = |mv: u16| ask(0x0951, 0x16C4, move |_| vec![starts(&[0, 0, 0, (mv >> 8) as u8, mv as u8], 20)]);
    assert_eq!([flight(4200), flight(4000), flight(3600)], [Reading::Filling, full(100), full(4)]);
    let Reading::Level { percent, .. } = flight(3800) else { panic!() };
    assert!((30..70).contains(&percent), "{percent}");
}

#[test]
fn corsair() {
    let void = |percent, state| ask(0x1B1C, 0x0A14, move |q| { assert_eq!(q, [0xC9, 0x64]); vec![vec![0x64, 0, percent, 0xB1, state]] });
    assert_eq!([void(0x80 | 44, 1), void(44, 5), void(44, 0)], [full(44), charging(44), Reading::Away]);

    // A receiver with a keyboard at 1 and a mouse at 2, that wants the short way of asking.
    let mut line = Made::new(|q: &[u8]| {
        if q[0] != 0x02 {
            return vec![];
        }
        assert_eq!(q[2], 0x02, "only ever reads");
        let value: u32 = match (q[1], q[3]) {
            (0x08, 0x36) => 0b110,
            (0x09, 0x0F) => 900,
            (0x0A, 0x0F) => 634,
            (0x09, 0x12) => 0x1BB0,
            (0x0A, 0x12) => 0x1B66,
            (0x09, 0x10) => 2,
            (0x0A, 0x10) => 1,
            other => panic!("asked for {other:02X?}"),
        };
        vec![[&[0x02, q[1] & 7, 0x02, 0x00][..], &value.to_le_bytes()].concat()]
    });
    let all = Bragi::new(&mut line).batteries().unwrap();
    assert_eq!(all, [(0x09, Some(0x1BB0), full(90)), (0x0A, Some(0x1B66), charging(63))]);
    // Silent, as when another program has it to itself.
    assert_eq!(Bragi::new(&mut Made::new(|_| vec![])).batteries().unwrap(), []);
}

#[test]
fn asus() {
    let mouse = |product, percent, other, plugged| ask(0x0B05, product, move |q| { assert_eq!(q[..3], [0, 0x12, 7]); vec![report(64, &[(0, 0x12), (1, 7), (4, percent), (6, other), (9, plugged)])] });
    assert_eq!([mouse(0x1A94, 81, 0, 0), mouse(0x1A92, 81, 0, 1), mouse(0x1A94, 0, 0, 0)], [full(81), charging(81), Reading::Away]);
    assert_eq!([mouse(0x18E5, 3, 0, 0), mouse(0x18B4, 1, 2, 0)], [full(75), full(50)]);
    assert_eq!(ask(0x0B05, 0x1A94, |_| vec![starts(&[0xFF, 0xAA], 64)]), Reading::Away);
    let headset = ask(0x0B05, 0x1AFA, |q| vec![if q[2] == 7 { report(64, &[(0, 0xCC), (1, 0x12), (2, 7), (6, 54)]) } else { report(64, &[(0, 0xCC), (1, 0x12), (2, 8), (5, 1)]) }]);
    assert_eq!(headset, charging(54));
    let mut omni = Made::new(|q: &[u8]| { assert_eq!(q[..3], [1, 0xA0, 0]); vec![report(64, &[(0, 1), (1, 0xA0), (5, 0x94), (6, 0x1A), (9, 0x18), (10, 0x1B)])] });
    assert_eq!(asus::paired(&mut omni).unwrap(), [0x1A94, 0x1B18]);
}

#[test]
fn compx_and_bitmouse() {
    // Sent by someone's real mouse, as their notes have it: asking for the level.
    let mut line = Made::new(|q: &[u8]| {
        assert_eq!((q.len(), q[16]), (17, compx::check(&q[..16])));
        let mut r = report(17, &[(0, 8), (1, q[1])]);
        match q[1] {
            3 => r[6] = 1,
            4 => (r[6], r[7], r[8], r[9]) = (85, 0, 0x0F, 0xA0),
            other => panic!("asked for {other:02X}"),
        }
        r[16] = compx::check(&r[..16]);
        // One that got garbled on the way comes first.
        let mut bad = r.clone();
        bad[6] ^= 0x10;
        vec![bad, r]
    });
    assert_eq!(ask_line(0x3554, 0xF58A, &mut line), full(85));
    assert_eq!(line.asked[1], [8, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x49]);
    let off = ask(0x373B, 0x1085, |q| {
        assert_eq!(q[1], 3, "nothing more is asked while it isn't there");
        let mut r = report(17, &[(0, 8), (1, 3)]);
        r[16] = compx::check(&r[..16]);
        vec![r]
    });
    assert_eq!(off, Reading::Away);

    let bit = |product, target| {
        ask(0x373B, product, move |q| {
            assert_eq!((q.len(), q[0], q[2], q[3], q[5], q[7]), (64, 8, 0x72, 2, target, 1));
            assert_eq!(q[1], q[2..].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
            let value = match q[6] { 7 => 66, 0x0F => 0, other => panic!("asked for {other:02X}") };
            vec![starts(&[8, 0x72, 1, 0, target, q[6], 1, value], 64)]
        })
    };
    assert_eq!([bit(0x1155, 1), bit(0x1302, 1)], [full(66), full(66)]);
    assert_eq!(ask(0x373B, 0x1302, |q| vec![starts(&[8, 0x72, 0xFF, 0, 1, q[6], 1, 66], 64)]), Reading::Away);
}

#[test]
fn glorious_and_the_others_with_the_same_part() {
    let one = |maker, product, start: [u8; 9]| {
        ask(maker, product, move |q| {
            assert_eq!((q.len(), q[..8].to_vec()), (65, vec![0, 0, 0, 2, 2, 0, 0x83, 0]));
            vec![start.to_vec()]
        })
    };
    assert_eq!(one(0x258A, 0x2022, [0, 0xA1, 0, 2, 2, 0, 0x83, 0, 71]), full(71));
    assert_eq!(one(0x258A, 0x2011, [0, 0xA1, 0, 2, 2, 0, 0x83, 1, 71]), charging(71));
    assert_eq!(one(0x258A, 0x2022, [0, 0xA4, 0, 2, 2, 0, 0x83, 0, 0]), Reading::Away);
    // Without the number of the report in front.
    assert_eq!(one(0x37B0, 0x000B, [0xA1, 0, 2, 2, 0, 0x83, 0, 58, 0]), full(58));
    assert_eq!(one(0x37B0, 0x000B, [0xA1, 0, 2, 2, 0, 0x83, 0, 0, 0]), Reading::Away);
    assert_eq!(one(0x33E4, 0x5817, [0, 0xA1, 0, 2, 2, 0, 0x83, 0, 99]), full(99));
    assert_eq!(one(0x36A7, 0xA883, [0, 0xA2, 0, 2, 2, 0, 0x83, 0, 40]), full(40));
}

#[test]
fn the_makers_with_a_few_models() {
    let endgame = |state| ask(0x3367, 0x1970, move |q| { assert_eq!(q[..3], [0xA1, 0xB4, 0]); vec![report(64, &[(0, 0xA1), (1, state), (16, 63)])] });
    assert_eq!([endgame(1), endgame(8)], [full(63), Reading::Away]);
    assert_eq!(ask(0x2516, 0x01B7, |q| { assert_eq!(q[..4], [0, 0x46, 0x81, 0]); vec![report(64, &[(0, 0x47), (1, 0x81), (2, 0x50), (10, 88), (11, 1)])] }), charging(88));
    let vaxee = ask(0x3057, 0x1002, |q| { assert_eq!((q[0], q[1], q[3], q[4]), (0x0E, 0xA5, 1, 1)); vec![report(64, &[(0, 0x0E), (1, 0xA5), (2, q[2]), (4, 1), (5, if q[2] == 0x0B { 13 } else { 0 })])] });
    assert_eq!(vaxee, full(65));
    assert_eq!(ask(0x1915, 0xAE1C, |_| vec![report(32, &[(0, 5), (1, 0x15), (9, 34), (12, 1)])]), full(34));
    assert_eq!(ask(0x1915, 0xAE1C, |_| vec![report(32, &[(0, 5), (1, 0x15), (9, 34)])]), Reading::Away);
    assert_eq!(ask(0x093A, 0xEB02, |q| vec![report(16, &[(0, 6), (1, q[1]), (8, match q[1] { 0x13 => 1, 0x12 => 29, _ => 0 })])]), full(29));
    let zowie = |mv: u16, percent| ask(0x04A5, 0x8006, move |q| { assert_eq!(q[..3], [0, 0xA5, 3]); vec![starts(&[mv as u8, (mv >> 8) as u8, percent], 64)] });
    assert_eq!([zowie(3900, 52), zowie(4000, 0), zowie(0, 0), zowie(9000, 52)], [full(52), full(75), Reading::Away, Reading::Away]);
    let maxwell = |product, level| {
        let mut line = Made::new(|q: &[u8]| { assert_eq!((q.len(), q[..9].to_vec()), (62, vec![6, 7, 0x80, 5, 0x5A, 3, 0, 0xD6, 0x0C])); vec![] });
        // First that it understood, then the level.
        line.fetched = starts(&[7, 0, 0x5B, 3, 0, 0xD6, 0x0C, 0, 0, 5, 0xD6, 0x0C, 0, 0, level], 62);
        ask_line(0x3329, product, &mut line)
    };
    assert_eq!([maxwell(0x4B19, 77), maxwell(0x4B1A, 77), maxwell(0x4B19, 0)], [full(77), charging(77), Reading::Away]);
    let shared = |state| ask(0x3837, 0x6045, move |q| { assert_eq!(q[..3], [0x55, 0x65, 1]); vec![starts(&[0x55, 0x65, 47, state], 64)] });
    assert_eq!([shared(2), shared(3), shared(0x1A)], [full(47), charging(47), Reading::Away]);
}

#[test]
fn logitech_headsets() {
    // Its battery is at place 5 and says a voltage.
    let one = |product, mv: u16, state| {
        ask(0x046D, product, move |q| {
            assert_eq!((q[0], q[1]), (0x11, 0xFF));
            let mut r = report(20, &[(0, 0x11), (1, 0xFF), (2, q[2]), (3, q[3])]);
            if q[2] == 0 { assert_eq!(q[4..6], [0x1F, 0x20]); r[4] = 5 } else { (r[4], r[5], r[6]) = ((mv >> 8) as u8, mv as u8, state) }
            vec![r]
        })
    };
    assert_eq!([one(0x0AB5, 3818, 1), one(0x0AB5, 3818, 3), one(0x0AB5, 0, 0)], [full(50), Reading::Filling, Reading::Away]);
}

#[test]
fn logitechs_newer_headsets() {
    let one = |product: u16, level: u8, state: u8, on: bool| {
        ask(0x046D, product, move |q| {
            let mark: &[u8] = if product == 0x0AF7 { &[0x51] } else { &[0x50, 0x23] };
            let words = &q[mark.len() + 2..][..usize::from(q[mark.len()]) - 1];
            let says = |words: &[u8]| starts(&[mark, &[words.len() as u8 + 1, 0], words].concat(), 64);
            if words == [0, 1, 0, 3] {
                return vec![says(&[0, 1, 4, 0])];
            }
            assert_eq!((words[0], words[1], words[6]), (4, 0x11, 1));
            if !on {
                return vec![says(&[0xFF, 4, 0x11, 9])];
            }
            vec![match words[5] {
                0 => { assert_eq!(words[7..], [1, 4]); says(&[4, 0x10, 0, 6, 0, 0, 1, 9, 0]) }
                9 => says(&[4, 0x10, 0, 6, 0, 9, 1, level, 0, state]),
                other => panic!("asked for {other:02X}"),
            }]
        })
    };
    assert_eq!([one(0x0AF7, 71, 0, true), one(0x0B18, 71, 2, true), one(0x0B18, 71, 2, false)], [full(71), charging(71), Reading::Away]);
    let a50x = ask(0x046D, 0x0B0B, |q| { assert_eq!(q[..6], [2, 0x0C, 3, 0, 6, 0x0C]); vec![starts(&[2, 0x0C, 6, 0, 6, 0x0C, 39, 0, 0], 64)] });
    assert_eq!(a50x, full(39));
    let a50 = ask(0x9886, 0x002C, |q| vec![match q[1] { 0x54 => starts(&[2, 2, 1, 1], 64), 0x7C => starts(&[2, 2, 1, 0x80 | 60], 64), other => panic!("asked for {other:02X}") }]);
    assert_eq!(a50, charging(60));
}

#[test]
fn what_is_behind_a_logitech_receiver() {
    let names: [&[u8]; 2] = [b"M705", b"K520"];
    let mut line = Made::new(|q: &[u8]| {
        assert_eq!((q.len(), q[..4].to_vec()), (7, vec![0x10, 0xFF, 0x83, 0xB5]));
        let place = usize::from(q[4] & 0x0F);
        // Place 1 is a mouse, 2 a keyboard, and the others are free.
        vec![match q[4] {
            0x20 | 0x21 => report(20, &[(0, 0x11), (1, 0xFF), (2, 0x83), (3, 0xB5), (4, q[4]), (11, if place == 0 { 2 } else { 1 })]),
            0x40 | 0x41 => starts(&[&[0x11, 0xFF, 0x83, 0xB5, q[4], names[place].len() as u8], names[place]].concat(), 20),
            _ => vec![0x10, 0xFF, 0x8F, 0x83, 0xB5, 0x03, 0],
        }]
    });
    assert_eq!(logitech::taken(&mut line, false).unwrap(), Some(vec![(1, Some("M705".into())), (2, None)]));
    assert_eq!(logitech::taken(&mut Made::new(|_| vec![]), false).unwrap(), None);
    // One that speaks the first version says so, and is asked the other way.
    let mut old = Made::new(|q: &[u8]| vec![if q[0] == 0x11 { vec![0x10, q[1], 0x8F, q[2], q[3], 1, 0] } else { assert_eq!(q[2..4], [0x81, 0x0D]); vec![0x10, q[1], 0x81, 0x0D, 67, 0, 0x30] }]);
    assert_eq!(logitech::battery(&mut old, 2), Err(logitech::Fault::Old));
    assert_eq!(logitech::old_battery(&mut old, 2), Ok(full(67)));
}

#[test]
fn an_old_logitech_mouse_that_charges() {
    // The upper half of the last byte: in use, charging, full, and something's wrong.
    let ask = |state| logitech::old_battery(&mut Made::new(|q: &[u8]| vec![vec![0x10, q[1], 0x81, 0x0D, 67, 0, state]]), 2);
    assert_eq!([0x30, 0x50, 0x90, 0xD0].map(ask), [Ok(full(67)), Ok(charging(67)), Ok(charging(67)), Ok(full(67))]);
}

#[test]
fn a_receiver_that_leaves_one_question_out_still_has_the_others() {
    let mut line = Made::new(|q: &[u8]| match q[4] {
        // Nothing comes back about the second place in time. The third is a mouse, and the others are free.
        0x21 => vec![],
        0x22 => vec![report(20, &[(0, 0x11), (1, 0xFF), (2, 0x83), (3, 0xB5), (4, q[4]), (11, 2)])],
        0x42 => vec![starts(b"\x11\xFF\x83\xB5\x42\x04M705", 20)],
        _ => vec![vec![0x10, 0xFF, 0x8F, 0x83, 0xB5, 0x03, 0]],
    });
    assert_eq!(logitech::taken(&mut line, false).unwrap(), Some(vec![(2, Some(String::new())), (3, Some("M705".into()))]));
}

#[test]
fn logitech_names() {
    let name = |kind: u8, called: &'static str| {
        let mut line = Made::new(move |q: &[u8]| {
            let mut r = report(20, &[(0, 0x11), (1, 1), (2, q[2]), (3, q[3])]);
            match (q[2], q[3] >> 4) {
                (0, 0) => { assert_eq!(q[4..6], [0, 5]); r[4] = 3 }
                (3, 0) => r[4] = called.len() as u8,
                (3, 1) => called.as_bytes()[usize::from(q[4])..].iter().take(16).zip(4..).for_each(|(b, at)| r[at] = *b),
                (3, 2) => r[4] = kind,
                other => panic!("asked for {other:?}"),
            }
            vec![r]
        });
        logitech::name(&mut line, 1).unwrap()
    };
    let mouse = |name: &str| Some((Device::Mouse, name.to_owned()));
    assert_eq!(name(3, "PRO X Wireless"), mouse("G Pro X Superlight"));
    assert_eq!(name(3, "PRO X SUPERLIGHT 2 Wireless Gaming Mouse"), mouse("G Pro X Superlight 2"));
    assert_eq!(name(3, "Wireless Mouse MX Master 3S"), mouse("MX Master 3S"));
    assert_eq!(name(0, "MX Keys"), None);
}

// ------------------------------------------------------------ any maker's

#[test]
fn bluetooth_devices() {
    let node = |id: &str, name: &str, percent, connected, class| bluetooth::Node { id: id.into(), name: name.into(), percent, connected, class, category: String::new() };
    let nodes = [
        // Headphones: the level is on one of the things they can do.
        node(r"BTHENUM\Dev_F84E17A1B2C3\8&1&0&BLUETOOTHDEVICE_F84E17A1B2C3", "WH-1000XM5", None, Some(true), Some(0x240404)),
        node(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001054C_PID&0DF0\8&1&0&F84E17A1B2C3_C00000000", "WH-1000XM5 Hands-Free AG", Some(70), None, None),
        // A mouse of the newer kind, that's off.
        node(r"BTHLE\Dev_AABBCCDDEEFF\8&2&0&aabbccddeeff", "MX Anywhere 3", Some(55), Some(false), None),
        // A keyboard, a speaker, and headphones that never said a level.
        node(r"BTHLE\Dev_111111111111\1", "Keys", Some(80), Some(true), None),
        node(r"BTHENUM\Dev_222222222222\1", "Boom", Some(80), Some(true), Some(0x240414)),
        node(r"BTHENUM\Dev_333333333333\1", "Quiet ones", None, Some(true), Some(0x240418)),
    ];
    let found = bluetooth::gather(&nodes, |at| at == "AABBCCDDEEFF", |at| at == "111111111111", |_| false);
    let mut short: Vec<_> = found.iter().map(|f| (f.name.as_str(), f.kind, f.reading, f.link)).collect();
    short.sort_by_key(|f| f.0);
    assert_eq!(short, [("MX Anywhere 3", Device::Mouse, Reading::Away, Link::Bluetooth), ("WH-1000XM5", Device::Headset, full(70), Link::Bluetooth)]);
}

#[test]
fn the_standard_field() {
    let all = [(50, 0, 100), (128, 0, 255), (3, 0, 4), (0, 0, 100), (101, 0, 100), (5, 5, 5)].map(|(v, a, b)| standard::scaled(v, a, b));
    assert_eq!(all, [Some(50), Some(50), Some(75), None, None, None]);
}
