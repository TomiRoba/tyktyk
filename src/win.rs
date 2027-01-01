//! Small Win32 helpers shared by every window.

use std::sync::OnceLock;
use crate::{art, gfx::Surface};
use windows::{core::*, Win32::{
    Foundation::*, Globalization::GetUserDefaultUILanguage, Graphics::{Dwm::*, Gdi::*}, System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, WindowsAndMessaging::*},
}};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

/// Picks the English or Russian text by the Windows display language.
/// TYKTYK_LANG=en|ru overrides it.
pub fn tr(en: &'static str, ru: &'static str) -> &'static str {
    static RU: OnceLock<bool> = OnceLock::new();
    let ru_ui = || match std::env::var("TYKTYK_LANG") {
        Ok(l) => l == "ru",
        // Belarusian, Kazakh and Russian users get the Russian text.
        Err(_) => matches!(unsafe { GetUserDefaultUILanguage() } & 0x3FF, 0x19 | 0x23 | 0x3F),
    };
    if *RU.get_or_init(ru_ui) { ru } else { en }
}

pub type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

pub fn register(class: PCWSTR, proc: WndProc, cursor: bool) {
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance(),
            lpszClassName: class,
            hCursor: if cursor { LoadCursorW(None, IDC_ARROW).unwrap_or_default() } else { HCURSOR::default() },
            ..Default::default()
        };
        RegisterClassW(&wc); // registering twice only fails harmlessly
    }
}

pub fn now() -> f64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// Opens a fixed-size yellow window, centred on the cursor's monitor.
/// Returns it hidden, with the factor from layout units to pixels.
pub fn open_panel(class: PCWSTR, title: PCWSTR, proc: WndProc, width: f32, height: f32) -> Option<(HWND, f32)> {
    unsafe {
        register(class, proc, true);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
        let work = info.rcWork;
        let mut frame = RECT::default();
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi);
        let (fw, fh) = (frame.right - frame.left, frame.bottom - frame.top);
        // Never taller than the screen, whatever the display scaling.
        let scale = (dpi as f32 / 96.0)
            .min((work.bottom - work.top - fh) as f32 / height)
            .min((work.right - work.left - fw) as f32 / width);
        let (w, h) = ((width * scale) as i32 + fw, (height * scale) as i32 + fh);
        let (x, y) = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, title, style, x, y, w, h, None, None, instance(), None).ok()?;
        plain_caption(hwnd);
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let px = GetSystemMetricsForDpi(metric, dpi);
            if let Some(mut s) = Surface::new(px, px) {
                s.clear(px, px);
                art::draw_app_icon(&mut s.pixmap(), px as f32);
                SendMessageW(hwnd, WM_SETICON, WPARAM(kind as usize), LPARAM(s.icon().0 as isize));
            }
        }
        Some((hwnd, scale))
    }
}

/// Empty title bar in the window's own colour. The title and icon stay for the taskbar and Alt+Tab.
unsafe fn plain_caption(hwnd: HWND) {
    let hide = WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON;
    let opts = WTA_OPTIONS { dwFlags: hide, dwMask: hide };
    let _ = SetWindowThemeAttribute(hwnd, WTA_NONCLIENT, &opts as *const _ as _, std::mem::size_of::<WTA_OPTIONS>() as u32);
    // Windows 11 only; Windows 10 keeps its standard bar.
    for (attr, c) in [(DWMWA_CAPTION_COLOR, art::SUN), (DWMWA_BORDER_COLOR, art::INK)] {
        let bgr = (c & 0xFF) << 16 | c & 0xFF00 | c >> 16;
        let _ = DwmSetWindowAttribute(hwnd, attr, &bgr as *const _ as _, 4);
    }
}
