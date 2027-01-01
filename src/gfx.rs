//! A BGRA bitmap that both tiny-skia and GDI can draw into.

use tiny_skia::PixmapMut;
use windows::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*}};

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Option<Surface> {
        let (w, h) = (w.max(1), h.max(1));
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap);
            Some(Surface { dc, bitmap, old, bits: bits as *mut u8, w, h })
        }
    }

    /// Reallocates only when the picture outgrows the current bitmap.
    pub fn ensure(slot: &mut Option<Surface>, w: i32, h: i32) -> Option<&mut Surface> {
        let fits = slot.as_ref().is_some_and(|s| s.w >= w && s.h >= h);
        if !fits {
            let (ow, oh) = slot.as_ref().map_or((0, 0), |s| (s.w, s.h));
            *slot = None;
            *slot = Surface::new((w.max(ow) + 63) & !63, (h.max(oh) + 63) & !63);
        }
        slot.as_mut()
    }

    pub fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    pub fn pixmap(&mut self) -> PixmapMut<'_> {
        let (w, h) = (self.w as u32, self.h as u32);
        PixmapMut::from_bytes(self.pixels(), w, h).unwrap()
    }

    pub fn clear(&mut self, w: i32, h: i32) {
        let stride = self.w as usize * 4;
        for row in self.pixels().chunks_exact_mut(stride).take(h as usize) {
            row[..w as usize * 4].fill(0);
        }
    }

    /// Puts the top-left w×h part on screen as a per-pixel-alpha window.
    pub fn present(&self, hwnd: HWND, x: i32, y: i32, w: i32, h: i32, alpha: f32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd, None, Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }),
                self.dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA,
            );
        }
    }

    /// One line of interface text; `rect` is x, y, w, h before scaling.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&self, scale: f32, rect: (f32, f32, f32, f32), text: &str, size: f32, weight: i32, color: u32, align: Align) {
        let px = |v: f32| (v * scale).round() as i32;
        let (x, y, w, h) = rect;
        let mut rc = RECT { left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) };
        let align = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        let mut s: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32, CLEARTYPE_QUALITY.0 as u32, 0, w!("Segoe UI"));
            let old = SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, COLORREF((color & 0xFF) << 16 | color & 0xFF00 | color >> 16));
            DrawTextW(self.dc, &mut s, &mut rc, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(self.dc, old);
            let _ = DeleteObject(font);
        }
    }

    pub fn icon(&self) -> HICON {
        self.make_icon(None)
    }

    /// The whole bitmap as a mouse cursor whose active point is `hot`.
    pub fn cursor(&self, hot: (i32, i32)) -> HCURSOR {
        HCURSOR(self.make_icon(Some(hot)).0)
    }

    fn make_icon(&self, hot: Option<(i32, i32)>) -> HICON {
        let (x, y) = hot.unwrap_or_default();
        unsafe {
            let mask = CreateBitmap(self.w, self.h, 1, 1, None);
            let info = ICONINFO { fIcon: hot.is_none().into(), xHotspot: x as u32, yHotspot: y as u32, hbmMask: mask, hbmColor: self.bitmap };
            let icon = CreateIconIndirect(&info).unwrap_or_default();
            let _ = DeleteObject(mask);
            icon
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}
