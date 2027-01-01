//! Presentation mode: clicks only tap the pointer, the apps underneath never see them.
//! This is the only feature that needs a global mouse hook, so the hook exists only while it is on.

use crate::overlay::{MSG_DRAW, MSG_TAP};
use std::{sync::{atomic::{AtomicU32, Ordering::Relaxed}, mpsc::channel}, thread::JoinHandle};
use windows::Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*};

static OVERLAY: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicU32 = AtomicU32::new(0);

pub struct Presentation {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Presentation {
    pub fn start(overlay_thread: u32) -> Option<Presentation> {
        OVERLAY.store(overlay_thread, Relaxed);
        HELD.store(0, Relaxed);
        let (tx, rx) = channel();
        // Own thread: every mouse event waits for the hook, so it must never wait for a frame.
        let join = std::thread::Builder::new().name("hook".into()).stack_size(128 * 1024).spawn(move || unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(proc), crate::win::instance(), 0);
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // creates the queue
            let _ = tx.send(hook.is_ok().then(|| GetCurrentThreadId()));
            if let Ok(hook) = hook {
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                let _ = UnhookWindowsHookEx(hook);
            }
        }).ok()?;
        let thread = rx.recv().ok()??;
        Some(Presentation { thread, join: Some(join) })
    }
}

impl Drop for Presentation {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        self.join.take().map(|j| j.join());
    }
}

unsafe fn over_own_window(p: POINT) -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(WindowFromPoint(p), Some(&mut pid));
    pid == GetCurrentProcessId()
}

unsafe extern "system" fn proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let msg = wp.0 as u32;
    if code == HC_ACTION as i32 && msg != WM_MOUSEMOVE {
        let info = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let (bit, down) = match msg {
            WM_LBUTTONDOWN => (1, true),
            WM_LBUTTONUP => (1, false),
            WM_RBUTTONDOWN => (2, true),
            WM_RBUTTONUP => (2, false),
            WM_MBUTTONDOWN => (4, true),
            WM_MBUTTONUP => (4, false),
            WM_XBUTTONDOWN => (8, true),
            WM_XBUTTONUP => (8, false),
            _ => (0, false), // wheels
        };
        let swallow = if bit != 0 && !down {
            // Release only what we swallowed: a drag started earlier still ends properly.
            HELD.fetch_and(!bit, Relaxed) & bit != 0
        } else {
            !over_own_window(info.pt)
        };
        if swallow {
            if down {
                let draw = HELD.fetch_or(bit, Relaxed) & 2 != 0 && bit == 1; // right held, left joined
                let _ = PostThreadMessageW(OVERLAY.load(Relaxed), if draw { MSG_DRAW } else { MSG_TAP }, WPARAM(0), LPARAM(0));
            }
            return LRESULT(1);
        }
        if down {
            let _ = PostThreadMessageW(OVERLAY.load(Relaxed), MSG_TAP, WPARAM(0), LPARAM(0));
        }
    }
    CallNextHookEx(None, code, wp, lp)
}
