//! The resident part: tray icon, hotkeys, single instance and update schedule.
//! With the pointer off this is one thread blocked in GetMessage.

use crate::{art, canvas, config::*, gfx::Surface, overlay::Overlay, presentation::Presentation, settings, setup, sound, update, win::*};
use std::{cell::Cell, sync::mpsc::Sender};
use windows::{core::*, Win32::{
    Foundation::*, System::{Registry::*, Threading::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
}};

pub const CLASS: PCWSTR = w!("TykTykApp");
const MSG_TRAY: u32 = WM_APP + 10;
const MSG_SHOW: u32 = WM_APP + 11;
const MSG_UPDATE: u32 = WM_APP + 12;
/// The wheel changed the line while drawing.
pub const MSG_THICK: u32 = WM_APP + 14;
/// The canvas has shown its label once more.
pub const MSG_HINT: u32 = WM_APP + 13;
const TIMER_FIRST_CHECK: usize = 1;
const TIMER_CHECK: usize = 2;
const KEY_TOGGLE: i32 = 1;
const KEY_PRESENT: i32 = 2;
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

#[derive(Clone, PartialEq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Failed,
    Ready(String),
}

pub struct App {
    hwnd: HWND,
    pub cfg: Config,
    overlay: Option<Overlay>,
    present: Option<Presentation>,
    sound: Option<Sender<sound::Cmd>>,
    icon: HICON,
    taskbar_created: u32,
    pub update: UpdateState,
    manual_check: bool,
    pub keys_ok: [bool; 2],
}

thread_local!(static APP: Cell<*mut App> = const { Cell::new(std::ptr::null_mut()) });

/// The app state; only valid on the main thread, where every window lives.
#[allow(clippy::mut_from_ref)]
pub fn app() -> &'static mut App {
    unsafe { &mut *APP.get() }
}

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if setup::handle(&args) {
            return;
        }
        let Ok(mutex) = CreateMutexW(None, false, w!("TykTyk.SingleInstance")) else { return };
        // After an update the old copy needs a moment to leave.
        let wait = if has("--updated") { 8000 } else { 0 };
        let got = WaitForSingleObject(mutex, wait);
        if got != WAIT_OBJECT_0 && got != WAIT_ABANDONED {
            if let Ok(h) = FindWindowW(CLASS, None) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(h, if has("--quit") { WM_CLOSE } else { MSG_SHOW }, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if has("--quit") {
            return;
        }
        update::clean();
        crate::glove::Glove::recover();
        setup::sync_version();
        register(CLASS, wndproc, false);
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("TykTyk"), WS_POPUP, 0, 0, 0, 0, None, None, instance(), None) else { return };
        let (cfg, first_run) = Config::load();
        canvas::HINTS.store(cfg.hints, std::sync::atomic::Ordering::SeqCst);
        let state = Box::new(App {
            hwnd,
            cfg,
            overlay: None,
            present: None,
            sound: None,
            icon: HICON::default(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            update: UpdateState::Idle,
            manual_check: false,
            keys_ok: [true; 2],
        });
        APP.set(Box::into_raw(state));
        let a = app();
        if first_run {
            a.cfg.save();
        }
        a.add_tray();
        a.bind_keys();
        SetTimer(hwnd, TIMER_FIRST_CHECK, 10_000, None);
        SetCoalescableTimer(hwnd, TIMER_CHECK, 6 * 3600 * 1000, None, 60_000);
        efficiency(true);
        if has("--on") || first_run {
            a.set_enabled(true);
        }
        if !has("--tray") || has("--settings") {
            settings::open();
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(Box::from_raw(APP.replace(std::ptr::null_mut())));
        let _ = ReleaseMutex(mutex);
    }
}

/// Tells Windows to run us on efficient cores at low clocks while the pointer is off.
unsafe fn efficiency(on: bool) {
    let s = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &s as *const _ as _, std::mem::size_of_val(&s) as u32);
}

pub fn key_name(k: Hotkey) -> String {
    let mut s = String::new();
    for (bit, name) in [(2, "Ctrl+"), (1, "Alt+"), (4, "Shift+"), (8, "Win+")] {
        if k.mods & bit != 0 {
            s += name;
        }
    }
    match k.key {
        0x30..=0x39 | 0x41..=0x5A => s.push(k.key as u8 as char),
        0x70..=0x87 => s += &format!("F{}", k.key - 0x6F),
        _ => unsafe {
            let scan = MapVirtualKeyW(k.key, MAPVK_VK_TO_VSC_EX);
            let ext = if scan & 0xFF00 != 0 || matches!(k.key, 0x21..=0x2E) { 1 << 24 } else { 0 };
            let mut buf = [0u16; 32];
            let n = GetKeyNameTextW((((scan & 0xFF) << 16) | ext) as i32, &mut buf);
            s += &String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        },
    }
    s
}

impl App {
    pub fn enabled(&self) -> bool {
        self.overlay.is_some()
    }

    pub fn presenting(&self) -> bool {
        self.present.is_some()
    }

    fn sound(&mut self) -> Sender<sound::Cmd> {
        self.sound.get_or_insert_with(sound::start).clone()
    }

    pub fn preview_sound(&mut self, energy: f32) {
        if !self.cfg.muted {
            let (i, v) = (self.cfg.sound, self.cfg.volume);
            let _ = self.sound().send(sound::Cmd::Play(i, v, energy));
        }
    }

    pub fn reload_sound(&mut self) {
        let _ = self.sound().send(sound::Cmd::Reload);
    }

    pub fn set_enabled(&mut self, on: bool) {
        if on == self.enabled() {
            return;
        }
        unsafe {
            if on {
                efficiency(false);
                let s = self.sound();
                self.overlay = Overlay::start(&self.cfg, s);
            } else {
                self.present = None;
                self.overlay = None;
                self.sound = None;
                efficiency(true);
            }
        }
        self.refresh_tray();
        settings::refresh();
        self.maybe_restart();
    }

    pub fn set_presenting(&mut self, on: bool) {
        if on == self.presenting() {
            return;
        }
        if on {
            if !self.keys_ok[1] {
                // Without its hotkey there would be no way out with the mouse blocked.
                self.notify(tr("Presentation mode needs its hotkey", "Режиму презентации нужна горячая клавиша"),
                    tr("Another app uses this shortcut. Pick a different one in Settings.", "Это сочетание занято другой программой. Выберите другое в настройках."));
                return;
            }
            self.set_enabled(true);
            let Some(o) = &self.overlay else { return };
            self.present = Presentation::start(o.thread);
            o.presenting.store(self.present.is_some(), std::sync::atomic::Ordering::Relaxed);
            if self.present.is_some() {
                let how = format!("{} {}", key_name(self.cfg.present_key), tr("turns it off. Clicks only tap for now.", "— выключить. Пока клики только тапают."));
                self.notify(tr("Presentation mode is on", "Режим презентации включён"), &how);
            }
        } else {
            self.present = None;
            if let Some(o) = &self.overlay {
                o.presenting.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        }
        settings::refresh();
    }

    /// Saves the settings and hands them to the running pointer.
    pub fn apply(&mut self) {
        self.cfg.save();
        if let Some(o) = &self.overlay {
            o.update(&self.cfg);
        }
    }

    pub fn bind_keys(&mut self) {
        self.unbind_keys();
        for (i, (id, k)) in [(KEY_TOGGLE, self.cfg.toggle_key), (KEY_PRESENT, self.cfg.present_key)].into_iter().enumerate() {
            self.keys_ok[i] = unsafe { RegisterHotKey(self.hwnd, id, HOT_KEY_MODIFIERS(k.mods) | MOD_NOREPEAT, k.key).is_ok() };
        }
        if !self.keys_ok[1] {
            self.set_presenting(false);
        }
    }

    pub fn unbind_keys(&self) {
        unsafe {
            let _ = UnregisterHotKey(self.hwnd, KEY_TOGGLE);
            let _ = UnregisterHotKey(self.hwnd, KEY_PRESENT);
        }
    }

    // ---- tray ----

    fn tray_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() }
    }

    fn tray_icon(&mut self) -> NOTIFYICONDATAW {
        unsafe {
            let mut light = 0u32;
            let mut size = 4u32;
            let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("SystemUsesLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut _ as _), Some(&mut size));
            let px = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).max(16);
            if let Some(mut s) = Surface::new(px, px) {
                s.clear(px, px);
                art::draw_tray(&mut s.pixmap(), px as f32, if light != 0 { 0x1A1A1A } else { 0xFFFFFF }, self.enabled());
                let old = std::mem::replace(&mut self.icon, s.icon());
                if !old.is_invalid() {
                    let _ = DestroyIcon(old);
                }
            }
        }
        let mut d = self.tray_data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = MSG_TRAY;
        d.hIcon = self.icon;
        let tip = format!("TykTyk · {} ({})", if self.enabled() { tr("on", "включён") } else { tr("off", "выключен") }, key_name(self.cfg.toggle_key));
        put(&mut d.szTip, &tip);
        d
    }

    fn add_tray(&mut self) {
        let d = self.tray_icon();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
        }
    }

    pub fn refresh_tray(&mut self) {
        let d = self.tray_icon();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    pub fn notify(&self, title: &str, text: &str) {
        let mut d = self.tray_data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_NONE | NIIF_NOSOUND;
        put(&mut d.szInfoTitle, title);
        put(&mut d.szInfo, text);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    unsafe fn menu(&mut self) {
        let Ok(m) = CreatePopupMenu() else { return };
        let check = |b: bool| if b { MF_CHECKED } else { MF_UNCHECKED };
        let item = |id: usize, flags: MENU_ITEM_FLAGS, text: String| {
            let _ = AppendMenuW(m, MF_STRING | flags, id, &HSTRING::from(text));
        };
        let line = || {
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        };
        item(1, check(self.enabled()), format!("{}\t{}", tr("Tiny hand", "Рука вместо курсора"), key_name(self.cfg.toggle_key)));
        item(2, check(self.presenting()), format!("{}\t{}", tr("Presentation mode", "Режим презентации"), key_name(self.cfg.present_key)));
        item(3, check(!self.cfg.muted), tr("Tap sound", "Звук тапа").into());
        item(7, MF_STRING, tr("Draw on screen", "Рисовать на экране").into());
        line();
        item(4, MF_STRING, tr("Settings…", "Настройки…").into());
        match &self.update {
            UpdateState::Ready(v) => item(5, MF_STRING, format!("{} {v}", tr("Restart to update to", "Перезапустить и обновить до"))),
            UpdateState::Checking => item(5, MF_GRAYED, tr("Checking for updates…", "Проверяю обновления…").into()),
            _ => item(5, MF_STRING, tr("Check for updates", "Проверить обновления").into()),
        }
        line();
        item(6, MF_STRING, tr("Quit TykTyk", "Выйти из TykTyk").into());
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(self.hwnd); // lets the menu close on an outside click
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, 0, self.hwnd, None);
        let _ = DestroyMenu(m);
        match cmd.0 {
            1 => self.set_enabled(!self.enabled()),
            2 => self.set_presenting(!self.presenting()),
            3 => {
                self.cfg.muted = !self.cfg.muted;
                self.apply();
                settings::refresh();
            }
            7 => canvas::open(self.cfg.pen, self.cfg.thick, false),
            4 => settings::open(),
            5 => self.update_clicked(),
            6 => {
                let _ = DestroyWindow(self.hwnd);
            }
            _ => {}
        }
    }

    // ---- updates ----

    pub fn update_clicked(&mut self) {
        if matches!(self.update, UpdateState::Ready(_)) {
            self.restart();
        } else {
            self.check_updates(true);
        }
    }

    fn check_updates(&mut self, manual: bool) {
        if matches!(self.update, UpdateState::Checking | UpdateState::Ready(_)) {
            return;
        }
        self.manual_check = manual;
        self.update = UpdateState::Checking;
        settings::refresh();
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let outcome = Box::into_raw(Box::new(update::check()));
            unsafe {
                let _ = PostMessageW(HWND(hwnd as _), MSG_UPDATE, WPARAM(0), LPARAM(outcome as isize));
            }
        });
    }

    fn update_done(&mut self, outcome: update::Outcome) {
        self.update = match outcome {
            update::Outcome::UpToDate => UpdateState::UpToDate,
            update::Outcome::Failed => UpdateState::Failed,
            update::Outcome::Installed(v) => UpdateState::Ready(v),
        };
        settings::refresh();
        match &self.update {
            UpdateState::Ready(v) if self.enabled() || settings::is_open() => self.notify(
                &format!("TykTyk {v}"),
                tr("The update is ready. It applies when you turn the hand off, or from the tray menu.",
                   "Обновление готово. Применится, когда выключите руку, или сразу из меню в трее.")),
            UpdateState::UpToDate if self.manual_check && !settings::is_open() => self.notify("TykTyk", tr("You have the latest version.", "У вас последняя версия.")),
            UpdateState::Failed if self.manual_check && !settings::is_open() => self.notify("TykTyk", tr("Could not check for updates.", "Не удалось проверить обновления.")),
            _ => {}
        }
        self.maybe_restart();
    }

    /// Restarts into a staged update, but never under the user's hands.
    pub fn maybe_restart(&mut self) {
        if matches!(self.update, UpdateState::Ready(_)) && !self.enabled() && !settings::is_open() {
            self.restart();
        }
    }

    fn restart(&mut self) {
        let Ok(exe) = std::env::current_exe() else { return };
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--updated", "--tray"]);
        if self.enabled() {
            cmd.arg("--on");
        }
        if settings::is_open() {
            cmd.arg("--settings");
        }
        if cmd.spawn().is_ok() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn put(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    dst.fill(0);
    for (d, c) in dst[..n].iter_mut().zip(s.encode_utf16()) {
        *d = c;
    }
}

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("TykTyk"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            autostart_exe(&exe);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("TykTyk"));
        }
    }
}

/// Path that Windows starts at sign-in, if any.
pub fn autostart_target() -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("TykTyk"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) }.ok().ok()?;
    let s = String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]);
    s.split('"').nth(1).map(str::to_owned)
}

pub fn autostart_exe(exe: &std::path::Path) {
    let v = wide(&format!("\"{}\" --tray", exe.display()));
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("TykTyk"), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if APP.get().is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let a = app();
    match msg {
        MSG_TRAY => match lp.0 as u32 {
            WM_LBUTTONUP => a.set_enabled(!a.enabled()),
            WM_RBUTTONUP => a.menu(),
            _ => {}
        },
        WM_HOTKEY => match wp.0 as i32 {
            KEY_TOGGLE => a.set_enabled(!a.enabled()),
            KEY_PRESENT => a.set_presenting(!a.presenting()),
            _ => {}
        },
        MSG_SHOW => settings::open(),
        MSG_THICK => {
            a.cfg.thick = wp.0 as u32;
            a.apply();
            settings::refresh();
        }
        MSG_HINT => {
            a.cfg.hints = canvas::HINTS.load(std::sync::atomic::Ordering::SeqCst);
            a.cfg.save();
        }
        MSG_UPDATE => a.update_done(*Box::from_raw(lp.0 as *mut update::Outcome)),
        WM_TIMER => {
            if wp.0 == TIMER_FIRST_CHECK {
                let _ = KillTimer(hwnd, TIMER_FIRST_CHECK);
            }
            if a.cfg.auto_update {
                a.check_updates(false);
            }
        }
        WM_SETTINGCHANGE | WM_DPICHANGED => a.refresh_tray(),
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
        }
        WM_ENDSESSION if wp.0 != 0 => {
            let _ = DestroyWindow(hwnd);
        }
        WM_DESTROY => {
            settings::close();
            a.present = None;
            a.overlay = None;
            a.sound = None;
            let _ = Shell_NotifyIconW(NIM_DELETE, &a.tray_data());
            PostQuitMessage(0);
        }
        m if m == a.taskbar_created => a.add_tray(),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}
