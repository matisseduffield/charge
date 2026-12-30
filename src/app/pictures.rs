//! Pictures of the popup without a window: the triangles a frame is made of, filled in by hand the way the graphics card does it.
//!
//! `CHARGE_PICTURES=<folder> cargo test pictures -- --ignored` puts one of each scene in that folder. Everything in them is made up.


use super::*;
use eframe::{
    egui::{ClippedPrimitive, ImageData, Mesh, TextureId, epaint::Primitive, epaint::textures::TexturesDelta},
    epaint::ClippedShape,
};

/// What the last frame drew, and the pictures and letters it was drawn with.
#[derive(Default)]
pub struct Paper {
    textures: std::collections::HashMap<TextureId, ([usize; 2], Vec<Color32>)>,
    pub shapes: Vec<ClippedShape>,
}

impl Paper {
    pub fn take(&mut self, mut delta: TexturesDelta, shapes: Vec<ClippedShape>) {
        for (id, changes) in delta.set.drain() {
            for change in changes {
                let ImageData::Color(image) = change.image;
                let Some([left, top]) = change.pos else {
                    self.textures.insert(id, (image.resolution(), image.pixels().to_vec()));
                    continue;
                };
                let (size, dots) = self.textures.get_mut(&id).expect("a part of a texture that isn't there");
                for (y, line) in image.pixels().chunks_exact(image.resolution()[0]).enumerate() {
                    let start = (top + y) * size[0] + left;
                    dots[start..start + line.len()].copy_from_slice(line);
                }
            }
        }
        for id in delta.free.drain() {
            self.textures.remove(&id);
        }
        self.shapes = shapes;
    }

    /// This many points of the frame from the top left, `scale` dots to a point, on a plain colour.
    pub fn draw(&self, ctx: &egui::Context, size: Vec2, scale: f32, back: Color32) -> image::RgbaImage {
        let wide = (size * scale).round();
        let mut out = Sheet { wide: wide.x as usize, high: wide.y as usize, dots: vec![floats(back); wide.x as usize * wide.y as usize] };
        for ClippedPrimitive { clip_rect, primitive } in ctx.tessellate(self.shapes.clone(), scale) {
            let Primitive::Mesh(mesh) = primitive else { continue };
            let clip = Rect::from_min_max((clip_rect.min.to_vec2() * scale).round().to_pos2(), (clip_rect.max.to_vec2() * scale).round().to_pos2());
            out.fill(&mesh, clip, scale, &self.textures[&mesh.texture_id]);
        }
        image::RgbaImage::from_fn(out.wide as u32, out.high as u32, |x, y| image::Rgba(out.dots[y as usize * out.wide + x as usize].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)))
    }
}

fn floats(colour: Color32) -> [f32; 4] {
    colour.to_array().map(|c| f32::from(c) / 255.0)
}

struct Sheet {
    wide: usize,
    high: usize,
    dots: Vec<[f32; 4]>,
}

impl Sheet {
    fn fill(&mut self, mesh: &Mesh, clip: Rect, scale: f32, texture: &([usize; 2], Vec<Color32>)) {
        let clip = clip.intersect(Rect::from_min_size(Pos2::ZERO, vec2(self.wide as f32, self.high as f32)));
        for three in mesh.indices.chunks_exact(3) {
            let mut corners = [0, 1, 2].map(|i| &mesh.vertices[three[i] as usize]);
            let mut at = corners.map(|corner| corner.pos * scale);
            let cross = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
            let mut area = cross(at[0], at[1], at[2]);
            if area == 0.0 {
                continue;
            }
            if area < 0.0 {
                corners.swap(1, 2);
                at.swap(1, 2);
                area = -area;
            }
            let colours = corners.map(|corner| floats(corner.color));
            let around = Rect::from_points(&at).intersect(clip);
            if !around.is_positive() {
                continue;
            }
            for y in around.top().floor() as usize..(around.bottom().ceil() as usize).min(self.high) {
                for x in around.left().floor() as usize..(around.right().ceil() as usize).min(self.wide) {
                    let middle = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    if !clip.contains(middle) {
                        continue;
                    }
                    // How much each corner counts. A dot right on the edge of two triangles belongs to only one of them.
                    let part = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| {
                        let (way, much) = (at[b] - at[a], cross(at[a], at[b], middle));
                        let mine = way.y < 0.0 || (way.y == 0.0 && way.x > 0.0);
                        if much > 0.0 || (much == 0.0 && mine) { much / area } else { -1.0 }
                    });
                    if part.iter().any(|part| *part < 0.0) {
                        continue;
                    }
                    let mix = |of: [f32; 3]| of[0] * part[0] + of[1] * part[1] + of[2] * part[2];
                    let dot = looked_up(texture, mix(corners.map(|c| c.uv.x)), mix(corners.map(|c| c.uv.y)));
                    let ink: [f32; 4] = std::array::from_fn(|i| dot[i] * mix([colours[0][i], colours[1][i], colours[2][i]]));
                    let under = &mut self.dots[y * self.wide + x];
                    *under = std::array::from_fn(|i| ink[i] + under[i] * (1.0 - ink[3]));
                }
            }
        }
    }
}

/// Between the four nearest dots of a texture.
fn looked_up((size, dots): &([usize; 2], Vec<Color32>), u: f32, v: f32) -> [f32; 4] {
    let (x, y) = (u * size[0] as f32 - 0.5, v * size[1] as f32 - 0.5);
    let dot = |x: f32, y: f32| floats(dots[(y.max(0.0) as usize).min(size[1] - 1) * size[0] + (x.max(0.0) as usize).min(size[0] - 1)]);
    let (left, top) = (x.floor(), y.floor());
    let (right, down) = (x - left, y - top);
    let four = [(dot(left, top), (1.0 - right) * (1.0 - down)), (dot(left + 1.0, top), right * (1.0 - down)), (dot(left, top + 1.0), (1.0 - right) * down), (dot(left + 1.0, top + 1.0), right * down)];
    std::array::from_fn(|i| four.iter().map(|(dot, part)| dot[i] * part).sum())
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
    let save = |name: &str, s: &Screen| s.paper.draw(&s.ctx, s.size(), 2.0, WALL).save(folder.join(format!("{name}.png"))).unwrap();
    let new = || Screen::sized(level(72), level(38), 2.0);
    let mut s = new();
    s.open(false);
    save("popup", &s);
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
    std::thread::scope(|threads| for (name, section) in [("devices", Section::Devices), ("icon", Section::Icon), ("messages", Section::Messages), ("general", Section::General), ("about", Section::About)] {
        let (save, new) = (&save, &new);
        threads.spawn(move || {
        let mut s = new();
        s.settings(section);
        save(name, &s);
        if matches!(section, Section::Icon | Section::Messages | Section::General) {
            s.press("Advanced options");
            save(&format!("{name} advanced"), &s);
        }
        match section {
            Section::Icon => s.press("Both"),
            Section::Messages => s.press("Low battery"),
            Section::General => s.press("Reset every setting"),
            Section::Devices => s.press("Show the headset"),
            Section::About => return,
        }
        save(&format!("{name} changed"), &s);
        });
    });
}
