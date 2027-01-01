//! Every drawing in the app, as vectors. Units: the tip is (0,0), the stick runs down +y,
//! and a hand is about 100 units tall.
//!
//! Surfaces are BGRA, so `rgb` swaps the channels once, here.

use crate::motion::Pose;
use tiny_skia::*;

pub const STYLES: usize = 5;
pub const SIZES: [f32; 5] = [0.75, 1.1, 1.65, 2.5, 3.9];
/// Pixels per unit at size 1.0 and 96 dpi.
pub const UNIT: f32 = 0.64;
const STICK_END: f32 = 640.0;
const PIVOT: f32 = 300.0;
const OUTLINE: f32 = 3.4;

pub fn rgb(c: u32, a: f32) -> Color {
    let ch = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    Color::from_rgba(ch(0), ch(8), ch(16), a.clamp(0.0, 1.0)).unwrap()
}

pub fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

fn round(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }
}

/// Absolute M/L/Q/C/Z path data, which is all the art below needs.
pub fn path(d: &str) -> Path {
    let mut pb = PathBuilder::new();
    let mut it = d.split_whitespace().peekable();
    while let Some(op) = it.next() {
        let mut n = || it.next().unwrap().parse::<f32>().unwrap();
        match op {
            "M" => pb.move_to(n(), n()),
            "L" => pb.line_to(n(), n()),
            "Q" => pb.quad_to(n(), n(), n(), n()),
            "C" => pb.cubic_to(n(), n(), n(), n(), n(), n()),
            "Z" => pb.close(),
            _ => unreachable!("path op {op}"),
        }
    }
    pb.finish().unwrap()
}

/// One piece of a silhouette: a fat round line, or a filled shape when the width is 0.
type Part = (&'static str, f32);

pub const INK: u32 = 0x1E1738;
pub const SUN: u32 = 0xFFD54A;
pub const BERRY: u32 = 0xE8305B;

/// A berry-red sweater sleeve with one light stripe.
const SLEEVE: Part = ("M -17 82 L 22 82 Q 26 93 27 105 L -23 105 Q -21 93 -17 82 Z", 0.0);
const STRIPE: Part = ("M -18.5 94 L 23.5 94", 4.6);

const HAND: [Part; 5] = [
    ("M 0 9 L 1 50", 17.0),
    ("M -8 44 L 36 52 L 37 72 L 22 88 L -12 88 L -12 60 Z", 0.0),
    ("M 15 43 L 15 62", 14.5),
    ("M 28 48 L 28 64", 13.5),
    ("M 37 56 L 36 68", 11.0),
];
const HAND_LINES: [Part; 2] = [("M 22 47 L 22 58", 3.0), ("M 33 54 L 33 62", 3.0)];
/// Folded across the fist, in front of the fingers.
const THUMB: Part = ("M -9 75 Q 2 66 21 69", 13.0);

const MIDDLE: [Part; 6] = [
    ("M 0 9 L 0 50", 17.0),
    ("M -15 45 L -15 62", 14.5),
    ("M 15 45 L 15 62", 14.5),
    ("M 27 52 L 26 66", 12.0),
    ("M -26 54 L -25 66", 10.0),
    ("M -26 52 L 30 52 L 29 72 L 20 88 L -14 88 L -27 72 Z", 0.0),
];
const MIDDLE_LINES: [Part; 3] = [("M -8 47 L -8 58", 3.0), ("M 8 47 L 8 58", 3.0), ("M 21 51 L 21 60", 3.0)];

const ROCKET: Part = ("M 0 1 Q 24 20 22 52 Q 21 68 15 79 L -15 79 Q -21 68 -22 52 Q -24 20 0 1 Z", 0.0);
/// The top half of the hull curve, closed by a soft seam.
const NOSE: Part = ("M 0 1 Q 12 10.5 17.5 23.25 Q 0 31 -17.5 23.25 Q -12 10.5 0 1 Z", 0.0);
const FINS: [Part; 2] = [
    ("M -18 48 Q -38 60 -36 88 Q -25 78 -12 78 Z", 0.0),
    ("M 18 48 Q 38 60 36 88 Q 25 78 12 78 Z", 0.0),
];
const FLAME: Part = ("M -11 78 Q -16 92 0 102 Q 16 92 11 78 Z", 0.0);
const FLAME_CORE: Part = ("M -5 80 Q -7 89 0 95 Q 7 89 5 80 Z", 0.0);

const ARROW: [Part; 2] = [
    ("M 0 1 L 27 66 L 0 53 L -27 66 Z", 0.0),
    ("M 0 52 L 0 74", 9.0),
];
const WAND: [Part; 1] = [(
    "M 0 1 L 10 24 L 35 26 L 16 42 L 22 67 L 0 54 L -22 67 L -16 42 L -35 26 L -10 24 Z",
    0.0,
)];

fn is_dark(c: u32) -> bool {
    let l = ((c >> 16) & 255) * 30 + ((c >> 8) & 255) * 59 + (c & 255) * 11;
    l < 5500
}

/// Outlines all parts first and fills them after, so overlaps merge into one cartoon silhouette.
fn silhouette(pm: &mut PixmapMut, parts: &[Part], ink: Color, fill: Color, t: Transform) {
    for pass in 0..2 {
        let p = paint(if pass == 0 { ink } else { fill });
        for &(d, w) in parts {
            let path = path(d);
            let grow = if pass == 0 { OUTLINE * 2.0 } else { 0.0 };
            if w == 0.0 {
                pm.fill_path(&path, &p, FillRule::Winding, t, None);
                if pass == 0 {
                    pm.stroke_path(&path, &p, &round(grow), t, None);
                }
            } else {
                pm.stroke_path(&path, &p, &round(w + grow), t, None);
            }
        }
    }
}

fn lines(pm: &mut PixmapMut, parts: &[Part], ink: Color, t: Transform) {
    for &(d, w) in parts {
        pm.stroke_path(&path(d), &paint(ink), &round(w), t, None);
    }
}

pub fn draw_hand(pm: &mut PixmapMut, style: usize, color: u32, t: Transform) {
    let ink = rgb(if is_dark(color) { 0xFFFFFF } else { INK }, 1.0);
    let fill = rgb(color, 1.0);
    // The outline pokes past the tip by its own width; shift so the visible tip is the hot spot.
    let t = t.pre_translate(0.0, OUTLINE);
    match style {
        0 | 2 => {
            let (parts, seams): (&[Part], &[Part]) = if style == 0 { (&HAND, &HAND_LINES) } else { (&MIDDLE, &MIDDLE_LINES) };
            silhouette(pm, parts, ink, fill, t);
            lines(pm, seams, ink, t);
            silhouette(pm, &[THUMB], ink, fill, t);
            silhouette(pm, &[SLEEVE], ink, rgb(BERRY, 1.0), t);
            lines(pm, &[STRIPE], rgb(0xFFFFFF, 1.0), t);
        }
        1 => {
            silhouette(pm, &[FLAME], ink, rgb(0xFF8A2B, 1.0), t);
            silhouette(pm, &[FLAME_CORE], rgb(SUN, 1.0), rgb(SUN, 1.0), t.pre_translate(0.0, 2.0).pre_scale(0.9, 0.9));
            silhouette(pm, &FINS, ink, rgb(BERRY, 1.0), t);
            silhouette(pm, &[ROCKET], ink, fill, t);
            silhouette(pm, &[NOSE], ink, rgb(BERRY, 1.0), t);
            silhouette(pm, &[("M 0 47 L 0 47.1", 15.0)], ink, rgb(0x8FD8FF, 1.0), t);
            lines(pm, &[("M -3.5 45 Q -3 42.5 -0.5 42", 2.6)], rgb(0xFFFFFF, 1.0), t);
        }
        3 => silhouette(pm, &ARROW, ink, fill, t),
        _ => {
            let gold = if color == 0xFFFFFF { 0xFFD23F } else { color };
            silhouette(pm, &WAND, ink, rgb(gold, 1.0), t);
            lines(pm, &[("M -13 31 L -3 30", 3.4), ("M 1 30 L 1 30.1", 3.4)], rgb(0xFFFFFF, 0.9), t);
        }
    }
}

/// Where the stick disappears into the back of each pointer.
const STICK_START: [f32; STYLES] = [92.0, 90.0, 92.0, 60.0, 50.0];
const STICK_X: [f32; STYLES] = [2.0, 0.0, 2.0, 0.0, 0.0];

fn stick(pm: &mut PixmapMut, style: usize, t: Transform) {
    let (x, top) = (STICK_X[style], STICK_START[style]);
    let mut pb = PathBuilder::new();
    pb.move_to(x - 5.5, top);
    pb.line_to(x + 5.5, top);
    pb.line_to(x + 7.5, STICK_END);
    pb.line_to(x - 7.5, STICK_END);
    pb.close();
    let black = rgb(INK, 1.0);
    let mut p = paint(black);
    if let Some(g) = LinearGradient::new(
        Point::from_xy(0.0, top),
        Point::from_xy(0.0, STICK_END),
        vec![GradientStop::new(0.0, black), GradientStop::new(0.3, black), GradientStop::new(1.0, rgb(INK, 0.0))],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        p.shader = g;
    }
    pm.fill_path(&pb.finish().unwrap(), &p, FillRule::Winding, t, None);
}

/// Maps art units to pixels for a pointer whose tip rests on `tip`.
pub fn placement(tip: (f32, f32), unit: f32, tilt: f32, pose: Pose) -> Transform {
    Transform::from_translate(tip.0, tip.1)
        .pre_scale(unit, unit)
        .pre_rotate(-tilt.to_degrees())
        .pre_translate(0.0, PIVOT)
        .pre_rotate(pose.swing.to_degrees())
        .pre_translate(0.0, -PIVOT)
}

pub fn draw_pointer(pm: &mut PixmapMut, style: usize, color: u32, t: Transform, pose: Pose) {
    stick(pm, style, t);
    draw_hand(pm, style, color, t.pre_scale(pose.scale, pose.scale));
}

/// Pixel box (left, top, right, bottom) that `draw_pointer` can touch.
pub fn extent(t: Transform, pose: Pose) -> (f32, f32, f32, f32) {
    let s = pose.scale;
    let mut pts = [
        Point::from_xy(-46.0 * s, -5.0 * s),
        Point::from_xy(48.0 * s, -5.0 * s),
        Point::from_xy(-46.0 * s, 112.0 * s),
        Point::from_xy(48.0 * s, 112.0 * s),
        Point::from_xy(-8.0, STICK_END),
        Point::from_xy(12.0, STICK_END),
    ];
    t.map_points(&mut pts);
    pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
        (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))
    })
}

struct Rng(u32);
impl Rng {
    fn next(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        lo + (hi - lo) * ((self.0 >> 8) as f32 / 16777216.0)
    }
}

fn polar(a: f32, r: f32) -> (f32, f32) {
    // Bursts read better slightly wider than tall.
    (a.cos() * r * 1.08, a.sin() * r * 0.94)
}

fn spike(pb: &mut PathBuilder, a: f32, r0: f32, r1: f32, w: f32) {
    let (p0, p1) = (polar(a, r0), polar(a, r1));
    let mid = polar(a, r0 + (r1 - r0) * 0.55);
    let (nx, ny) = (-a.sin() * w, a.cos() * w);
    pb.move_to(p0.0, p0.1);
    pb.quad_to(mid.0 + nx, mid.1 + ny, p1.0, p1.1);
    pb.quad_to(mid.0 - nx, mid.1 - ny, p0.0, p0.1);
    pb.close();
}

/// Comic burst 1..=5 inside a radius of 100 units. Returns the path and its stroke width
/// (0 when the path is meant to be filled).
fn burst(level: u8) -> (Path, f32) {
    use std::f32::consts::TAU;
    let mut r = Rng(level as u32 * 7919 + 17);
    let mut pb = PathBuilder::new();
    let mut ring = |pb: &mut PathBuilder, n: usize, r0: (f32, f32), len: (f32, f32), w: (f32, f32)| {
        let turn = r.next(0.0, TAU);
        for i in 0..n {
            let a = turn + (i as f32 + r.next(-0.28, 0.28)) * TAU / n as f32;
            let start = r.next(r0.0, r0.1);
            let end = (start + r.next(len.0, len.1)).min(99.0);
            spike(pb, a, start, end, r.next(w.0, w.1));
        }
    };
    match level {
        1 => ring(&mut pb, 13, (42.0, 52.0), (11.0, 26.0), (2.2, 3.4)),
        2 => {
            ring(&mut pb, 13, (28.0, 38.0), (22.0, 52.0), (3.2, 5.0));
            ring(&mut pb, 7, (40.0, 52.0), (10.0, 18.0), (2.2, 3.2));
        }
        3 => {
            ring(&mut pb, 13, (28.0, 40.0), (34.0, 66.0), (4.6, 7.4));
            ring(&mut pb, 8, (44.0, 60.0), (12.0, 26.0), (2.8, 4.0));
        }
        4 => {
            let n = 12;
            for i in 0..n * 2 {
                let a = (i as f32 + r.next(-0.2, 0.2)) * TAU / (n * 2) as f32 - 0.1;
                let rad = if i % 2 == 0 { r.next(70.0, 96.0) } else { r.next(38.0, 47.0) };
                let p = polar(a, rad);
                if i == 0 { pb.move_to(p.0, p.1) } else { pb.line_to(p.0, p.1) }
            }
            pb.close();
            return (pb.finish().unwrap(), 5.0);
        }
        _ => {
            // Broken cloud of an explosion: crescents with a horn in the middle, plus sparks.
            let n = 6;
            for i in 0..n {
                let (a0, a1) = (i as f32 * TAU / n as f32 + 0.14, (i as f32 + 1.0) * TAU / n as f32 - 0.12);
                let mid = (a0 + a1) / 2.0 + r.next(-0.12, 0.12);
                let at = |u: f32, rad: f32| polar(a0 + (a1 - a0) * u, rad);
                let (s, h, e) = (at(0.0, 50.0), polar(mid, r.next(82.0, 97.0)), at(1.0, 50.0));
                let (c1, c2) = (at(0.38, 52.0), at(0.62, 52.0));
                let (i1, i2) = (at(0.7, 41.0), at(0.3, 41.0));
                pb.move_to(s.0, s.1);
                pb.quad_to(c1.0, c1.1, h.0, h.1);
                pb.quad_to(c2.0, c2.1, e.0, e.1);
                pb.quad_to(i1.0, i1.1, at(0.5, 47.0).0, at(0.5, 47.0).1);
                pb.quad_to(i2.0, i2.1, s.0, s.1);
                pb.close();
                spike(&mut pb, i as f32 * TAU / n as f32, 62.0, r.next(80.0, 92.0), 3.6);
            }
        }
    }
    (pb.finish().unwrap(), 0.0)
}

pub fn draw_flash(pm: &mut PixmapMut, level: u8, center: (f32, f32), radius: f32) {
    let k = radius / 104.0;
    let t = Transform::from_translate(center.0, center.1).pre_scale(k, k);
    let (path, width) = burst(level);
    // Thin white rim keeps the black burst readable on dark slides.
    pm.stroke_path(&path, &paint(rgb(0xFFFFFF, 0.85)), &round(width + 3.0), t, None);
    if width > 0.0 {
        pm.stroke_path(&path, &paint(rgb(INK, 1.0)), &round(width), t, None);
    } else {
        pm.fill_path(&path, &paint(rgb(INK, 1.0)), FillRule::Winding, t, None);
    }
}

/// One-colour tray icon, a paw: outlined when off, solid when on.
pub fn draw_tray(pm: &mut PixmapMut, size: f32, color: u32, active: bool) {
    // Drawn on a 24-unit grid, grown a little to fill the icon.
    let t = Transform::from_scale(size / 24.0, size / 24.0).pre_translate(12.0, 12.0).pre_scale(1.12, 1.12).pre_translate(-12.0, -11.6);
    let p = paint(rgb(color, 1.0));
    let pad = path("M 12 11.5 C 9 11.5 6 15.1 6 17.8 C 6 19.7 7.4 20.7 9 20.7 C 10.2 20.7 11 20.2 12 20.2 C 13 20.2 13.8 20.7 15 20.7 C 16.6 20.7 18 19.7 18 17.8 C 18 15.1 15 11.5 12 11.5 Z");
    let toe = |x: f32, y: f32, rx: f32, ry: f32| PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0).unwrap()).unwrap();
    for shape in [pad, toe(4.3, 11.0, 1.9, 2.5), toe(9.0, 5.7, 2.0, 2.7), toe(15.0, 5.7, 2.0, 2.7), toe(19.7, 11.0, 1.9, 2.5)] {
        if active {
            pm.fill_path(&shape, &p, FillRule::Winding, t, None);
        }
        pm.stroke_path(&shape, &p, &round(if active { 0.8 } else { 1.5 }), t, None);
    }
}

pub fn draw_app_icon(pm: &mut PixmapMut, size: f32) {
    let s = size / 128.0;
    let t = Transform::from_scale(s, s);
    pm.fill_path(&round_rect(4.0, 4.0, 120.0, 120.0, 28.0), &paint(rgb(SUN, 1.0)), FillRule::Winding, t, None);
    draw_hand(pm, 0, 0xFFFFFF, t.pre_translate(48.0, 14.0).pre_rotate(-14.0).pre_scale(0.98, 0.98));
}

pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.4477;
    let (x1, y1) = (x + w, y + h);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - k, y, x1, y + k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - k, x1 - k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + k, y1, x, y1 - k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + k, x + k, y, x + r, y);
    pb.close();
    pb.finish().unwrap()
}
