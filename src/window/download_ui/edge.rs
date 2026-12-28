//! One alpha-composited outline. The WebView occupies the rectangular interior.
//! Win32 regions alone cannot represent fractional coverage at rounded corners.
use crate::theme::{self, metrics::*, radius};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::{Error, Result, w},
};

pub(super) struct Edge {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    size: SIZE,
}
impl Drop for Edge {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.window)).as_bool() {
                let _ = DestroyWindow(self.window);
            }
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn pixel(x: i32, y: i32, scale: f32, p: &theme::Palette) -> u32 {
    let r = radius::PANEL * scale;
    let dx = (r - x as f32 - 0.5).max(0.);
    let dy = (r - y as f32 - 0.5).max(0.);
    let distance = r - dx.hypot(dy);
    let alpha = (distance + 0.5).clamp(0., 1.);
    let fill = (distance + 0.5 - DIVIDER * scale).clamp(0., 1.);
    let channel = |shift: u32| {
        let value = |color: u32| ((color >> shift) & 255) as f32;
        ((value(p.outline) * (alpha - fill) + value(p.surface) * fill).round() as u32) << shift
    };
    (((255. * alpha).round() as u32) << 24) | channel(16) | channel(8) | channel(0)
}

impl Edge {
    pub fn new(parent: HWND, dpi: u32, colors: &theme::Palette) -> Result<Self> {
        let rect = super::super::frame::client(parent);
        let size = SIZE {
            cx: rect.right,
            cy: rect.bottom,
        };
        let scale = dpi as f32 / BASE_DPI;
        let inset = (S * scale).round() as i32;
        if size.cx <= 2 * inset || size.cy <= 2 * inset {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut ptr = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut ptr, None, 0)?;
            // Top-down 32-bit DIB has exactly width*height tightly packed BGRA pixels.
            let data = std::slice::from_raw_parts_mut(
                ptr.cast::<u32>(),
                size.cx as usize * size.cy as usize,
            );
            data.fill(0);
            for y in 0..size.cy {
                let v = y.min(size.cy - 1 - y);
                let row = &mut data[(y * size.cx) as usize..][..size.cx as usize];
                let end = if v < inset { (size.cx + 1) / 2 } else { inset };
                for x in 0..end {
                    let color = pixel(x, v, scale, colors);
                    row[x as usize] = color;
                    row[(size.cx - 1 - x) as usize] = color;
                }
            }
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                let _ = DeleteObject(bitmap.into());
                return Err(Error::from_thread());
            }
            let previous = SelectObject(dc, bitmap.into());
            let mut edge = Self {
                window: HWND::default(),
                dc,
                bitmap,
                previous,
                size,
            };
            edge.window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                size.cx,
                size.cy,
                Some(parent),
                None,
                None,
                None,
            )?;
            let region = CreateRectRgn(inset, inset, size.cx - inset, size.cy - inset);
            if region.is_invalid() {
                return Err(Error::from_thread());
            }
            if SetWindowRgn(parent, Some(region), true) == 0 {
                let error = Error::from_thread();
                let _ = DeleteObject(region.into());
                return Err(error);
            }
            Ok(edge)
        }
    }
    pub fn show(&self, parent: HWND, opacity: f32) -> Result<()> {
        unsafe {
            let mut rect = RECT::default();
            GetWindowRect(parent, &mut rect)?;
            let dest = POINT {
                x: rect.left,
                y: rect.top,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (255. * opacity).round() as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&dest),
                Some(&self.size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            if !IsWindowVisible(self.window).as_bool() {
                let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    }
}

#[test]
fn smooth_premultiplied_corners_at_each_dpi() {
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let p = &theme::VEYRA;
        assert_eq!(pixel(0, 0, scale, p), 0);
        let mut partial = 0;
        for y in 0..24 {
            for x in 0..24 {
                let c = pixel(x, y, scale, p);
                let a = c >> 24;
                if a > 0 && a < 255 {
                    partial += 1;
                }
                for shift in [0, 8, 16] {
                    assert!((c >> shift) & 255 <= a);
                }
            }
        }
        assert!(partial > 5);
        assert_eq!(
            pixel((S * scale) as i32, (S * scale) as i32, scale, p),
            0xff000000 | p.surface
        );
    }
}
