//! The pointer on screen. It lives on its own thread that exists only while the pointer is on,
//! wakes up on mouse input and sleeps again as soon as the animation settles.

use crate::{art, canvas, config::Config, gfx::Surface, glove::Glove, motion::*, sound, win::*};
use std::{collections::VecDeque, sync::{atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, mpsc::*, Arc, Mutex}, thread::JoinHandle};
use windows::{core::*, Win32::{
    Foundation::*, Graphics::{Dwm::DwmFlush, Gdi::*}, Security::*,
    System::{LibraryLoader::{GetModuleHandleW, GetProcAddress}, StationsAndDesktops::*, Threading::*},
    UI::{Accessibility::*, HiDpi::*, Input::*, Magnification::*, WindowsAndMessaging::*},
}};

pub const MSG_TAP: u32 = WM_APP + 1;
/// The drawing chord, seen by the presentation hook.
pub const MSG_DRAW: u32 = WM_APP + 4;
const MSG_CONFIG: u32 = WM_APP + 2;
const MSG_RECHECK: u32 = WM_APP + 3;
/// Runs for a moment after a press or a change of window, when menus and system panels
/// tend to slide in under a still mouse.
const TIMER_MENU: usize = 1;
/// Runs while the hand is the mouse cursor, to notice the Start menu closing under a still mouse.
const TIMER_COVER: usize = 2;
/// Wakes a resting hand when it is time to leave the screen.
const TIMER_AWAY: usize = 3;
const FADE: f64 = 0.3;
/// Pixels the mouse must travel to count as used; a shaken desk moves it less.
const NUDGE: i32 = 3;
const FLASHES: usize = 3;
const FLASH_RADIUS: f32 = 50.0;

static THREAD: AtomicU32 = AtomicU32::new(0);

/// Lifts the hand back above a window that has just appeared on top.
pub fn raise() {
    unsafe {
        let _ = PostThreadMessageW(THREAD.load(Relaxed), MSG_RECHECK, WPARAM(0), LPARAM(0));
    }
}

pub struct Overlay {
    pub thread: u32,
    join: Option<JoinHandle<()>>,
    config: Arc<Mutex<Config>>,
    /// While set, taps come from the presentation hook instead of raw input.
    pub presenting: Arc<AtomicBool>,
}

impl Overlay {
    pub fn start(cfg: &Config, sound: Sender<sound::Cmd>) -> Option<Overlay> {
        let config = Arc::new(Mutex::new(cfg.clone()));
        let presenting = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (c, p) = (config.clone(), presenting.clone());
        let join = std::thread::Builder::new().name("overlay".into()).spawn(move || unsafe {
            if let Some(mut s) = State::new(c, p, sound) {
                let _ = tx.send(GetCurrentThreadId());
                s.run();
            }
        }).ok()?;
        let thread = rx.recv().ok()?;
        THREAD.store(thread, Relaxed);
        Some(Overlay { thread, join: Some(join), config, presenting })
    }

    pub fn update(&self, cfg: &Config) {
        *self.config.lock().unwrap() = cfg.clone();
        unsafe {
            let _ = PostThreadMessageW(self.thread, MSG_CONFIG, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        THREAD.store(0, Relaxed);
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        self.join.take().map(|j| j.join());
    }
}

/// What is on the glass now; an equal picture only needs the window moved.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    tilt: f32,
    pose: Pose,
    offset: (i32, i32),
    clipped: bool,
    alpha: f32,
}

struct Flash {
    hwnd: HWND,
    surface: Option<Surface>,
    level: u8,
    at: POINT,
    born: f64,
    live: bool,
}

struct State {
    hwnd: HWND,
    surface: Option<Surface>,
    flashes: Vec<Flash>,
    shared: Arc<Mutex<Config>>,
    presenting: Arc<AtomicBool>,
    cfg: Config,
    sound: Sender<sound::Cmd>,
    hooks: [HWINEVENTHOOK; 3],
    watch_from: f64,
    /// When and where the mouse was last used.
    used: f64,
    used_at: POINT,
    away: bool,
    /// Raw input can arrive before the cursor has moved, so each one earns a second look.
    look_again: bool,
    tilt: Tilt,
    tap: Tap,
    series: Series,
    presses: VecDeque<POINT>,
    shown: Option<Shown>,
    monitor: HMONITOR,
    bounds: Bounds,
    dpi: f32,
    cursor_hidden: bool,
    glove: Glove,
    suspended: bool,
    covered: bool,
    /// Left = 1, right = 2, as seen by raw input.
    buttons: u8,
    last_cover_check: f64,
    last: f64,
    band: Option<unsafe extern "system" fn(HWND, *mut u32) -> BOOL>,
}

const CLASS: PCWSTR = w!("TykTykOverlay");

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DISPLAYCHANGE {
        let _ = PostThreadMessageW(GetCurrentThreadId(), MSG_RECHECK, WPARAM(0), LPARAM(0));
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe extern "system" fn on_win_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let _ = PostThreadMessageW(GetCurrentThreadId(), MSG_RECHECK, WPARAM(0), LPARAM(0));
}

fn layered() -> Option<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS, w!("TykTyk pointer"), WS_POPUP, 0, 0, 1, 1, None, None, instance(), None,
        ).ok()
    }
}

/// Windows keeps our process from seeing input while an administrator's window is in front.
unsafe fn foreground_out_of_reach() -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    if pid == 0 {
        return false;
    }
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
    let mut token = HANDLE::default();
    let blocked = match OpenProcessToken(process, TOKEN_QUERY, &mut token) {
        Ok(()) => {
            let _ = CloseHandle(token);
            false
        }
        Err(e) => e.code() == E_ACCESSDENIED,
    };
    let _ = CloseHandle(process);
    blocked
}

/// False on the UAC and lock screens, where the real cursor must stay visible.
unsafe fn on_user_desktop() -> bool {
    match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
        Ok(d) => {
            let _ = CloseDesktop(d);
            true
        }
        Err(_) => false,
    }
}

impl State {
    unsafe fn new(shared: Arc<Mutex<Config>>, presenting: Arc<AtomicBool>, sound: Sender<sound::Cmd>) -> Option<State> {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        register(CLASS, wndproc, false);
        let hwnd = layered()?;
        let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32).ok()?;
        let flags = WINEVENT_OUTOFCONTEXT;
        let hook = |e| SetWinEventHook(e, e, None, Some(on_win_event), 0, 0, flags);
        let _ = MagInitialize();
        let cfg = shared.lock().unwrap().clone();
        let band = GetModuleHandleW(w!("user32.dll")).ok()
            .and_then(|m| GetProcAddress(m, s!("GetWindowBand")))
            .map(|f| std::mem::transmute(f));
        let mut s = State {
            hwnd,
            surface: None,
            flashes: vec![],
            shared,
            presenting,
            cfg,
            sound,
            hooks: [hook(EVENT_SYSTEM_FOREGROUND), hook(EVENT_SYSTEM_DESKTOPSWITCH), hook(EVENT_SYSTEM_MENUPOPUPSTART)],
            watch_from: 0.0,
            used: now(),
            used_at: POINT::default(),
            away: false,
            look_again: false,
            tilt: Tilt::default(),
            tap: Tap::default(),
            series: Series::default(),
            presses: VecDeque::new(),
            shown: None,
            monitor: HMONITOR::default(),
            bounds: Bounds::default(),
            dpi: 1.0,
            cursor_hidden: false,
            glove: Glove::default(),
            suspended: false,
            covered: false,
            buttons: 0,
            last_cover_check: -1.0,
            last: now(),
            band,
        };
        s.recheck();
        Some(s)
    }

    unsafe fn run(&mut self) {
        let mut msg = MSG::default();
        let mut active = true;
        loop {
            if !active {
                // Nothing moves: block here at zero cost until the mouse does.
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    return;
                }
                self.handle(&msg);
                self.last = now() - 1.0 / 60.0;
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                self.handle(&msg);
            }
            active = self.frame();
            if active {
                let before = now();
                let synced = DwmFlush().is_ok();
                if !synced || now() - before < 0.0005 {
                    Sleep(4); // display asleep: DwmFlush no longer paces us
                }
            }
        }
    }

    unsafe fn handle(&mut self, msg: &MSG) {
        match msg.message {
            WM_INPUT => {
                self.look_again = true;
                if !self.presenting.load(Relaxed) {
                    self.buttons(HRAWINPUT(msg.lParam.0 as _));
                }
            }
            MSG_TAP => self.press(),
            MSG_DRAW if self.cfg.draw => canvas::open(self.cfg.pen, self.cfg.thick, false),
            MSG_CONFIG => {
                self.cfg = self.shared.lock().unwrap().clone();
                self.shown = None;
                self.glove.stale();
            }
            MSG_RECHECK => self.recheck(),
            // The next frame checks the clock.
            WM_TIMER if msg.wParam.0 == TIMER_AWAY => {
                let _ = KillTimer(self.hwnd, TIMER_AWAY);
            }
            WM_TIMER if msg.wParam.0 == TIMER_COVER => {
                let _ = KillTimer(self.hwnd, TIMER_COVER); // the next frame sets it again if needed
                self.last_cover_check = -1.0;
            }
            WM_TIMER if msg.wParam.0 == TIMER_MENU => {
                self.last_cover_check = -1.0; // the next frame looks again
                if now() - self.watch_from > 1.2 {
                    let _ = KillTimer(self.hwnd, TIMER_MENU);
                }
            }
            _ => {}
        }
        DispatchMessageW(msg);
    }

    unsafe fn buttons(&mut self, h: HRAWINPUT) {
        let mut raw = RAWINPUT::default();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let n = GetRawInputData(h, RID_INPUT, Some(&mut raw as *mut _ as _), &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
        if n == u32::MAX || n == 0 {
            return;
        }
        let pressed = (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN) as u16;
        let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
        if flags == 0 {
            return;
        }
        self.used = now();
        for (down, up, bit) in [(RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP, 1), (RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP, 2)] {
            if flags & up as u16 != 0 {
                self.buttons &= !bit;
            }
            if flags & down as u16 != 0 {
                self.buttons |= bit;
            }
        }
        if flags & pressed != 0 {
            // Only right first, then left; the other order stays an ordinary pair of clicks.
            let left_joined = flags & RI_MOUSE_LEFT_BUTTON_DOWN as u16 != 0 && self.buttons & 2 != 0;
            if left_joined && self.cfg.draw {
                self.buttons = 0;
                canvas::open(self.cfg.pen, self.cfg.thick, true);
            } else {
                self.press();
            }
        }
    }

    unsafe fn press(&mut self) {
        if self.suspended || canvas::active() {
            return;
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let t = now();
        self.used = t;
        self.watch();
        let hit = self.series.press(t, self.cfg.mood);
        self.tap.press(hit, t);
        if self.presses.len() < 2 {
            self.presses.push_back(p);
        } else {
            self.presses[1] = p;
        }
        if !self.cfg.muted {
            let _ = self.sound.send(sound::Cmd::Warm);
        }
    }

    unsafe fn watch(&mut self) {
        self.watch_from = now();
        SetTimer(self.hwnd, TIMER_MENU, 100, None);
    }

    /// Something changed around us: window in front, desktop or displays.
    unsafe fn recheck(&mut self) {
        self.suspended = !on_user_desktop() || foreground_out_of_reach();
        self.monitor = HMONITOR::default();
        self.last_cover_check = -1.0;
        self.watch();
        self.shown = None;
        if self.cursor_hidden && !self.suspended {
            let _ = MagShowSystemCursor(false); // some transitions bring the system cursor back
        }
        let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }

    /// Menus, tooltips and other topmost windows open above us; climb back over them.
    /// Windows in a higher band (the Start menu) cannot be passed and do not count.
    unsafe fn stay_on_top(&self) {
        if self.shown.is_none() {
            return;
        }
        let mut above = GetWindow(self.hwnd, GW_HWNDPREV);
        for _ in 0..200 {
            let Ok(w) = above else { return };
            let mut band = 1;
            if let Some(get) = self.band {
                let _ = get(w, &mut band);
            }
            if band <= 1 && IsWindowVisible(w).as_bool() {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                return;
            }
            above = GetWindow(w, GW_HWNDPREV);
        }
    }

    /// The Start menu and friends live above every normal window, so there the hand
    /// turns into the mouse cursor itself.
    unsafe fn is_covered(&self, p: POINT) -> bool {
        let Some(get) = self.band else { return false };
        let mut band = 0;
        let root = GetAncestor(WindowFromPoint(p), GA_ROOT);
        !root.is_invalid() && get(root, &mut band).as_bool() && band > 1
    }

    unsafe fn hide(&mut self) {
        if self.cursor_hidden || self.shown.is_some() {
            let _ = MagShowSystemCursor(true);
            self.cursor_hidden = false;
        }
        self.glove.take_off();
        let _ = ShowWindow(self.hwnd, SW_HIDE);
        self.shown = None;
        self.tilt.reset();
        self.tap = Tap::default();
        self.presses.clear();
    }

    /// Takes the hand off the screen and keeps the system cursor hidden too.
    unsafe fn leave(&mut self) {
        self.cursor_hidden = MagShowSystemCursor(false).as_bool();
        self.glove.take_off();
        let _ = ShowWindow(self.hwnd, SW_HIDE);
        self.shown = None;
    }

    /// Draws one frame; returns whether another one is needed.
    unsafe fn frame(&mut self) -> bool {
        let t = now();
        let look_again = std::mem::take(&mut self.look_again);
        let dt = (t - self.last) as f32;
        self.last = t;
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() {
            self.suspended = true;
        }
        if t - self.last_cover_check > 0.08 {
            self.last_cover_check = t;
            self.covered = self.is_covered(p);
            self.stay_on_top();
        }
        if (p.x - self.used_at.x).abs() >= NUDGE || (p.y - self.used_at.y).abs() >= NUDGE {
            (self.used, self.used_at) = (t, p);
        }
        let rest = t - self.used;
        let away_after = if self.cfg.away == 0 { f64::INFINITY } else { self.cfg.away as f64 };
        if self.suspended {
            self.away = false;
            self.hide();
            return self.draw_flashes(t);
        }

        if rest >= away_after + FADE {
            if !self.away {
                self.away = true;
                self.leave();
            }
            return self.draw_flashes(t) || look_again;
        }
        if self.away {
            self.away = false;
            self.tilt.reset();
        }

        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        if monitor != self.monitor {
            self.monitor = monitor;
            self.shown = None;
            self.glove.stale();
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let r = info.rcMonitor;
            self.bounds = Bounds { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 };
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            self.dpi = dx as f32 / 96.0;
        }

        let (tilt, still) = self.tilt.step((p.x as f32, p.y as f32), self.bounds, dt);
        let (pose, landed) = self.tap.step(t);
        if let Some(hit) = landed {
            let at = self.presses.pop_front().unwrap_or(p);
            if !self.cfg.muted {
                let _ = self.sound.send(sound::Cmd::Play(self.cfg.sound, self.cfg.volume, hit.energy));
            }
            if self.cfg.flashes && hit.flash > 0 && !self.covered {
                self.spawn_flash(hit.flash, at, t);
            }
        }
        let behind = self.covered && self.draw_cursor(tilt, pose);
        if !self.covered {
            let alpha = 1.0 - ((rest - away_after) / FADE).max(0.0) as f32;
            self.draw_pointer(p, tilt, pose, alpha);
            self.glove.take_off();
        }
        let flashing = self.draw_flashes(t);
        let busy = !still || !self.tap.idle() || flashing || behind || look_again || rest >= away_after;
        if !busy && self.cfg.away != 0 {
            SetTimer(self.hwnd, TIMER_AWAY, ((away_after - rest) * 1000.0) as u32 + 10, None);
        }
        busy
    }

    unsafe fn draw_cursor(&mut self, tilt: f32, pose: Pose) -> bool {
        let unit = art::UNIT * art::SIZES[self.cfg.size] * self.dpi;
        let limit = (self.bounds.bottom - self.bounds.top) as i32;
        let behind = self.glove.wear(self.cfg.style, self.cfg.color, unit, limit, tilt, pose);
        if self.cursor_hidden {
            let _ = MagShowSystemCursor(true);
            self.cursor_hidden = false;
        }
        SetTimer(self.hwnd, TIMER_COVER, 200, None);
        if self.shown.take().is_some() {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        behind
    }

    unsafe fn draw_pointer(&mut self, p: POINT, tilt: f32, pose: Pose, alpha: f32) {
        // Lean changes below a tenth of a degree are invisible; reuse the picture.
        let tilt = (tilt * 600.0).round() / 600.0;
        if let Some(s) = self.shown {
            if s.tilt == tilt && s.pose == pose && s.alpha == alpha && !s.clipped {
                let _ = UpdateLayeredWindow(self.hwnd, None, Some(&POINT { x: p.x + s.offset.0, y: p.y + s.offset.1 }),
                    None, None, None, COLORREF(0), None, UPDATE_LAYERED_WINDOW_FLAGS(0));
                return;
            }
        }
        let unit = art::UNIT * art::SIZES[self.cfg.size] * self.dpi;
        let (px, py) = (p.x as f32, p.y as f32);
        let (l, t, r, b) = art::extent(art::placement((px, py), unit, tilt, pose), pose);
        // Do not draw the part of the stick that hangs below the screen.
        let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (vr, vb) = (vx + GetSystemMetrics(SM_CXVIRTUALSCREEN), vy + GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let full = (l.floor() as i32 - 1, t.floor() as i32 - 1, r.ceil() as i32 + 1, b.ceil() as i32 + 1);
        let cut = (full.0.max(vx), full.1.max(vy), full.2.min(vr), full.3.min(vb));
        let (w, h) = (cut.2 - cut.0, cut.3 - cut.1);
        if w <= 0 || h <= 0 {
            return;
        }
        let Some(s) = Surface::ensure(&mut self.surface, w, h) else { return };
        s.clear(w, h);
        let place = art::placement((px - cut.0 as f32, py - cut.1 as f32), unit, tilt, pose);
        art::draw_pointer(&mut s.pixmap(), self.cfg.style, self.cfg.color, place, pose);
        s.present(self.hwnd, cut.0, cut.1, w, h, alpha);
        if self.shown.is_none() {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        if !self.cursor_hidden {
            self.cursor_hidden = MagShowSystemCursor(false).as_bool();
        }
        self.shown = Some(Shown { tilt, pose, offset: (cut.0 - p.x, cut.1 - p.y), clipped: cut != full, alpha });
    }

    unsafe fn spawn_flash(&mut self, level: u8, at: POINT, t: f64) {
        let slot = match self.flashes.iter().position(|f| !f.live) {
            Some(i) => i,
            None if self.flashes.len() < FLASHES => {
                let Some(hwnd) = layered() else { return };
                self.flashes.push(Flash { hwnd, surface: None, level, at, born: t, live: false });
                self.flashes.len() - 1
            }
            None => (0..FLASHES).min_by(|&a, &b| self.flashes[a].born.total_cmp(&self.flashes[b].born)).unwrap(),
        };
        let f = &mut self.flashes[slot];
        (f.level, f.at, f.born, f.live) = (level, at, t, true);
    }

    unsafe fn draw_flashes(&mut self, t: f64) -> bool {
        let full = FLASH_RADIUS * art::SIZES[self.cfg.size] * self.dpi;
        let side = (full * 2.3).ceil() as i32;
        let mut any = false;
        for f in self.flashes.iter_mut().filter(|f| f.live) {
            let Some((scale, alpha)) = flash_at(t - f.born) else {
                f.live = false;
                let _ = ShowWindow(f.hwnd, SW_HIDE);
                continue;
            };
            any = true;
            let Some(s) = Surface::ensure(&mut f.surface, side, side) else { continue };
            s.clear(side, side);
            let c = side as f32 / 2.0;
            art::draw_flash(&mut s.pixmap(), f.level, (c, c), full * scale);
            s.present(f.hwnd, f.at.x - side / 2, f.at.y - side / 2, side, side, alpha);
            // Keep the burst under the hand.
            let _ = SetWindowPos(f.hwnd, self.hwnd, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        any
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            self.glove.take_off();
            let _ = MagShowSystemCursor(true);
            let _ = MagUninitialize();
            for h in self.hooks {
                let _ = UnhookWinEvent(h);
            }
            let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() };
            let _ = RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32);
            for f in &self.flashes {
                let _ = DestroyWindow(f.hwnd);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
