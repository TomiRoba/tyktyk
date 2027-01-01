//! The pointer over the Start menu. No ordinary window can rise above it, but the mouse cursor
//! can, so there the hand becomes the system cursor itself.

use crate::{art, gfx::Surface, motion::Pose, win::now};
use windows::{core::*, Win32::{System::DataExchange::*, UI::WindowsAndMessaging::*}};

/// Lives as long as the changed cursors would: if we get killed, the next start sees it and cleans up.
const MARK: PCWSTR = w!("TykTyk.BorrowedCursor");
const CURSORS: [SYSTEM_CURSOR_ID; 3] = [OCR_NORMAL, OCR_IBEAM, OCR_HAND];
/// Seconds between two pictures; each one passes through the whole system.
const PACE: f64 = 0.03;

#[derive(Default)]
pub struct Glove {
    worn: bool,
    shown: Option<(f32, Pose)>,
    at: f64,
}

impl Glove {
    /// Undoes what a killed copy left behind.
    pub unsafe fn recover() {
        if GlobalFindAtomW(MARK) != 0 {
            restore();
        }
    }

    /// Size, colour or style changed: draw again next time.
    pub fn stale(&mut self) {
        self.shown = None;
    }

    /// `limit`: the longest side worth drawing, in pixels. Returns true when the picture is
    /// behind and wants another call soon.
    pub unsafe fn wear(&mut self, style: usize, color: u32, unit: f32, limit: i32, tilt: f32, pose: Pose) -> bool {
        // Steps are coarser than in our own window.
        let tilt = (tilt * 90.0).round() / 90.0;
        if self.shown == Some((tilt, pose)) {
            return false;
        }
        let t = now();
        if self.shown.is_some() && t - self.at < PACE {
            return true;
        }
        self.at = t;
        let (l, t, r, b) = art::extent(art::placement((0.0, 0.0), unit, tilt, pose), pose);
        let (x, y) = ((l.floor() as i32 - 1).max(-limit), (t.floor() as i32 - 1).max(-limit));
        let (w, h) = ((r.ceil() as i32 + 1).min(limit) - x, (b.ceil() as i32 + 1).min(limit) - y);
        let Some(mut s) = Surface::new(w, h) else { return false };
        s.clear(w, h);
        art::draw_pointer(&mut s.pixmap(), style, color, art::placement((-x as f32, -y as f32), unit, tilt, pose), pose);
        if !self.worn {
            GlobalAddAtomW(MARK);
            self.worn = true;
        }
        for id in CURSORS {
            let c = s.cursor((-x, -y));
            // On success the system owns the cursor.
            if !c.is_invalid() && SetSystemCursor(c, id).is_err() {
                let _ = DestroyCursor(c);
            }
        }
        self.shown = Some((tilt, pose));
        false
    }

    pub unsafe fn take_off(&mut self) {
        if self.worn {
            self.worn = false;
            self.shown = None;
            restore();
        }
    }
}

/// Reloads the user's own cursor scheme.
unsafe fn restore() {
    let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    loop {
        let mark = GlobalFindAtomW(MARK);
        if mark == 0 {
            return;
        }
        GlobalDeleteAtom(mark);
    }
}
