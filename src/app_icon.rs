//! Only embedded RT_GROUP_ICON 1. Owned size-specific handles shared across UI roles.
use crate::graphics::wide;
use std::{ptr::null, rc::Rc};
use windows_sys::Win32::{
    Foundation::*,
    System::LibraryLoader::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
const ID: *const u16 = 1usize as *const u16;
pub const TRAY_PROPERTY: &str = "Porta.EmbeddedTrayIcon";
pub struct Icon {
    pub handle: HICON,
    pub size: i32,
}
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.handle);
        }
    }
}
impl Icon {
    unsafe fn load(size: i32) -> Result<Rc<Self>, String> {
        let handle = LoadImageW(GetModuleHandleW(null()), ID, IMAGE_ICON, size, size, 0) as HICON;
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Rc::new(Self { handle, size }))
    }
}
pub struct AppIcons {
    pub small: Rc<Icon>,
    pub large: Rc<Icon>,
    pub tray: Rc<Icon>,
}
impl AppIcons {
    pub unsafe fn new(dpi: u32, previous: Option<&Self>) -> Result<Self, String> {
        let tray_window = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        let tray_dpi = if tray_window.is_null() {
            GetDpiForSystem()
        } else {
            GetDpiForWindow(tray_window)
        }
        .max(96);
        let mut cache: Vec<Rc<Icon>> = previous
            .map(|p| vec![p.small.clone(), p.large.clone(), p.tray.clone()])
            .unwrap_or_default();
        let mut get = |size| -> Result<Rc<Icon>, String> {
            if let Some(icon) = cache.iter().find(|i| i.size == size) {
                return Ok(icon.clone());
            }
            let icon = Icon::load(size)?;
            cache.push(icon.clone());
            Ok(icon)
        };
        Ok(Self {
            small: get(GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16))?,
            large: get(GetSystemMetricsForDpi(SM_CXICON, dpi).max(32))?,
            tray: get(GetSystemMetricsForDpi(SM_CXSMICON, tray_dpi).max(16))?,
        })
    }
    pub unsafe fn attach(&self, manager: HWND) {
        SendMessageW(
            manager,
            WM_SETICON,
            ICON_SMALL as usize,
            self.small.handle as isize,
        );
        SendMessageW(
            manager,
            WM_SETICON,
            ICON_BIG as usize,
            self.large.handle as isize,
        );
        SetPropW(manager, wide(TRAY_PROPERTY).as_ptr(), self.tray.handle);
    }
}
// Class defaults are standard-size shared resources, valid until module unload.
// Unlike the owned handles above, LR_SHARED handles must not be destroyed.
pub unsafe fn class_icon(size: i32) -> HICON {
    LoadImageW(
        GetModuleHandleW(null()),
        ID,
        IMAGE_ICON,
        size,
        size,
        LR_SHARED,
    ) as HICON
}
