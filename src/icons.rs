//! Native-resolution extraction followed by one-time alpha-aware area resampling.
use crate::{
    config::Entry,
    graphics::{wide, Bitmap},
};
use std::{
    mem::{size_of, zeroed},
    ptr::null_mut,
    rc::Rc,
};
use windows::Win32::UI::{
    Controls::IImageList,
    Shell::{SHGetImageList, SHIL_JUMBO},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
#[derive(Clone, Debug)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}
impl Pixels {
    pub fn fit(&self, size: usize) -> Self {
        let scale = (size as f64 / self.width as f64)
            .min(size as f64 / self.height as f64)
            .min(1.0);
        let w = (self.width as f64 * scale).round().max(1.0) as usize;
        let h = (self.height as f64 * scale).round().max(1.0) as usize;
        if w == self.width && h == self.height {
            return self.clone();
        }
        let mut out = vec![0u8; w * h * 4];
        // Exact area weights, on premultiplied channels: transparent pixels cannot add dark fringes.
        for y in 0..h {
            let top = y as f64 * self.height as f64 / h as f64;
            let bottom = (y + 1) as f64 * self.height as f64 / h as f64;
            for x in 0..w {
                let left = x as f64 * self.width as f64 / w as f64;
                let right = (x + 1) as f64 * self.width as f64 / w as f64;
                let mut sum = [0f64; 4];
                let area = (right - left) * (bottom - top);
                for sy in top.floor() as usize..(bottom.ceil() as usize).min(self.height) {
                    let wy = (bottom.min(sy as f64 + 1.0) - top.max(sy as f64)).max(0.0);
                    for sx in left.floor() as usize..(right.ceil() as usize).min(self.width) {
                        let weight =
                            wy * (right.min(sx as f64 + 1.0) - left.max(sx as f64)).max(0.0);
                        let i = (sy * self.width + sx) * 4;
                        for (c, v) in sum.iter_mut().enumerate() {
                            *v += self.bytes[i + c] as f64 * weight;
                        }
                    }
                }
                for (c, v) in sum.iter().enumerate() {
                    out[(y * w + x) * 4 + c] = (v / area).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Self {
            width: w,
            height: h,
            bytes: out,
        }
    }
    pub unsafe fn bitmap(&self) -> Option<Rc<Bitmap>> {
        Bitmap::from_pixels(self.width as i32, self.height as i32, &self.bytes).map(Rc::new)
    }
    fn trim_jumbo_fallback(self) -> Self {
        if self.width < 128 {
            return self;
        }
        let (mut left, mut top, mut right, mut bottom) = (self.width, self.height, 0, 0);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.bytes[(y * self.width + x) * 4 + 3] > 0 {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        if right <= left || bottom <= top || right - left > 64 || bottom - top > 64 {
            return self;
        }
        // Jumbo lists can contain an unscaled 16/32/48px icon on a transparent 256px canvas.
        let side = (right - left).max(bottom - top);
        let mut bytes = vec![0; side * side * 4];
        for y in top..bottom {
            for x in left..right {
                let dst = ((y - top + (side - (bottom - top)) / 2) * side + x - left
                    + (side - (right - left)) / 2)
                    * 4;
                let src = (y * self.width + x) * 4;
                bytes[dst..dst + 4].copy_from_slice(&self.bytes[src..src + 4]);
            }
        }
        Self {
            width: side,
            height: side,
            bytes,
        }
    }
}
struct OwnedIcon(HICON);
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}
struct Module(HMODULE);
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
fn sizes(data: &[u8], stride: usize) -> Vec<i32> {
    if data.len() < 6 || data[2..4] != [1, 0] {
        return vec![];
    }
    let n = u16::from_le_bytes([data[4], data[5]]) as usize;
    if n > 512 || data.len() < 6 + n * stride {
        return vec![];
    }
    (0..n)
        .map(|i| {
            let o = 6 + i * stride;
            let w = if data[o] == 0 { 256 } else { data[o] as i32 };
            let h = if data[o + 1] == 0 {
                256
            } else {
                data[o + 1] as i32
            };
            w.max(h)
        })
        .collect()
}
unsafe extern "system" fn enum_group(
    _: HMODULE,
    _: *const u16,
    name: *const u16,
    data: isize,
) -> BOOL {
    let names = &mut *(data as *mut Vec<Vec<u16>>);
    if name as usize <= 65535 {
        names.push(vec![name as usize as u16]);
    } else {
        let mut n = 0;
        while *name.add(n) != 0 && n < 32768 {
            n += 1
        }
        let mut v = std::slice::from_raw_parts(name, n).to_vec();
        v.push(0);
        names.push(v);
    }
    1
}
unsafe fn natural_sizes(path: &str, index: i32) -> Vec<i32> {
    let extension = std::path::Path::new(path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if extension == "ico" {
        use std::io::Read;
        let Ok(f) = std::fs::File::open(path) else {
            return vec![];
        };
        let mut bytes = vec![];
        if f.take(6 + 16 * 512).read_to_end(&mut bytes).is_ok() {
            return sizes(&bytes, 16);
        }
        return vec![];
    }
    if extension != "exe" && extension != "dll" {
        return vec![];
    }
    let m = Module(LoadLibraryExW(
        wide(path).as_ptr(),
        null_mut(),
        LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
    ));
    if m.0.is_null() {
        return vec![];
    }
    let mut names: Vec<Vec<u16>> = vec![];
    let resource_name = if index < 0 {
        (-(index as i64)) as usize as *const u16
    } else {
        EnumResourceNamesW(
            m.0,
            RT_GROUP_ICON,
            Some(enum_group),
            &mut names as *mut _ as isize,
        );
        let Some(name) = names.get(index as usize) else {
            return vec![];
        };
        if name.len() == 1 {
            name[0] as usize as *const u16
        } else {
            name.as_ptr()
        }
    };
    let resource = FindResourceW(m.0, resource_name, RT_GROUP_ICON);
    if resource.is_null() {
        return vec![];
    }
    let len = SizeofResource(m.0, resource) as usize;
    let loaded = LoadResource(m.0, resource);
    let ptr = LockResource(loaded);
    if ptr.is_null() || len > 1024 * 1024 {
        return vec![];
    }
    sizes(std::slice::from_raw_parts(ptr as *const u8, len), 14)
}
fn expand(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let part = &rest[start + 1..];
        if let Some(end) = part.find('%') {
            if let Some(value) = std::env::var_os(&part[..end]) {
                out.push_str(&value.to_string_lossy());
            } else {
                out.push('%');
                out.push_str(&part[..=end]);
            }
            rest = &part[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}
unsafe fn extract(path: &str, index: i32, wanted: i32) -> Option<OwnedIcon> {
    if index < -65535 {
        return None;
    }
    let path = expand(path);
    let sizes = natural_sizes(&path, index);
    let native = sizes
        .iter()
        .copied()
        .filter(|&s| s >= wanted)
        .min()
        .or_else(|| sizes.iter().copied().max())
        .unwrap_or(32);
    let mut icon = null_mut();
    let n = PrivateExtractIconsW(
        wide(&path).as_ptr(),
        index,
        native,
        native,
        &mut icon,
        null_mut(),
        1,
        0,
    );
    if n == 1 && !icon.is_null() {
        Some(OwnedIcon(icon))
    } else {
        if !icon.is_null() {
            DestroyIcon(icon);
        }
        None
    }
}
unsafe fn shell_icon(path: &str, wanted: i32) -> Option<OwnedIcon> {
    // Resolve folders, .url files and per-instance Shell icons to their actual
    // resource first. This avoids a low-resolution entry in a legacy image list.
    let mut location: SHFILEINFOW = zeroed();
    if SHGetFileInfoW(
        wide(path).as_ptr(),
        0,
        &mut location,
        size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICONLOCATION,
    ) != 0
    {
        let n = location
            .szDisplayName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(location.szDisplayName.len());
        let resource = String::from_utf16_lossy(&location.szDisplayName[..n]);
        if !resource.is_empty() {
            if let Some(icon) = extract(&resource, location.iIcon, wanted) {
                return Some(icon);
            }
        }
    }
    let mut info: SHFILEINFOW = zeroed();
    if SHGetFileInfoW(
        wide(path).as_ptr(),
        0,
        &mut info,
        size_of::<SHFILEINFOW>() as u32,
        SHGFI_SYSICONINDEX,
    ) == 0
    {
        return None;
    }
    if let Ok(list) = SHGetImageList::<IImageList>(SHIL_JUMBO as i32) {
        if let Ok(icon) = list.GetIcon(info.iIcon, 1) {
            return Some(OwnedIcon(icon.0));
        }
    }
    if SHGetFileInfoW(
        wide(path).as_ptr(),
        0,
        &mut info,
        size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON,
    ) != 0
        && !info.hIcon.is_null()
    {
        Some(OwnedIcon(info.hIcon))
    } else {
        None
    }
}
unsafe fn raster(icon: HICON) -> Option<Pixels> {
    let mut ii: ICONINFO = zeroed();
    if GetIconInfo(icon, &mut ii) == 0 {
        return None;
    }
    let mut bm: BITMAP = zeroed();
    let source = if ii.hbmColor.is_null() {
        ii.hbmMask
    } else {
        ii.hbmColor
    };
    GetObjectW(
        source,
        size_of::<BITMAP>() as i32,
        &mut bm as *mut _ as *mut _,
    );
    let w = bm.bmWidth.clamp(1, 1024) as usize;
    let h = (if ii.hbmColor.is_null() {
        bm.bmHeight / 2
    } else {
        bm.bmHeight
    })
    .clamp(1, 1024) as usize;
    if !ii.hbmColor.is_null() {
        DeleteObject(ii.hbmColor);
    }
    if !ii.hbmMask.is_null() {
        DeleteObject(ii.hbmMask);
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w as i32;
    info.bmiHeader.biHeight = -(h as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return None;
    }
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        DeleteDC(dc);
        return None;
    }
    let old = SelectObject(dc, bitmap);
    let len = w * h * 4;
    std::ptr::write_bytes(bits, 0, len);
    DrawIconEx(dc, 0, 0, icon, w as i32, h as i32, 0, null_mut(), DI_NORMAL);
    GdiFlush();
    let mut bytes = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
    if !bytes.chunks_exact(4).any(|p| p[3] != 0) {
        std::ptr::write_bytes(bits, 255, len);
        DrawIconEx(dc, 0, 0, icon, w as i32, h as i32, 0, null_mut(), DI_NORMAL);
        GdiFlush();
        let white = std::slice::from_raw_parts(bits as *const u8, len);
        for (p, q) in bytes.chunks_exact_mut(4).zip(white.chunks_exact(4)) {
            let delta = (q[0] as i32 - p[0] as i32)
                .max(q[1] as i32 - p[1] as i32)
                .max(q[2] as i32 - p[2] as i32)
                .clamp(0, 255);
            p[3] = (255 - delta) as u8;
            for c in 0..3 {
                p[c] = p[c].min(p[3]);
            }
        }
    } else {
        for p in bytes.chunks_exact_mut(4) {
            for c in 0..3 {
                p[c] = p[c].min(p[3]);
            }
        }
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    Some(Pixels {
        width: w,
        height: h,
        bytes,
    })
}
pub unsafe fn load(entry: &Entry, wanted: i32) -> Option<Pixels> {
    let mut paths = vec![];
    if !entry.icon_path.is_empty() {
        paths.push((entry.icon_path.as_str(), entry.icon_index));
    }
    if !entry.source_path.is_empty() {
        paths.push((&entry.source_path, 0));
    }
    paths.push((&entry.target, 0));
    for (path, index) in paths {
        if !std::path::Path::new(&expand(path)).exists() {
            continue;
        }
        if let Some(icon) = extract(path, index, wanted) {
            if let Some(pixels) = raster(icon.0) {
                return Some(pixels.fit(wanted as usize));
            }
        }
        if let Some(icon) = shell_icon(&expand(path), wanted) {
            if let Some(pixels) = raster(icon.0) {
                return Some(pixels.trim_jumbo_fallback().fit(wanted as usize));
            }
        }
    }
    let icon = LoadIconW(null_mut(), IDI_APPLICATION);
    raster(icon).map(|p| p.fit(wanted as usize))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_low_resolution_is_not_enlarged_and_handles_are_released() {
        unsafe {
            let folder = std::env::current_dir().unwrap().join(".verification/v011");
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join("native-16px.ico");
            let mut bytes = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
            bytes.extend_from_slice(&(40u32 + 16 * 16 * 4 + 16 * 4).to_le_bytes());
            bytes.extend_from_slice(&22u32.to_le_bytes());
            let mut header = [0u8; 40];
            header[..4].copy_from_slice(&40u32.to_le_bytes());
            header[4..8].copy_from_slice(&16i32.to_le_bytes());
            header[8..12].copy_from_slice(&32i32.to_le_bytes());
            header[12..14].copy_from_slice(&1u16.to_le_bytes());
            header[14..16].copy_from_slice(&32u16.to_le_bytes());
            bytes.extend_from_slice(&header);
            for _ in 0..256 {
                bytes.extend_from_slice(&[80, 120, 200, 255]);
            }
            bytes.extend_from_slice(&[0u8; 64]);
            std::fs::write(&path, bytes).unwrap();
            let e = Entry {
                target: path.to_string_lossy().into(),
                ..Default::default()
            };
            let image = load(&e, 64).unwrap();
            assert_eq!((image.width, image.height), (16, 16));
            let missing_link = Entry {
                target: e.target.clone(),
                icon_path: folder.join("removed.lnk").to_string_lossy().into(),
                source_path: folder.join("removed.lnk").to_string_lossy().into(),
                ..Default::default()
            };
            assert_eq!(load(&missing_link, 64).unwrap().width, 16);
            assert!(extract(&e.target, i32::MIN, 64).is_none());
            drop(image.bitmap().unwrap());
            let before = crate::metrics::current("before").gdi_objects;
            for _ in 0..50 {
                let p = load(&e, 64).unwrap();
                drop(p.bitmap().unwrap());
            }
            let after = crate::metrics::current("after").gdi_objects;
            assert!(after <= before + 1, "GDI handles: {before} -> {after}");
        }
    }
    #[test]
    fn alpha_downsample_and_no_upscale() {
        let p = Pixels {
            width: 2,
            height: 2,
            bytes: vec![0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        };
        let q = p.fit(1);
        assert_eq!(q.bytes, vec![0, 0, 64, 64]);
        assert_eq!(p.fit(48).width, 2);
    }
    #[test]
    fn preserves_aspect() {
        let p = Pixels {
            width: 80,
            height: 40,
            bytes: vec![255; 80 * 40 * 4],
        };
        let q = p.fit(32);
        assert_eq!((q.width, q.height), (32, 16));
    }
    #[test]
    fn parses_icon_sizes() {
        let mut d = vec![0; 6 + 3 * 14];
        d[2] = 1;
        d[4] = 3;
        d[6] = 16;
        d[7] = 16;
        d[20] = 32;
        d[21] = 32;
        assert_eq!(sizes(&d, 14), vec![16, 32, 256]);
        assert!(sizes(&d[..12], 14).is_empty());
    }
}
