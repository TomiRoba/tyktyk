//! The settings window. Drawn by hand, so it needs no UI toolkit; closing it frees everything.

use crate::{app::*, art, canvas::THICK, config::Hotkey, gfx::{Align, Surface}, motion::*, sound, update, win::*};
use std::cell::Cell;
use tiny_skia::{FillRule, LineCap, PathBuilder, Stroke, Transform};
use windows::{core::*, Win32::{
    Foundation::*, Graphics::Gdi::*,
    UI::{Controls::{Dialogs::*, WM_MOUSELEAVE}, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
}};

const CLASS: PCWSTR = w!("TykTykSettings");
const W: f32 = 760.0;
const H: f32 = 744.0;
const BACK: u32 = art::SUN;
const CARD: u32 = 0xFFF1C2;
const TILE: u32 = 0xFFE493;
const TILE_HI: u32 = 0xFFFAE8;
const TRACK: u32 = 0xC9AE62;
const INK: u32 = art::INK;
const BERRY: u32 = art::BERRY;
const WHITE: u32 = 0xFFFFFF;
const COLORS: [u32; 9] = [0xFFFFFF, 0xF8D3B0, 0xC98A5E, 0x6B4226, 0xFFD23F, 0xFF7AB6, 0x3B82F6, 0x35C46A, 0x1A1A1A];
const PENS: [u32; 5] = [0xFF2B2B, 0xFFD23F, 0x35C46A, 0x3B82F6, 0xFFFFFF];
/// Choices for hiding an idle hand, in seconds; 0 is never.
const AWAY: [u32; 9] = [1, 2, 3, 6, 10, 15, 30, 60, 0];
/// The longest wait that can be typed in.
const AWAY_MAX: u32 = 3600;
const TIMER: usize = 1;
const MSG_DIALOG: u32 = WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Id {
    Preview,
    Power,
    Style(usize),
    Color(usize),
    CustomColor,
    Size,
    Flashes,
    Mood,
    Mute,
    Sound(usize),
    Volume,
    KeyToggle,
    KeyPresent,
    Present,
    Away,
    AwayField,
    Autostart,
    AutoUpdate,
    Update,
    Draw,
    Pen(usize),
    CustomPen,
    Thick,
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn has(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

const fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

const SLIDER_X: f32 = 372.0;
const SLIDER_W: f32 = 340.0;

fn rect(id: Id) -> Rect {
    match id {
        Id::Preview => r(0.0, 64.0, 264.0, 564.0),
        Id::Power => r(20.0, 640.0, 232.0, 60.0),
        Id::Style(i) => r(292.0 + 89.0 * i as f32, 54.0, 80.0, 80.0),
        Id::Color(i) => r(292.0 + 44.0 * i as f32, 148.0, 32.0, 32.0),
        Id::CustomColor => r(292.0 + 44.0 * 9.0, 148.0, 32.0, 32.0),
        Id::Size => r(SLIDER_X, 198.0, SLIDER_W, 36.0),
        Id::Flashes => r(684.0, 274.0, 44.0, 26.0),
        Id::Mood => r(300.0, 302.0, 420.0, 34.0),
        Id::Mute => r(684.0, 392.0, 44.0, 26.0),
        Id::Sound(i) => r(292.0 + 147.0 * i as f32, 424.0, 142.0, 30.0),
        Id::Volume => r(SLIDER_X, 460.0, SLIDER_W, 30.0),
        Id::KeyToggle => r(588.0, 508.0, 140.0, 26.0),
        Id::KeyPresent => r(532.0, 540.0, 140.0, 26.0),
        Id::Present => r(684.0, 540.0, 44.0, 26.0),
        Id::Away => r(442.0, 572.0, 196.0, 26.0),
        Id::AwayField => r(644.0, 572.0, 84.0, 26.0),
        Id::Autostart => r(684.0, 604.0, 44.0, 26.0),
        Id::AutoUpdate => r(684.0, 636.0, 44.0, 26.0),
        Id::Update => r(506.0, 636.0, 166.0, 26.0),
        Id::Draw => r(684.0, 668.0, 44.0, 26.0),
        Id::Pen(i) => r(502.0 + 29.0 * i as f32, 668.0, 26.0, 26.0),
        Id::CustomPen => r(502.0 + 29.0 * 5.0, 668.0, 26.0, 26.0),
        Id::Thick => r(442.0, 700.0, 196.0, 26.0),
    }
}

/// Marked positions of a stepped slider; 0 for a smooth one.
fn stops(id: Id) -> usize {
    match id {
        Id::Size => art::SIZES.len(),
        Id::Away => AWAY.len(),
        _ => 0,
    }
}

/// Where a wait sits on its slider; a typed-in number may fall between two stops.
fn away_position(seconds: u32) -> f32 {
    let last = AWAY.len() - 1;
    if seconds == 0 {
        return 1.0;
    }
    let i = AWAY[..last].iter().rposition(|&s| s <= seconds).unwrap_or(0);
    let part = if i + 1 < last {
        (seconds - AWAY[i]) as f32 / (AWAY[i + 1] - AWAY[i]) as f32
    } else {
        0.5 * (seconds > AWAY[i]) as u8 as f32
    };
    (i as f32 + part) / last as f32
}

fn controls() -> Vec<Id> {
    let mut v = vec![Id::Power];
    v.extend((0..art::STYLES).map(Id::Style));
    v.extend((0..COLORS.len()).map(Id::Color));
    v.extend([Id::CustomColor, Id::Size, Id::Flashes, Id::Mood, Id::Mute]);
    v.extend((0..=sound::CUSTOM).map(Id::Sound));
    v.extend([Id::Volume, Id::KeyToggle, Id::KeyPresent, Id::Present, Id::Away, Id::AwayField, Id::Autostart, Id::AutoUpdate, Id::Update]);
    v.extend((0..PENS.len()).map(Id::Pen));
    v.extend([Id::CustomPen, Id::Draw, Id::Thick, Id::Preview]);
    v
}

const TOGGLES: [Id; 6] = [Id::Draw, Id::Flashes, Id::Mute, Id::Present, Id::Autostart, Id::AutoUpdate];

struct Ui {
    hwnd: HWND,
    surface: Option<Surface>,
    scale: f32,
    hover: Option<Id>,
    drag: Option<Id>,
    focus: Option<Id>,
    capture: Option<Id>,
    /// Digits entered so far into the seconds field.
    typing: Option<String>,
    autostart: bool,
    knobs: [f32; TOGGLES.len()],
    tap: Tap,
    series: Series,
    flash: Option<(u8, f64)>,
    ticking: bool,
    last: f64,
}

thread_local!(static UI: Cell<*mut Ui> = const { Cell::new(std::ptr::null_mut()) });

#[allow(clippy::mut_from_ref)]
fn ui() -> Option<&'static mut Ui> {
    unsafe { UI.get().as_mut() }
}

pub fn is_open() -> bool {
    !UI.get().is_null()
}

pub fn refresh() {
    if let Some(u) = ui() {
        u.animate();
    }
}

pub fn close() {
    if let Some(u) = ui() {
        unsafe {
            let _ = DestroyWindow(u.hwnd);
        }
    }
}

pub fn open() {
    unsafe {
        if let Some(u) = ui() {
            let _ = ShowWindow(u.hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(u.hwnd);
            return;
        }
        let Some((hwnd, scale)) = open_panel(CLASS, w!("TykTyk"), wndproc, W, H) else { return };
        let mut u = Box::new(Ui {
            hwnd,
            surface: None,
            scale,
            hover: None,
            drag: None,
            focus: None,
            capture: None,
            typing: None,
            autostart: autostart(),
            knobs: [0.0; TOGGLES.len()],
            tap: Tap::default(),
            series: Series::default(),
            flash: None,
            ticking: false,
            last: now(),
        });
        u.knobs = TOGGLES.map(|t| u.is_on(t) as u8 as f32);
        UI.set(Box::into_raw(u));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

struct Text {
    rect: Rect,
    text: String,
    size: f32,
    weight: i32,
    color: u32,
    align: Align,
}

impl Ui {
    fn is_on(&self, id: Id) -> bool {
        let a = app();
        match id {
            Id::Flashes => a.cfg.flashes,
            Id::Mute => !a.cfg.muted,
            Id::Present => a.presenting(),
            Id::Autostart => self.autostart,
            Id::AutoUpdate => a.cfg.auto_update,
            Id::Draw => a.cfg.draw,
            _ => false,
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    /// Runs the window timer until everything has settled.
    fn animate(&mut self) {
        if !self.ticking {
            self.ticking = true;
            self.last = now();
            unsafe { SetTimer(self.hwnd, TIMER, 15, None) };
        }
        self.redraw();
    }

    fn tick(&mut self) {
        let t = now();
        let k = 1.0 - (-(t - self.last) as f32 / 0.045).exp();
        self.last = t;
        let mut busy = false;
        for i in 0..TOGGLES.len() {
            let to = self.is_on(TOGGLES[i]) as u8 as f32;
            self.knobs[i] += (to - self.knobs[i]) * k;
            if (to - self.knobs[i]).abs() < 0.01 {
                self.knobs[i] = to;
            } else {
                busy = true;
            }
        }
        if let (_, Some(hit)) = self.tap.step(t) {
            app().preview_sound(hit.energy);
            if app().cfg.flashes && hit.flash > 0 {
                self.flash = Some((hit.flash, t));
            }
        }
        if self.flash.is_some_and(|(_, born)| flash_at(t - born).is_none()) {
            self.flash = None;
        }
        if !busy && self.tap.idle() && self.flash.is_none() {
            self.ticking = false;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER);
            }
        }
        self.redraw();
    }

    fn preview_tap(&mut self) {
        let t = now();
        let hit = self.series.press(t, app().cfg.mood);
        self.tap.press(hit, t);
        self.animate();
    }

    fn slider_value(id: Id) -> f32 {
        let c = &app().cfg;
        match id {
            Id::Size => c.size as f32 / (art::SIZES.len() - 1) as f32,
            Id::Mood => c.mood,
            Id::Away => away_position(c.away),
            Id::Thick => (c.thick - THICK.start()) as f32 / (THICK.end() - THICK.start()) as f32,
            _ => c.volume,
        }
    }

    fn set_slider(&mut self, id: Id, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let c = &mut app().cfg;
        match id {
            Id::Size => c.size = (v * (art::SIZES.len() - 1) as f32).round() as usize,
            Id::Away => c.away = AWAY[(v * (AWAY.len() - 1) as f32).round() as usize],
            Id::Thick => c.thick = THICK.start() + (v * (THICK.end() - THICK.start()) as f32).round() as u32,
            Id::Mood => c.mood = (v * 20.0).round() / 20.0,
            Id::Volume => c.volume = (v * 20.0).round() / 20.0,
            _ => return,
        }
        app().apply();
        self.redraw();
    }

    fn drag_to(&mut self, id: Id, x: f32) {
        let b = rect(id);
        self.set_slider(id, (x - b.x - 12.0) / (b.w - 24.0));
    }

    fn activate(&mut self, id: Id) {
        let a = app();
        match id {
            Id::Preview => self.preview_tap(),
            Id::Power => a.set_enabled(!a.enabled()),
            Id::Style(i) => {
                a.cfg.style = i;
                a.apply();
                self.preview_tap();
            }
            Id::Color(i) => {
                a.cfg.color = COLORS[i];
                a.apply();
            }
            Id::Flashes => {
                a.cfg.flashes = !a.cfg.flashes;
                a.apply();
            }
            Id::Mute => {
                a.cfg.muted = !a.cfg.muted;
                a.apply();
            }
            Id::Sound(i) if i < sound::CUSTOM => {
                a.cfg.sound = i;
                a.apply();
                a.preview_sound(0.5);
            }
            // Dialogs pump messages; run them from the queue, outside of this borrow.
            Id::Sound(_) | Id::CustomColor | Id::CustomPen => unsafe {
                let which = match id {
                    Id::CustomColor => 1,
                    Id::CustomPen => 2,
                    _ => 0,
                };
                let _ = PostMessageW(self.hwnd, MSG_DIALOG, WPARAM(which), LPARAM(0));
            },
            Id::KeyToggle | Id::KeyPresent => {
                a.unbind_keys();
                self.capture = Some(id);
            }
            Id::Present => a.set_presenting(!a.presenting()),
            Id::Autostart => {
                set_autostart(!self.autostart);
                self.autostart = autostart();
            }
            Id::AutoUpdate => {
                a.cfg.auto_update = !a.cfg.auto_update;
                a.apply();
            }
            Id::Update => a.update_clicked(),
            Id::Draw => {
                a.cfg.draw = !a.cfg.draw;
                a.apply();
            }
            Id::Pen(i) => {
                a.cfg.pen = PENS[i];
                a.apply();
            }
            Id::AwayField => self.typing = Some(String::new()),
            Id::Size | Id::Mood | Id::Volume | Id::Away | Id::Thick => {}
        }
        refresh();
    }

    /// Leaves the seconds field; an empty one keeps the old value.
    fn end_typing(&mut self, keep: bool) {
        let Some(text) = self.typing.take() else { return };
        if let (true, Ok(n)) = (keep, text.parse::<u32>()) {
            let a = app();
            a.cfg.away = n.min(AWAY_MAX);
            a.apply();
        }
        self.redraw();
    }

    fn end_capture(&mut self, key: Option<Hotkey>) {
        let Some(id) = self.capture.take() else { return };
        let a = app();
        if let Some(k) = key {
            let (slot, other) = if id == Id::KeyToggle {
                (&mut a.cfg.toggle_key, a.cfg.present_key)
            } else {
                (&mut a.cfg.present_key, a.cfg.toggle_key)
            };
            if k != other {
                *slot = k;
                a.apply();
            }
        }
        a.bind_keys();
        a.refresh_tray();
        self.redraw();
    }

    fn key(&mut self, vk: u32) -> bool {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        if self.capture.is_some() {
            if matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
                return true; // a modifier alone, keep waiting
            }
            let mods = down(VK_MENU) as u32 | (down(VK_CONTROL) as u32) << 1 | (down(VK_SHIFT) as u32) << 2
                | ((down(VK_LWIN) || down(VK_RWIN)) as u32) << 3;
            if vk == VK_ESCAPE.0 as u32 && mods == 0 {
                self.end_capture(None);
            } else if mods & !4 != 0 || (0x70..=0x87).contains(&vk) {
                self.end_capture(Some(Hotkey { mods, key: vk }));
            }
            return true;
        }
        if let Some(text) = &mut self.typing {
            match vk {
                0x30..=0x39 | 0x60..=0x69 if text.len() < 4 => text.push((b'0' + (vk & 0x0F) as u8) as char),
                0x08 => {
                    text.pop();
                }
                0x0D | 0x09 => self.end_typing(true),
                0x1B => self.end_typing(false),
                _ => {}
            }
            self.redraw();
            return true;
        }
        let list = controls();
        match VIRTUAL_KEY(vk as u16) {
            VK_TAB => {
                let n = list.len();
                let at = self.focus.and_then(|f| list.iter().position(|&c| c == f));
                let next = match (at, down(VK_SHIFT)) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                self.focus = Some(list[next]);
            }
            VK_SPACE | VK_RETURN => {
                if let Some(f) = self.focus {
                    self.activate(f);
                }
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let dir = if matches!(VIRTUAL_KEY(vk as u16), VK_RIGHT | VK_UP) { 1.0 } else { -1.0 };
                if let Some(f @ (Id::Size | Id::Mood | Id::Volume | Id::Away | Id::Thick)) = self.focus {
                    let step = if stops(f) > 0 { 1.0 / (stops(f) - 1) as f32 } else { 0.05 };
                    self.set_slider(f, Self::slider_value(f) + dir * step);
                }
            }
            VK_ESCAPE => {
                close();
                return true;
            }
            _ => return false,
        }
        self.redraw();
        true
    }

    // ---- drawing ----

    fn paint(&mut self) {
        let (scale, t) = (self.scale, now());
        let (pw, ph) = ((W * scale) as i32, (H * scale) as i32);
        let Some(mut surface) = self.surface.take().or_else(|| Surface::new(pw, ph)) else { return };
        let a = app();
        let cfg = a.cfg.clone();
        let mut texts: Vec<Text> = vec![];
        {
            let mut pm = surface.pixmap();
            let pm = &mut pm;
            let tf = Transform::from_scale(scale, scale);
            pm.fill(art::rgb(BACK, 1.0));

            let bx = |pm: &mut tiny_skia::PixmapMut, b: Rect, rad: f32, c: u32| {
                pm.fill_path(&art::round_rect(b.x, b.y, b.w, b.h, rad), &art::paint(art::rgb(c, 1.0)), FillRule::Winding, tf, None);
            };
            let ring = |pm: &mut tiny_skia::PixmapMut, b: Rect, rad: f32, c: u32, w: f32| {
                pm.stroke_path(&art::round_rect(b.x, b.y, b.w, b.h, rad), &art::paint(art::rgb(c, 1.0)), &Stroke { width: w, ..Default::default() }, tf, None);
            };
            let mut say = |x: f32, y: f32, w: f32, h: f32, s: &str, size: f32, weight: i32, color: u32, align: Align| {
                texts.push(Text { rect: r(x, y, w, h), text: s.into(), size, weight, color, align });
            };

            // Preview
            let (pose, _) = self.tap.step(t);
            let tip = (104.0, 196.0);
            if let Some((level, born)) = self.flash {
                if let Some((s, _)) = flash_at(t - born) {
                    art::draw_flash(pm, level, (tip.0 * scale, tip.1 * scale), 92.0 * s * scale);
                }
            }
            let unit = [1.15, 1.3, 1.5, 1.7, 1.9][cfg.size] * scale;
            art::draw_pointer(pm, cfg.style, cfg.color, art::placement((tip.0 * scale, tip.1 * scale), unit, 0.32, pose), pose);
            say(20.0, 14.0, 230.0, 40.0, "TykTyk", 30.0, 800, INK, Align::Left);
            say(20.0, 52.0, 236.0, 22.0, tr("Poke me!", "Тыкни меня!"), 14.0, 500, INK, Align::Left);

            // Power button
            let b = rect(Id::Power);
            bx(pm, b, 14.0, if self.hover == Some(Id::Power) { 0x392E63 } else { INK });
            say(b.x, b.y, b.w, b.h, if a.enabled() { tr("Turn off", "Выключить") } else { tr("Turn on", "Включить") }, 19.0, 700, WHITE, Align::Center);
            say(20.0, 706.0, 232.0, 24.0, &key_name(cfg.toggle_key), 13.0, 500, INK, Align::Center);

            // Cards
            for (y, h) in [(16.0, 234.0), (262.0, 106.0), (380.0, 114.0), (502.0, 230.0)] {
                bx(pm, r(276.0, y, 468.0, h), 18.0, CARD);
            }
            let head = 16.0;
            say(292.0, 24.0, 300.0, 24.0, tr("Pointer", "Указатель"), head, 700, INK, Align::Left);
            for i in 0..art::STYLES {
                let (id, b) = (Id::Style(i), rect(Id::Style(i)));
                let on = cfg.style == i;
                bx(pm, b, 12.0, if on { BERRY } else if self.hover == Some(id) { TILE_HI } else { TILE });
                if on {
                    ring(pm, b, 12.0, INK, 2.0);
                }
                let (dx, k) = [(-3.0, 0.60), (0.0, 0.60), (0.0, 0.60), (0.0, 0.72), (0.0, 0.78)][i];
                art::draw_hand(pm, i, cfg.color, tf.pre_translate(b.x + 40.0 + dx, b.y + 9.0).pre_scale(k, k));
            }
            for (i, &c) in COLORS.iter().enumerate() {
                let b = rect(Id::Color(i));
                bx(pm, r(b.x + 2.0, b.y + 2.0, 28.0, 28.0), 14.0, c);
                ring(pm, r(b.x + 2.0, b.y + 2.0, 28.0, 28.0), 14.0, INK, 2.0);
                if cfg.color == c {
                    ring(pm, r(b.x - 2.0, b.y - 2.0, 36.0, 36.0), 18.0, INK, 2.0);
                }
            }
            let custom = !COLORS.contains(&cfg.color);
            let b = rect(Id::CustomColor);
            bx(pm, r(b.x + 2.0, b.y + 2.0, 28.0, 28.0), 14.0, if custom { cfg.color } else { TILE_HI });
            ring(pm, r(b.x + 2.0, b.y + 2.0, 28.0, 28.0), 14.0, INK, 2.0);
            if custom {
                ring(pm, r(b.x - 2.0, b.y - 2.0, 36.0, 36.0), 18.0, INK, 2.0);
            }
            let plus = art::path(&format!("M {0} {1} L {2} {1} M {3} {4} L {3} {5}", b.x + 10.0, b.y + 16.0, b.x + 22.0, b.x + 16.0, b.y + 10.0, b.y + 22.0));
            let thin = Stroke { width: 2.2, line_cap: LineCap::Round, ..Default::default() };
            pm.stroke_path(&plus, &art::paint(art::rgb(INK, 1.0)), &thin, tf, None);
            say(292.0, 198.0, 80.0, 36.0, tr("Size", "Размер"), 14.0, 500, INK, Align::Left);

            say(292.0, 272.0, 250.0, 28.0, tr("Mood", "Настроение"), head, 700, INK, Align::Left);
            say(480.0, 274.0, 194.0, 26.0, tr("Tap flashes", "Вспышки"), 14.0, 500, INK, Align::Right);
            say(300.0, 336.0, 210.0, 24.0, tr("Gentle", "Нежно"), 13.0, 500, INK, Align::Left);
            say(510.0, 336.0, 210.0, 24.0, tr("Unhinged", "Безудержно"), 13.0, 500, INK, Align::Right);

            say(292.0, 390.0, 250.0, 28.0, tr("Sound", "Звук"), head, 700, INK, Align::Left);
            let names = [tr("Knock", "Стук"), tr("Pop", "Чпок"), tr("My file…", "Свой…")];
            for (i, name) in names.into_iter().enumerate() {
                let (id, b) = (Id::Sound(i), rect(Id::Sound(i)));
                let on = cfg.sound == i;
                bx(pm, b, 15.0, if on { INK } else if self.hover == Some(id) { TILE_HI } else { TILE });
                say(b.x, b.y, b.w, b.h, name, 13.0, 600, if on { WHITE } else { INK }, Align::Center);
            }
            say(292.0, 460.0, 90.0, 30.0, tr("Volume", "Громкость"), 14.0, 500, INK, Align::Left);

            for (y, s) in [
                (508.0, tr("Show or hide the hand", "Показать или убрать руку")),
                (540.0, tr("Presentation mode", "Режим презентации")),
                (572.0, tr("Hide when idle", "Прятать без движения")),
                (604.0, tr("Start with Windows", "Запускать с Windows")),
                (700.0, tr("Line thickness", "Толщина линии")),
                (668.0, tr("Draw: hold right, press left", "Рисование: ПКМ + ЛКМ")),
                (636.0, tr("Update automatically", "Обновлять автоматически")),
            ] {
                say(292.0, y, 290.0, 26.0, s, 14.0, 500, INK, Align::Left);
            }
            let (b, unit_s) = (rect(Id::AwayField), tr("s", "сек"));
            let (label, typing) = match &self.typing {
                Some(s) => (format!("{s}| {unit_s}"), true),
                None if cfg.away == 0 => (tr("never", "никогда").to_string(), false),
                None => (format!("{} {unit_s}", cfg.away), false),
            };
            bx(pm, b, 8.0, if typing { INK } else if self.hover == Some(Id::AwayField) { TILE_HI } else { TILE });
            say(b.x, b.y, b.w, b.h, &label, 13.0, 600, if typing { WHITE } else { INK }, Align::Center);
            for (id, key, ok) in [(Id::KeyToggle, cfg.toggle_key, a.keys_ok[0]), (Id::KeyPresent, cfg.present_key, a.keys_ok[1])] {
                let b = rect(id);
                let active = self.capture == Some(id);
                bx(pm, b, 8.0, if active { INK } else if self.hover == Some(id) { TILE_HI } else { TILE });
                let label = if active {
                    tr("Press keys…", "Нажмите…").to_string()
                } else if ok {
                    key_name(key)
                } else {
                    format!("{} {}", key_name(key), tr("(taken)", "(занято)"))
                };
                say(b.x, b.y, b.w, b.h, &label, if ok { 13.0 } else { 11.5 }, 600, if active { WHITE } else { INK }, Align::Center);
            }
            // The line exactly as it will be drawn.
            let sample = art::path("M 662 713 L 710 713");
            for (w, c) in [(cfg.thick + 4, INK), (cfg.thick, cfg.pen)] {
                let st = Stroke { width: w as f32, line_cap: LineCap::Round, ..Default::default() };
                pm.stroke_path(&sample, &art::paint(art::rgb(c, 1.0)), &st, tf, None);
            }
            let pen_custom = !PENS.contains(&cfg.pen);
            for i in 0..=PENS.len() {
                let (b, c, on) = if i < PENS.len() {
                    (rect(Id::Pen(i)), PENS[i], cfg.pen == PENS[i])
                } else {
                    (rect(Id::CustomPen), if pen_custom { cfg.pen } else { TILE_HI }, pen_custom)
                };
                let inner = r(b.x + 4.0, b.y + 4.0, 18.0, 18.0);
                bx(pm, inner, 9.0, c);
                ring(pm, inner, 9.0, INK, 1.8);
                if on {
                    ring(pm, r(b.x + 0.5, b.y + 0.5, 25.0, 25.0), 12.5, INK, 1.8);
                }
                if i == PENS.len() {
                    let (x, y) = (b.x + 13.0, b.y + 13.0);
                    let plus = art::path(&format!("M {} {y} L {} {y} M {x} {} L {x} {}", x - 4.0, x + 4.0, y - 4.0, y + 4.0));
                    pm.stroke_path(&plus, &art::paint(art::rgb(INK, 1.0)), &Stroke { width: 1.8, ..Default::default() }, tf, None);
                }
            }
            let (b, label) = (rect(Id::Update), match &a.update {
                UpdateState::Idle => format!("v{} · {}", update::VERSION, tr("check", "проверить")),
                UpdateState::Checking => tr("Checking…", "Проверяю…").into(),
                UpdateState::UpToDate => format!("v{} · {}", update::VERSION, tr("latest", "последняя")),
                UpdateState::Failed => tr("No connection, retry", "Нет связи, повторить").into(),
                UpdateState::Ready(v) => format!("{} {v}", tr("Restart to", "Обновить до")),
            });
            let ready = matches!(a.update, UpdateState::Ready(_));
            bx(pm, b, 8.0, if ready { INK } else if self.hover == Some(Id::Update) { TILE_HI } else { TILE });
            say(b.x, b.y, b.w, b.h, &label, 12.5, 600, if ready { WHITE } else { INK }, Align::Center);

            for (i, id) in TOGGLES.into_iter().enumerate() {
                let (b, k) = (rect(id), self.knobs[i]);
                bx(pm, b, 13.0, if k > 0.5 { BERRY } else { TRACK });
                let knob = PathBuilder::from_circle(b.x + 13.0 + 18.0 * k, b.y + 13.0, 9.5).unwrap();
                pm.fill_path(&knob, &art::paint(art::rgb(WHITE, 1.0)), FillRule::Winding, tf, None);
            }
            for id in [Id::Size, Id::Mood, Id::Volume, Id::Away, Id::Thick] {
                let (b, v) = (rect(id), Self::slider_value(id));
                let (x0, x1, y) = (b.x + 12.0, b.x + b.w - 12.0, b.y + b.h / 2.0);
                let x = x0 + (x1 - x0) * v;
                bx(pm, r(x0, y - 3.0, x1 - x0, 6.0), 3.0, TRACK);
                if x - x0 > 1.0 {
                    bx(pm, r(x0, y - 3.0, x - x0, 6.0), 3.0, INK);
                }
                let stops = stops(id);
                for s in 0..stops {
                    let sx = x0 + (x1 - x0) * s as f32 / (stops - 1) as f32;
                    bx(pm, r(sx - 3.0, y - 6.0, 6.0, 12.0), 3.0, if sx <= x { INK } else { TRACK });
                }
                let big = self.drag == Some(id) || self.hover == Some(id);
                let knob = |r| PathBuilder::from_circle(x, y, r).unwrap();
                pm.fill_path(&knob(if big { 11.5 } else { 10.5 }), &art::paint(art::rgb(INK, 1.0)), FillRule::Winding, tf, None);
                pm.fill_path(&knob(if big { 8.5 } else { 7.5 }), &art::paint(art::rgb(WHITE, 1.0)), FillRule::Winding, tf, None);
            }
            if let Some(f) = self.focus {
                let b = rect(f);
                ring(pm, r(b.x - 4.0, b.y - 4.0, b.w + 8.0, b.h + 8.0), 14.0, WHITE, 2.0);
            }
        }
        unsafe {
            for t in &texts {
                surface.text(scale, (t.rect.x, t.rect.y, t.rect.w, t.rect.h), &t.text, t.size, t.weight, t.color, t.align);
            }
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(self.hwnd, &mut ps);
            let _ = BitBlt(dc, 0, 0, pw, ph, surface.dc, 0, 0, SRCCOPY);
            let _ = EndPaint(self.hwnd, &ps);
        }
        self.surface = Some(surface);
    }
}

fn pick_color(hwnd: HWND, slot: &mut u32) {
    let swap = |c: u32| (c & 0xFF) << 16 | c & 0xFF00 | c >> 16;
    let mut saved = [COLORREF(0xFFFFFF); 16];
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: COLORREF(swap(*slot)),
        lpCustColors: saved.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut cc) }.as_bool() {
        *slot = swap(cc.rgbResult.0);
        app().apply();
    }
}

fn pick_sound(hwnd: HWND) {
    let filter = wide(tr(
        "Audio\0*.wav;*.mp3;*.m4a;*.aac;*.flac;*.wma\0All files\0*.*\0",
        "Звук\0*.wav;*.mp3;*.m4a;*.aac;*.flac;*.wma\0Все файлы\0*.*\0",
    ));
    let mut file = [0u16; 1024];
    let mut of = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut of) }.as_bool() {
        return;
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    let path = String::from_utf16_lossy(&file[..n]);
    // Decoding loads the media stack; a worker thread keeps it out of the UI thread's life.
    let ok = std::thread::spawn(move || sound::import(&path).is_ok()).join().unwrap_or(false);
    let a = app();
    if ok {
        a.cfg.sound = sound::CUSTOM;
        a.apply();
        a.reload_sound();
        a.preview_sound(0.5);
    } else {
        a.notify("TykTyk", tr("Windows could not read this audio file.", "Windows не смогла прочитать этот звуковой файл."));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(u) = ui() else { return DefWindowProcW(hwnd, msg, wp, lp) };
    let at = || {
        let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32, (lp.0 >> 16 & 0xFFFF) as i16 as f32);
        (x / u.scale, y / u.scale)
    };
    let hit = |p| controls().into_iter().find(|&c| rect(c).has(p));
    match msg {
        WM_PAINT => u.paint(),
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => u.tick(),
        WM_MOUSEMOVE => {
            let p = at();
            if let Some(d) = u.drag {
                u.drag_to(d, p.0);
            }
            let h = hit(p);
            if h != u.hover {
                u.hover = h;
                u.redraw();
                let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut track);
            }
        }
        WM_MOUSELEAVE => {
            u.hover = None;
            u.redraw();
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let p = at();
            u.focus = None;
            u.end_capture(None);
            u.end_typing(true);
            match hit(p) {
                Some(id @ (Id::Size | Id::Mood | Id::Volume | Id::Away | Id::Thick)) => {
                    u.drag = Some(id);
                    SetCapture(hwnd);
                    u.drag_to(id, p.0);
                }
                Some(id) => u.activate(id),
                None => {}
            }
        }
        WM_LBUTTONUP => {
            if let Some(d) = u.drag.take() {
                let _ = ReleaseCapture();
                match d {
                    Id::Volume => app().preview_sound(0.5),
                    Id::Mood => u.preview_tap(),
                    _ => {}
                }
                u.redraw();
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !u.key(wp.0 as u32) {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
        }
        WM_KILLFOCUS => {
            u.end_capture(None);
            u.end_typing(true);
        }
        MSG_DIALOG => {
            match wp.0 {
                1 => pick_color(hwnd, &mut app().cfg.color),
                2 => pick_color(hwnd, &mut app().cfg.pen),
                _ => pick_sound(hwnd),
            }
            refresh();
        }
        // Minimising means "go to the tray".
        WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_MINIMIZE as usize => {
            let _ = DestroyWindow(hwnd);
        }
        WM_DESTROY => {
            u.end_capture(None);
            u.end_typing(true);
            drop(Box::from_raw(UI.replace(std::ptr::null_mut())));
            app().maybe_restart();
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_waits_fit_the_slider() {
        for (i, &s) in AWAY.iter().enumerate() {
            assert_eq!(away_position(s), i as f32 / (AWAY.len() - 1) as f32);
        }
        let all: Vec<f32> = [1, 2, 4, 6, 8, 25, 60, 90, AWAY_MAX, 0].map(away_position).to_vec();
        assert!(all.windows(2).all(|w| w[0] <= w[1]) && all.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}
