//! Cost of drawing one pointer frame: cargo run --release --example bench
use tiny_skia::*;
use tyktyk::{art, motion::Pose};

fn main() {
    let unit = art::UNIT * art::SIZES[2] * 1.25;
    let mut pm = Pixmap::new(900, 900).unwrap();
    for style in 0..art::STYLES {
        let t = std::time::Instant::now();
        for i in 0..300 {
            let t = art::placement((80.0, 60.0), unit, 0.3 + i as f32 * 0.001, Pose::REST);
            art::draw_pointer(&mut pm.as_mut(), style, 0xFFFFFF, t, Pose::REST);
        }
        println!("style {style}: {:.3} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / 300.0);
    }
}
