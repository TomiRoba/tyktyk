//! Renders every drawing to a PNG for eyeballing, and writes assets/icon.ico.
//! cargo run --example artsheet -- out.png
use tiny_skia::*;
use tyktyk::{art, motion::Pose};

fn swap(pm: &mut Pixmap) {
    for p in pm.data_mut().chunks_exact_mut(4) {
        p.swap(0, 2);
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("output png");
    let mut pm = Pixmap::new(1500, 1150).unwrap();
    pm.fill(art::rgb(0x88AABB, 1.0));
    for i in 0..art::STYLES {
        let t = Transform::from_translate(130.0 + 290.0 * i as f32, 30.0).pre_scale(2.6, 2.6);
        art::draw_hand(&mut pm.as_mut(), i, 0xFFFFFF, t);
        art::draw_hand(&mut pm.as_mut(), i, [0xFF6A00, 0x222222, 0xF2C09A, 0x3B82F6, 0xFF7AB6][i],
            Transform::from_translate(60.0 + 130.0 * i as f32, 940.0).pre_scale(1.2, 1.2));
    }
    for l in 1..=5u8 {
        art::draw_flash(&mut pm.as_mut(), l, (150.0 + 290.0 * (l - 1) as f32, 480.0), 140.0);
    }
    let pose = Pose::REST;
    art::draw_pointer(&mut pm.as_mut(), 0, 0xFFFFFF, art::placement((760.0, 660.0), 1.0, 0.5, pose), pose);
    for (i, on) in [false, true].into_iter().enumerate() {
        let mut ic = Pixmap::new(64, 64).unwrap();
        art::draw_tray(&mut ic.as_mut(), 64.0, 0xFFFFFF, on);
        pm.draw_pixmap(40 + 80 * i as i32, 660, ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        let mut ic = Pixmap::new(16, 16).unwrap();
        art::draw_tray(&mut ic.as_mut(), 16.0, 0xFFFFFF, on);
        pm.draw_pixmap(40 + 80 * i as i32, 740, ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    let mut pngs = vec![];
    for (i, s) in [256u32, 64, 48, 32, 16].into_iter().enumerate() {
        let mut ic = Pixmap::new(s, s).unwrap();
        art::draw_app_icon(&mut ic.as_mut(), s as f32);
        pm.draw_pixmap(1180, 640 + [0, 260, 330, 385, 425][i], ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        swap(&mut ic);
        pngs.push((s, ic.encode_png().unwrap()));
    }
    swap(&mut pm);
    pm.save_png(out).unwrap();

    let mut ico = vec![0, 0, 1, 0, pngs.len() as u8, 0];
    let mut offset = 6 + 16 * pngs.len();
    for (s, d) in &pngs {
        let b = if *s == 256 { 0 } else { *s as u8 };
        ico.extend([b, b, 0, 0, 1, 0, 32, 0]);
        ico.extend((d.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += d.len();
    }
    pngs.iter().for_each(|(_, d)| ico.extend(d));
    std::fs::write("assets/icon.ico", ico).unwrap();
}
