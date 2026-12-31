//! Backing bitmap and per-pixel alpha compositing.
use super::*;
pub(super) struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub(super) data: *mut u8,
    pub(super) w: i32,
    pub(super) h: i32,
}
impl Surface {
    pub(super) unsafe fn create(w: i32, h: i32) -> Option<Self> {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut bytes: *mut c_void = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bytes, null_mut(), 0);
        if bmp.is_null() || bytes.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp);
        Some(Self {
            dc,
            bmp,
            old,
            data: bytes.cast(),
            w,
            h,
        })
    }
    pub(super) unsafe fn blit(&mut self, window: HWND, pixels: &Pixmap, target: Rect) -> bool {
        let buf = std::slice::from_raw_parts_mut(self.data, pixels.data().len());
        for (to, &[r, g, b, a]) in buf
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(pixels.data().as_chunks::<4>().0)
        {
            *to = [b, g, r, a]
        }
        let src = POINT { x: 0, y: 0 };
        let dst = POINT {
            x: target.x as i32,
            y: target.y as i32,
        };
        let size = SIZE {
            cx: self.w,
            cy: self.h,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            window,
            null_mut(),
            &dst,
            &size,
            self.dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
