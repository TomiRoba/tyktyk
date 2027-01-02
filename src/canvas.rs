//! Drawing on the screen: a see-through sheet over one monitor.
//! Left button draws, the wheel sets the line thickness, right button (or Esc) wipes the sheet and leaves.
//! The sheet, its bitmap and its thread exist only while it is open.

use crate::{app, art, gfx::Surface, overlay, win::*};
use std::{cell::Cell, sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst}};
use tiny_skia::*;
use windows::{core::*, Win32::{
    Foundation::*, Graphics::{Dwm::DwmFlush, Gdi::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
}};

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Openings left that still show the label with the rules.
pub static HINTS: AtomicU8 = AtomicU8::new(0);
const CLASS: PCWSTR = w!("TykTykCanvas");
/// Line thickness, pixels at 100% scale.
pub const THICK: std::ops::RangeInclusive<u32> = 2..=24;
const TIMER_SAMPLE: usize = 1;

pub fn active() -> bool {
    ACTIVE.load(SeqCst)
}

/// `release_left`: the app underneath already saw the left button go down, so let go of it there.
pub fn open(pen: u32, thick: u32, release_left: bool) {
    if ACTIVE.swap(true, SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("canvas".into()).spawn(move || {
        unsafe { run(pen, thick, release_left) };
        ACTIVE.store(false, SeqCst);
    });
    if spawned.is_err() {
        ACTIVE.store(false, SeqCst);
    }
}

struct Canvas {
    hwnd: HWND,
    surface: Surface,
    origin: POINT,
    dpi: f32,
    pen: u32,
    thick: u32,
    /// A dot by the pointer that shows the new thickness for a moment.
    sample: Option<(HWND, Surface)>,
    /// The right button went down here, so its release means "leave". The release that ends
    /// the opening chord has no matching press and is ignored.
    leaving: bool,
    last: Option<(f32, f32)>,
    mid: (f32, f32),
}

thread_local!(static CANVAS: Cell<*mut Canvas> = const { Cell::new(std::ptr::null_mut()) });

unsafe fn run(pen: u32, thick: u32, release_left: bool) {
    register(CLASS, wndproc, false);
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(monitor, &mut info);
    let (mut dpi, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
    let b = info.rcMonitor;
    let (w, h) = (b.right - b.left, b.bottom - b.top);
    let Some(surface) = Surface::new(w, h) else { return };
    let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("TykTyk canvas"), WS_POPUP,
        b.left, b.top, w, h, None, None, instance(), None) else { return };
    let mut c = Canvas {
        hwnd,
        surface,
        origin: POINT { x: b.left, y: b.top },
        dpi: dpi as f32 / 96.0,
        pen,
        thick,
        sample: None,
        leaving: false,
        last: None,
        mid: (0.0, 0.0),
    };
    let hint = HINTS.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)).is_ok();
    c.blank(hint);
    if hint {
        if let Ok(h) = FindWindowW(app::CLASS, None) {
            let _ = PostMessageW(h, app::MSG_HINT, WPARAM(0), LPARAM(0));
        }
    }
    c.show(1.0);
    CANVAS.set(&mut c);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = SetForegroundWindow(hwnd); // for Esc; the mouse works either way
    overlay::raise();
    if release_left {
        let up = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_LEFTUP, ..Default::default() } } };
        SendInput(&[up], std::mem::size_of::<INPUT>() as i32);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        DispatchMessageW(&msg);
    }
    if let Some((h, _)) = c.sample.take() {
        let _ = DestroyWindow(h);
    }
    if c.thick != thick {
        if let Ok(h) = FindWindowW(app::CLASS, None) {
            let _ = PostMessageW(h, app::MSG_THICK, WPARAM(c.thick as usize), LPARAM(0));
        }
    }
    for i in (0..6).rev() {
        c.show(i as f32 / 6.0);
        let _ = DwmFlush();
    }
    CANVAS.set(std::ptr::null_mut());
    let _ = DestroyWindow(hwnd);
}

fn round(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }
}

impl Canvas {
    /// Clean sheet: a cartoon frame around the screen and, for beginners, a label with the two rules.
    fn blank(&mut self, hint: bool) {
        let (w, h, k) = (self.surface.w as f32, self.surface.h as f32, self.dpi);
        {
            let mut pm = self.surface.pixmap();
            // Fully clear pixels would let clicks through; 1/255 is invisible but solid.
            pm.fill(art::rgb(0, 1.0 / 255.0));
            for (inset, width, color) in [(3.5, 7.0, art::INK), (4.0, 4.0, art::SUN)] {
                let path = art::round_rect(inset * k, inset * k, w - 2.0 * inset * k, h - 2.0 * inset * k, 14.0 * k);
                pm.stroke_path(&path, &art::paint(art::rgb(color, 1.0)), &round(width * k), Transform::identity(), None);
            }
        }
        if !hint {
            return;
        }
        let text = tr("Left button draws · wheel sets thickness · right exits", "Левая кнопка рисует · колёсико меняет толщину · правая выходит");
        unsafe {
            let dc = self.surface.dc;
            let font = CreateFontW(-(15.0 * k) as i32, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32, ANTIALIASED_QUALITY.0 as u32, 0, w!("Segoe UI"));
            let old = SelectObject(dc, font);
            let mut s: Vec<u16> = text.encode_utf16().collect();
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &s, &mut size);
            let (pw, ph) = (size.cx as f32 + 58.0 * k, 38.0 * k);
            let (x, y) = ((w - pw) / 2.0, 20.0 * k);
            {
                let mut pm = self.surface.pixmap();
                let pill = art::round_rect(x, y, pw, ph, ph / 2.0);
                pm.stroke_path(&pill, &art::paint(art::rgb(art::INK, 1.0)), &round(5.0 * k), Transform::identity(), None);
                pm.fill_path(&pill, &art::paint(art::rgb(art::SUN, 1.0)), FillRule::Winding, Transform::identity(), None);
                let dot = PathBuilder::from_circle(x + 21.0 * k, y + ph / 2.0, 7.0 * k).unwrap();
                pm.stroke_path(&dot, &art::paint(art::rgb(art::INK, 1.0)), &round(4.0 * k), Transform::identity(), None);
                pm.fill_path(&dot, &art::paint(art::rgb(self.pen, 1.0)), FillRule::Winding, Transform::identity(), None);
            }
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF((art::INK & 0xFF) << 16 | art::INK & 0xFF00 | art::INK >> 16));
            let mut rc = RECT { left: (x + 38.0 * k) as i32, top: y as i32, right: (x + pw) as i32, bottom: (y + ph) as i32 };
            DrawTextW(dc, &mut s, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP);
            SelectObject(dc, old);
            let _ = DeleteObject(font);
            // GDI text leaves alpha at zero; the label behind it is opaque.
            let stride = self.surface.w as usize * 4;
            let px = self.surface.pixels();
            for row in rc.top as usize..rc.bottom as usize {
                for x in rc.left as usize..(rc.right as f32 - 20.0 * k) as usize {
                    px[row * stride + x * 4 + 3] = 255;
                }
            }
        }
    }

    fn show(&self, alpha: f32) {
        self.surface.present(self.hwnd, self.origin.x, self.origin.y, self.surface.w, self.surface.h, alpha);
    }

    unsafe fn turn_wheel(&mut self, delta: i16) {
        let step = if self.thick >= 10 { 2 } else { 1 };
        let next = if delta > 0 { self.thick + step } else { self.thick - step };
        self.thick = next.clamp(*THICK.start(), *THICK.end());
        let side = (40.0 * self.dpi) as i32;
        if self.sample.is_none() {
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let Ok(h) = CreateWindowExW(style, CLASS, w!("TykTyk line"), WS_POPUP, 0, 0, 1, 1, None, None, instance(), None) else { return };
            let Some(s) = Surface::new(side, side) else {
                let _ = DestroyWindow(h);
                return;
            };
            self.sample = Some((h, s));
        }
        let Some((h, s)) = &mut self.sample else { return };
        s.clear(side, side);
        let (mid, r) = (side as f32 / 2.0, self.thick as f32 * self.dpi / 2.0);
        for (radius, color) in [(r + 2.0 * self.dpi, art::INK), (r, self.pen)] {
            if let Some(dot) = PathBuilder::from_circle(mid, mid, radius) {
                s.pixmap().fill_path(&dot, &art::paint(art::rgb(color, 1.0)), FillRule::Winding, Transform::identity(), None);
            }
        }
        // Up and to the left of the tip, where the hand does not cover it.
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let away = (30.0 * self.dpi) as i32 + side / 2;
        s.present(*h, p.x - away, p.y - away, side, side, 1.0);
        let _ = ShowWindow(*h, SW_SHOWNOACTIVATE);
        SetTimer(self.hwnd, TIMER_SAMPLE, 800, None);
    }

    /// Adds one smoothed piece of line and sends only that piece to the screen.
    fn line_to(&mut self, p: (f32, f32)) {
        let Some(last) = self.last else { return };
        let mid = ((last.0 + p.0) / 2.0, (last.1 + p.1) / 2.0);
        let mut pb = PathBuilder::new();
        pb.move_to(self.mid.0, self.mid.1);
        pb.quad_to(last.0, last.1, mid.0, mid.1);
        self.ink(pb, &[self.mid, last, mid]);
        self.mid = mid;
        self.last = Some(p);
    }

    fn ink(&mut self, pb: PathBuilder, pts: &[(f32, f32)]) {
        let (pen, rim) = (self.thick as f32 * self.dpi, (self.thick + 4) as f32 * self.dpi);
        let Some(path) = pb.finish() else { return };
        {
            let mut pm = self.surface.pixmap();
            pm.stroke_path(&path, &art::paint(art::rgb(self.pen, 1.0)), &round(pen), Transform::identity(), None);
            // The dark rim slides under everything drawn so far, so joints stay clean.
            let mut under = art::paint(art::rgb(art::INK, 1.0));
            under.blend_mode = BlendMode::DestinationOver;
            pm.stroke_path(&path, &under, &round(rim), Transform::identity(), None);
        }
        let pad = rim / 2.0 + 2.0;
        let fold = |f: fn(f32, f32) -> f32, g: fn(&(f32, f32)) -> f32| pts.iter().map(g).reduce(f).unwrap();
        let dirty = RECT {
            left: ((fold(f32::min, |p| p.0) - pad) as i32).max(0),
            top: ((fold(f32::min, |p| p.1) - pad) as i32).max(0),
            right: ((fold(f32::max, |p| p.0) + pad) as i32).min(self.surface.w),
            bottom: ((fold(f32::max, |p| p.1) + pad) as i32).min(self.surface.h),
        };
        let (size, src) = (SIZE { cx: self.surface.w, cy: self.surface.h }, POINT::default());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &self.origin,
            psize: &size,
            hdcSrc: self.surface.dc,
            pptSrc: &src,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
            ..Default::default()
        };
        unsafe {
            let _ = UpdateLayeredWindowIndirect(self.hwnd, &info);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(c) = CANVAS.get().as_mut() else { return DefWindowProcW(hwnd, msg, wp, lp) };
    let p = ((lp.0 & 0xFFFF) as i16 as f32 + 0.5, (lp.0 >> 16 & 0xFFFF) as i16 as f32 + 0.5);
    match msg {
        WM_LBUTTONDOWN => {
            c.last = Some(p);
            c.mid = p;
            SetCapture(hwnd);
            let mut dot = PathBuilder::new();
            dot.move_to(p.0, p.1);
            dot.line_to(p.0 + 0.1, p.1);
            c.ink(dot, &[p]);
        }
        WM_MOUSEMOVE => c.line_to(p),
        WM_LBUTTONUP => {
            if c.last.is_some() {
                c.line_to(p);
                c.line_to(p);
                c.last = None;
                let _ = ReleaseCapture();
            }
        }
        WM_MOUSEWHEEL => c.turn_wheel((wp.0 >> 16) as i16),
        WM_TIMER => {
            let _ = KillTimer(hwnd, TIMER_SAMPLE);
            if let Some((h, _)) = &c.sample {
                let _ = ShowWindow(*h, SW_HIDE);
            }
        }
        WM_RBUTTONDOWN => c.leaving = true,
        // Leaving on release, so the app underneath never gets half a right click.
        WM_RBUTTONUP if c.leaving => PostQuitMessage(0),
        WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => PostQuitMessage(0),
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(None, IDC_CROSS).unwrap_or_default());
            return LRESULT(1);
        }
        WM_DISPLAYCHANGE | WM_CLOSE => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}
