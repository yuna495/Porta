//! Small RAII wrappers: no retained frame buffers, no paint-time icon extraction.
use std::{
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub const fn rgb(hex: u32) -> u32 {
    ((hex & 255) << 16) | (hex & 0xff00) | ((hex >> 16) & 255)
}
pub const BG: u32 = rgb(0x151619);
pub const PANEL: u32 = rgb(0x202227);
pub const INPUT: u32 = rgb(0x17181c);
pub const BORDER: u32 = rgb(0x373941);
pub const TEXT: u32 = rgb(0xe3e4e8);
pub const MUTED: u32 = rgb(0xa8aab2);
pub const SELECT: u32 = rgb(0x30343e);
pub const ACCENT: u32 = rgb(0xb5c7f4);
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub unsafe fn fill(dc: HDC, r: RECT, color: u32) {
    let b = CreateSolidBrush(color);
    FillRect(dc, &r, b);
    DeleteObject(b);
}
pub unsafe fn rounded(dc: HDC, r: RECT, color: u32, border: u32, radius: i32) {
    let b = CreateSolidBrush(color);
    let p = CreatePen(PS_SOLID, 1, border);
    let oldb = SelectObject(dc, b);
    let oldp = SelectObject(dc, p);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(dc, oldp);
    SelectObject(dc, oldb);
    DeleteObject(p);
    DeleteObject(b);
}
pub unsafe fn outline(dc: HDC, r: RECT, color: u32, radius: i32, width: i32) {
    let pen = CreatePen(PS_SOLID, width, color);
    let oldp = SelectObject(dc, pen);
    let oldb = SelectObject(dc, GetStockObject(NULL_BRUSH));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(dc, oldb);
    SelectObject(dc, oldp);
    DeleteObject(pen);
}
pub unsafe fn label(dc: HDC, font: HFONT, text: &str, r: RECT, color: u32, flags: u32) {
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    let mut r = r;
    if flags & DT_VCENTER != 0 && flags & DT_SINGLELINE == 0 {
        let mut measured = r;
        DrawTextW(
            dc,
            wide(text).as_ptr(),
            -1,
            &mut measured,
            (flags & !DT_VCENTER) | DT_CALCRECT | DT_NOPREFIX,
        );
        r.top += ((r.bottom - r.top) - (measured.bottom - measured.top)).max(0) / 2;
    }
    DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
    SelectObject(dc, old);
}
/// A top-down premultiplied BGRA surface. It is never selected into a retained DC.
pub struct Bitmap {
    pub handle: HBITMAP,
    pub width: i32,
    pub height: i32,
    bits: *const u8,
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                DeleteObject(self.handle);
            }
        }
    }
}
impl Bitmap {
    pub unsafe fn from_pixels(width: i32, height: i32, pixels: &[u8]) -> Option<Self> {
        if width <= 0 || height <= 0 || pixels.len() != width as usize * height as usize * 4 {
            return None;
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let handle = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if handle.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
        Some(Self {
            handle,
            width,
            height,
            bits: bits as *const u8,
        })
    }
    pub unsafe fn pixels(&self) -> &[u8] {
        std::slice::from_raw_parts(self.bits, self.width as usize * self.height as usize * 4)
    }
    pub unsafe fn draw(&self, dc: HDC, x: i32, y: i32) {
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return;
        }
        let old = SelectObject(mem, self.handle);
        GdiAlphaBlend(
            dc,
            x,
            y,
            self.width,
            self.height,
            mem,
            0,
            0,
            self.width,
            self.height,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            },
        );
        SelectObject(mem, old);
        DeleteDC(mem);
    }
}
/// Paint-scoped back buffer; drops DC, restores selected object, then deletes bitmap.
pub struct Frame {
    pub dc: HDC,
    target: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    width: i32,
    height: i32,
}
impl Frame {
    pub unsafe fn new(target: HDC, width: i32, height: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, width.max(1), height.max(1));
        if dc.is_null() || bitmap.is_null() {
            if !dc.is_null() {
                DeleteDC(dc);
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            return None;
        }
        let old = SelectObject(dc, bitmap);
        Some(Self {
            dc,
            target,
            bitmap,
            old,
            width,
            height,
        })
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            SetViewportOrgEx(self.dc, 0, 0, null_mut());
            BitBlt(
                self.target,
                0,
                0,
                self.width,
                self.height,
                self.dc,
                0,
                0,
                SRCCOPY,
            );
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
pub struct Theme {
    pub input: HBRUSH,
    pub panel: HBRUSH,
    pub bg: HBRUSH,
    pub normal: HFONT,
    pub small: HFONT,
    pub title: HFONT,
    pub heading: HFONT,
}
impl Theme {
    pub unsafe fn new(dpi: u32) -> Self {
        unsafe fn font(size: i32, weight: i32, dpi: u32) -> HFONT {
            CreateFontW(
                -crate::layout::px(size, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            )
        }
        Self {
            input: CreateSolidBrush(INPUT),
            panel: CreateSolidBrush(PANEL),
            bg: CreateSolidBrush(BG),
            normal: font(13, 400, dpi),
            small: font(12, 400, dpi),
            title: font(26, 600, dpi),
            heading: font(15, 600, dpi),
        }
    }
}
impl Drop for Theme {
    fn drop(&mut self) {
        unsafe {
            for h in [
                self.input,
                self.panel,
                self.bg,
                self.normal,
                self.small,
                self.title,
                self.heading,
            ] {
                if !h.is_null() {
                    DeleteObject(h);
                }
            }
        }
    }
}
