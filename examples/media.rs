//! Pictures for the README, drawn by the app's own engine.
//! cargo run --release --example media -- out_dir
//! Writes banner.png, pointers.png and frames/NNN.png for the demo animation.
use std::path::Path;
use tiny_skia::*;
use tyktyk::{art, gfx::{Align, Surface}, motion::*};

fn save(s: &mut Surface, path: &Path) {
    let (w, h) = (s.w as u32, s.h as u32);
    let mut pm = Pixmap::new(w, h).unwrap();
    for (d, c) in pm.data_mut().chunks_exact_mut(4).zip(s.pixels().chunks_exact(4)) {
        d.copy_from_slice(&[c[2], c[1], c[0], 255]); // GDI text leaves alpha at zero
    }
    pm.save_png(path).unwrap();
}

fn fill(pm: &mut PixmapMut, r: (f32, f32, f32, f32), radius: f32, color: u32) {
    pm.fill_path(&art::round_rect(r.0, r.1, r.2, r.3, radius), &art::paint(art::rgb(color, 1.0)), FillRule::Winding, Transform::identity(), None);
}

fn pen(pm: &mut PixmapMut, pts: &[(f32, f32)], width: f32, color: u32) {
    if pts.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    pts[1..].iter().for_each(|p| pb.line_to(p.0, p.1));
    let st = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    pm.stroke_path(&pb.finish().unwrap(), &art::paint(art::rgb(color, 1.0)), &st, Transform::identity(), None);
}

fn banner(out: &Path) {
    let mut s = Surface::new(1280, 400).unwrap();
    {
        let mut pm = s.pixmap();
        pm.fill(art::rgb(art::SUN, 1.0));
        art::draw_flash(&mut pm, 4, (900.0, 165.0), 145.0);
        let pose = Pose::REST;
        art::draw_pointer(&mut pm, 0, 0xFFFFFF, art::placement((930.0, 135.0), 2.4, 0.42, pose), pose);
    }
    s.text(1.0, (80.0, 62.0, 720.0, 170.0), "TykTyk", 112.0, 800, art::INK, Align::Left);
    s.text(1.0, (86.0, 222.0, 720.0, 44.0), "A hand on a stick that taps along with every click", 27.0, 600, art::INK, Align::Left);
    s.text(1.0, (86.0, 264.0, 720.0, 40.0), "Free and open source, for Windows", 21.0, 400, art::INK, Align::Left);
    save(&mut s, &out.join("banner.png"));
}

fn pointers(out: &Path) {
    let mut s = Surface::new(1280, 300).unwrap();
    {
        let mut pm = s.pixmap();
        pm.fill(art::rgb(art::SUN, 1.0));
        for (i, color) in [0xFFFFFF, 0xFFFFFF, 0xF8D3B0, 0x3B82F6, 0xFFFFFF].into_iter().enumerate() {
            let x = 40.0 + 244.0 * i as f32;
            fill(&mut pm, (x, 30.0, 224.0, 240.0), 26.0, 0xFFF1C2);
            let k = [1.6, 1.7, 1.6, 1.9, 2.0][i];
            art::draw_hand(&mut pm, i, color, Transform::from_translate(x + 110.0, 70.0).pre_scale(k, k));
        }
    }
    save(&mut s, &out.join("pointers.png"));
}

const W: f32 = 960.0;
const H: f32 = 500.0;
const FPS: f64 = 25.0;

/// Time, x, y. The hand glides between stops.
const STOPS: [(f64, f32, f32); 11] = [
    (0.0, 250.0, 330.0), (0.5, 250.0, 330.0), (1.0, 340.0, 250.0), (1.5, 340.0, 250.0), (2.1, 560.0, 215.0),
    (4.0, 560.0, 215.0), (4.6, 815.0, 150.0), (4.9, 815.0, 150.0), (6.1, 815.0, 150.0), (6.5, 790.0, 190.0), (7.6, 250.0, 330.0),
];
const CLICKS: [f64; 8] = [1.05, 2.25, 2.45, 2.65, 2.85, 3.05, 3.25, 3.45];
const DRAW: (f64, f64) = (4.9, 6.1);

fn cursor(t: f64) -> (f32, f32) {
    if (DRAW.0..DRAW.1).contains(&t) {
        // One loop around the tallest bar.
        let a = ((t - DRAW.0) / (DRAW.1 - DRAW.0) * 6.6) as f32 - 0.9;
        let c = |a: f32| (752.0 + 82.0 * a.cos(), 230.0 + 118.0 * a.sin());
        return c(a);
    }
    let i = STOPS.iter().rposition(|s| s.0 <= t).unwrap_or(0);
    let (a, b) = (STOPS[i], STOPS[(i + 1).min(STOPS.len() - 1)]);
    let u = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)) as f32 } else { 0.0 };
    let u = u * u * (3.0 - 2.0 * u);
    (a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u)
}

fn slide(pm: &mut PixmapMut) {
    pm.fill(art::rgb(0xDCE6F2, 1.0));
    fill(pm, (60.0, 40.0, 840.0, 420.0), 22.0, 0xFFFFFF);
    fill(pm, (100.0, 76.0, 260.0, 24.0), 12.0, 0x1E1738);
    for (i, w) in [220.0, 190.0, 232.0, 150.0].into_iter().enumerate() {
        fill(pm, (100.0, 130.0 + 30.0 * i as f32, w, 12.0), 6.0, 0xC9D3E0);
    }
    fill(pm, (100.0, 290.0, 130.0, 42.0), 21.0, art::BERRY);
    for (i, h) in [90.0, 140.0, 118.0, 190.0].into_iter().enumerate() {
        fill(pm, (450.0 + 92.0 * i as f32, 340.0 - h, 54.0, h), 10.0, if i == 3 { art::SUN } else { 0x8FB3E8 });
    }
    fill(pm, (430.0, 344.0, 420.0, 5.0), 2.5, 0x1E1738);
}

fn demo(out: &Path) {
    let dir = out.join("frames");
    std::fs::create_dir_all(&dir).unwrap();
    let bounds = Bounds { left: 0.0, top: 0.0, right: W, bottom: H };
    let (mut tilt, mut tap, mut series) = (Tilt::default(), Tap::default(), Series::default());
    let (mut clicks, mut flashes, mut line) = (CLICKS.iter().peekable(), vec![], vec![]);
    for n in 0..(7.6 * FPS) as usize {
        let t = n as f64 / FPS;
        while clicks.next_if(|c| **c <= t).is_some() {
            tap.press(series.press(t, 0.55), t);
        }
        let p = cursor(t);
        let (lean, _) = tilt.step(p, bounds, 1.0 / FPS as f32);
        let (pose, hit) = tap.step(t);
        if let Some(h) = hit.filter(|h| h.flash > 0) {
            flashes.push((h.flash, p, t));
        }
        if (DRAW.0..DRAW.1).contains(&t) {
            line.push(p);
        } else if t > 6.9 {
            line.clear();
        }
        let mut pm = Pixmap::new(W as u32, H as u32).unwrap();
        slide(&mut pm.as_mut());
        pen(&mut pm.as_mut(), &line, 11.0, art::INK);
        pen(&mut pm.as_mut(), &line, 7.0, 0xFF2B2B);
        for &(level, at, born) in &flashes {
            if let Some((k, alpha)) = flash_at(t - born) {
                let mut layer = Pixmap::new(W as u32, H as u32).unwrap();
                art::draw_flash(&mut layer.as_mut(), level, at, 95.0 * k);
                pm.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint { opacity: alpha, ..Default::default() }, Transform::identity(), None);
            }
        }
        art::draw_pointer(&mut pm.as_mut(), 0, 0xFFFFFF, art::placement(p, 1.25, lean, pose), pose);
        for c in pm.data_mut().chunks_exact_mut(4) {
            c.swap(0, 2);
        }
        pm.save_png(dir.join(format!("{n:03}.png"))).unwrap();
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("output folder");
    let out = Path::new(&out);
    banner(out);
    pointers(out);
    demo(out);
}
