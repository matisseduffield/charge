//! Pictures of the popup without a window.
//!
//! `CHARGE_PICTURES=<folder> cargo test pictures -- --ignored` puts one of each scene in that folder. Everything in them is made up.

use super::*;
use look::RED;
pub use popup::paper::Paper;

fn picture(paper: &Paper, ctx: &egui::Context, size: Vec2, scale: f32) -> image::RgbaImage {
    let (wide, high, dots) = paper.draw(ctx, size, scale, WALL);
    image::RgbaImage::from_raw(wide as u32, high as u32, dots.into_flattened()).unwrap()
}

const WALL: Color32 = Color32::from_rgb(0x3A, 0x55, 0x5E);

/// `CHARGE_PICTURES=<folder> cargo test pictures -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn pictures() {
    use renew::Stage;
    use settings::Section;
    use tests::{Screen, level};
    let folder = std::path::PathBuf::from(std::env::var_os("CHARGE_PICTURES").expect("CHARGE_PICTURES says where they go"));
    let save = |name: &str, s: &Screen| picture(&s.paper, &s.ctx, s.size(), 2.0).save(folder.join(format!("{name}.png"))).unwrap();
    let new = || Screen::sized(level(72), level(38), 2.0);
    let mut s = new();
    s.open(false);
    save("popup", &s);
    s.app.updates.pretend_new();
    s.open(false);
    save("asks", &s);
    s.app.updates.answer(renew::Answer::Itself);
    s.settings(Section::About);
    save("asks about", &s);
    let mut s = new();
    s.open(false);
    for (name, stage) in [("found", Stage::Found), ("getting", Stage::Getting(62)), ("trouble", Stage::Trouble("No internet".into())), ("done", Stage::Done)] {
        tests::found(&s, stage);
        for page in [Page::Rings, Page::News] {
            s.app.page = page;
            s.wait(0.5);
            save(&format!("update {name} {page:?}"), &s);
        }
    }
    tests::found(&s, Stage::Quiet);
    s.app.page = Page::Rings;
    s.wait(0.5);
    save("update later", &s);
    s.open(true);
    save("update menu", &s);
    let mut s = new();
    s.settings(Section::About);
    tests::found(&s, Stage::Found);
    s.wait(0.5);
    save("update about", &s);
    let mut s = Screen::sized(charge::Reading::Missing, charge::Reading::Missing, 2.0);
    s.open(false);
    save("empty", &s);
    s.press("Look again");
    save("empty looking", &s);
    s.app.reader.answered();
    std::thread::sleep(Duration::from_millis(700));
    s.wait(0.5);
    save("empty looked", &s);
    s.settings(Section::Devices);
    save("empty devices", &s);
    let mut s = Screen::sized(level(72), charge::Reading::Missing, 2.0);
    s.open(false);
    save("only a mouse", &s);
    let mut s = Screen::of(&[(Device::Mouse, "Viper V3 Pro", level(64))], 2.0);
    s.settings(Section::Devices);
    save("one device", &s);
    let mut s = Screen::of(&[(Device::Mouse, "Viper V3 Pro", level(64)), (Device::Mouse, "MX Master 3S", level(31))], 2.0);
    s.open(false);
    save("two mice", &s);
    s.app.open_settings(Section::Devices);
    s.wait(1.0);
    save("two mice devices", &s);
    let mut s = Screen::of(&tests::HOUSE, 2.0);
    s.settings(Section::Devices);
    save("nine devices", &s);
    let mut s = Screen::of(&tests::HOUSE[..6], 2.0);
    for item in &mut s.app.reader.kept.lock().unwrap().devices {
        for i in 0..=36u64 {
            if item.id < 4 {
                item.known.hear(level(80 - (i / 9) as u8), 1000 + i * 300, &Prefs::default());
            }
        }
    }
    s.app.reader.choose(|prefs| prefs.time_left = true).unwrap();
    s.open(false);
    save("six with the time left", &s);
    let mut desk = tests::HOUSE;
    desk[3] = (Device::Headset, "WH-1000XM5", level(90));
    for many in [3, 4, 5, 9] {
        let mut s = Screen::of(&desk[..many], 2.0);
        s.open(false);
        save(&format!("{many} devices"), &s);
    }
    for (name, pad) in [("percent", level(65)), ("rough", charge::Reading::Rough { step: charge::Step::Medium, charging: false }), ("off", charge::Reading::Away), ("on", charge::Reading::On)] {
        let mut s = Screen::of(&[(Device::Mouse, "G Pro X Superlight", level(72)), (Device::Headset, "Cloud Alpha Wireless", level(38)), (Device::Controller, "Xbox Controller", level(65))], 2.0);
        tests::lived(&s);
        if pad == charge::Reading::On {
            s.app.reader.kept.lock().unwrap().devices[2].known = Default::default();
        }
        s.app.reader.kept.lock().unwrap().devices[2].known.hear(pad, reader::clock(), &Prefs::default());
        s.open(false);
        save(&format!("controller {name}"), &s);
        s.point("Mouse");
        save(&format!("controller {name} pointed"), &s);
        for one in ["Mouse", "Headset", "Controller"] {
            s.open(false);
            s.press(one);
            save(&format!("week {name} {one}"), &s);
        }
        s.app.open_settings(Section::Devices);
        s.wait(1.0);
        save(&format!("controller {name} devices"), &s);
    }
    let mut s = Screen::of(&[(Device::Mouse, "G Pro X Superlight", level(72)), (Device::Controller, "DualSense", level(65))], 2.0);
    s.open(false);
    save("mouse and controller", &s);
    let mut s = new();
    s.open(true);
    s.point("Settings");
    save("menu", &s);
}

/// The settings, page by page: `CHARGE_PICTURES=<folder> cargo test settings_pictures -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn settings_pictures() {
    use settings::Section;
    use tests::{Screen, level};
    let folder = std::path::PathBuf::from(std::env::var_os("CHARGE_PICTURES").expect("CHARGE_PICTURES says where they go"));
    let save = |name: &str, s: &Screen| picture(&s.paper, &s.ctx, s.size(), 2.0).save(folder.join(format!("{name}.png"))).unwrap();
    let new = || Screen::sized(level(72), level(38), 2.0);
    for many in [1, 4, 9] {
        let mut s = Screen::of(&tests::HOUSE[..many], 2.0);
        s.settings(Section::Devices);
        save(&format!("{many} devices settings"), &s);
    }
    std::thread::scope(|threads| for (name, section) in [("devices", Section::Devices), ("icon", Section::Icon), ("messages", Section::Messages), ("general", Section::General), ("about", Section::About)] {
        let (save, new) = (&save, &new);
        threads.spawn(move || {
        let mut s = new();
        s.settings(section);
        save(name, &s);
        match section {
            Section::Icon => s.press("Number"),
            Section::Messages => s.press("Low battery"),
            Section::General => s.press("Reset settings"),
            Section::Devices => s.press("Show the headset"),
            Section::About => return,
        }
        save(&format!("{name} changed"), &s);
        if section == Section::Icon {
            s.press("On the taskbar");
            save("icon away", &s);
            s.escape();
            s.open(false);
            save("popup without an icon", &s);
            s.menu();
            save("menu without an icon", &s);
        }
        });
    });
}

/// Ways a low battery could be told, on a made-up desktop. `CHARGE_PICTURES=<folder> cargo test looks_of_a_card -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn looks_of_a_card() {
    use charge::keep::{News, Told};
    let folder = std::path::PathBuf::from(std::env::var_os("CHARGE_PICTURES").expect("CHARGE_PICTURES says where they go"));
    let size = vec2(560.0, 330.0);
    let bar = 48.0;
    let turns = ring::USUAL;
    let low = |kind: Device, label: &str, percent| Told { id: 1, kind, label: label.into(), percent, step: None, what: News::Low };
    for (name, look) in [("a", 0), ("a pointed", 1), ("a headset", 2), ("a full", 3), ("b", 4), ("c", 5)] {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(2.0);
        look::style(&ctx);
        let mut paper = Paper::default();
        for i in 0..90 {
            let point = if look == 1 { pos2(480.0, 235.0) } else { pos2(20.0, 20.0) };
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(f64::from(i) / 60.0), events: vec![egui::Event::PointerMoved(point)], ..Default::default() };
            let out = ctx.run_ui(input, |ui| {
                let painter = ui.painter().clone();
                let whole = Rect::from_min_size(Pos2::ZERO, size);
                let mut wall = egui::Mesh::default();
                for (at, ink) in [(whole.left_top(), (0x2B, 0x3A, 0x55)), (whole.right_top(), (0x4A, 0x4E, 0x78)), (whole.right_bottom(), (0x8A, 0x6A, 0x7E)), (whole.left_bottom(), (0x3A, 0x55, 0x6E))] {
                    wall.colored_vertex(at, Color32::from_rgb(ink.0, ink.1, ink.2));
                }
                wall.add_triangle(0, 1, 2);
                wall.add_triangle(0, 2, 3);
                painter.add(wall);
                let bottom = size.y - bar;
                painter.rect_filled(Rect::from_min_max(pos2(0.0, bottom), size.to_pos2()), 0.0, Color32::from_black_alpha(120));
                painter.text(pos2(size.x - 16.0, bottom + 16.0), Align2::RIGHT_CENTER, "18:05", medium(12.5), TEXT);
                painter.text(pos2(size.x - 16.0, bottom + 33.0), Align2::RIGHT_CENTER, "30/12/2026", medium(12.5), TEXT);
                let icon = pos2(size.x - 116.0, bottom + bar / 2.0);
                paint::circle(&painter, icon, 7.0, 2.6, white(80));
                paint::line(&painter, &paint::arc(icon, 7.0, 0.0, 0.18), false, 2.6, RED);
                match look {
                    0..=3 => {
                        let sheet = Rect::from_min_size(pos2(size.x - 288.0 - 14.0, bottom - 72.0 - 14.0), vec2(288.0, 72.0));
                        let mut told = match look {
                            2 => low(Device::Headset, "Headset", 15),
                            _ => low(Device::Mouse, "Mouse", 18),
                        };
                        if look == 3 {
                            (told.percent, told.what) = (100, News::Full);
                        }
                        card::draw(ui, sheet, &told, turns, 1.0);
                    }
                    4 => {
                        let sheet = Rect::from_min_size(pos2(size.x - 156.0 - 14.0, bottom - 172.0 - 14.0), vec2(156.0, 172.0));
                        look::sheet(&painter, sheet);
                        let mut known = charge::keep::Known::default();
                        known.hear(charge::Reading::Level { percent: 18, charging: false }, 1000, &Prefs::default());
                        let mut face = known.face(Device::Mouse, "Mouse", "");
                        face.awake = true;
                        dial(ui, (1, Device::Mouse), &face, sheet.center_top() + vec2(0.0, 58.5), 1.0, turns);
                        painter.text(sheet.center_top() + vec2(0.0, 145.0), Align2::CENTER_CENTER, "Time to charge it", medium(12.5), QUIET);
                    }
                    _ => {
                        let sheet = Rect::from_min_size(pos2(size.x - 288.0 - 14.0, bottom - 84.0 - 14.0), vec2(288.0, 84.0));
                        look::sheet(&painter, sheet);
                        drawn(&painter, Device::Mouse, sheet.min + vec2(28.0, 28.0), 0.8, TEXT);
                        painter.text(sheet.min + vec2(48.0, 28.0), Align2::LEFT_CENTER, "Charge your mouse", bold(14.5), TEXT);
                        painter.text(sheet.right_top() + vec2(-18.0, 28.0), Align2::RIGHT_CENTER, "18%", bold(14.5), RED);
                        let track = Rect::from_min_size(sheet.min + vec2(18.0, 54.0), vec2(252.0, 10.0));
                        painter.rect_filled(track, 5.0, white(28));
                        painter.rect_filled(Rect::from_min_size(track.min, vec2(track.width() * 0.18, 10.0)), 5.0, RED);
                    }
                }
            });
            paper.take(out.textures_delta, out.shapes);
        }
        picture(&paper, &ctx, size, 2.0).save(folder.join(format!("{name}.png"))).unwrap();
    }
}
