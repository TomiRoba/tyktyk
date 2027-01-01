//! Small Win32 helpers shared by every window.

use std::sync::OnceLock;
use windows::{core::*, Win32::{Foundation::*, Globalization::GetUserDefaultUILanguage, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

/// Picks the English or Russian text by the Windows display language.
pub fn tr(en: &'static str, ru: &'static str) -> &'static str {
    static RU: OnceLock<bool> = OnceLock::new();
    // Belarusian, Kazakh and Russian users get the Russian text.
    if *RU.get_or_init(|| matches!(unsafe { GetUserDefaultUILanguage() } & 0x3FF, 0x19 | 0x23 | 0x3F)) { ru } else { en }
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
