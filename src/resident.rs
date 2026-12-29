//! Session-local, per-user identity and finite duplicate-start handoff.
use crate::graphics::wide;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub struct Instance {
    _mutex: Handle,
    ready: Handle,
    pub identity: String,
    pub primary: bool,
}
fn identity() -> Result<String, String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let token = Handle(token);
        let mut size = 0;
        GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut size);
        let mut data = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(
            token.0,
            TokenUser,
            data.as_mut_ptr().cast(),
            size,
            &mut size,
        ) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let user = &*(data.as_ptr() as *const TOKEN_USER);
        let mut text = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(format!("Local\\Porta.495.7D192790.{sid}"))
    }
}
impl Instance {
    pub fn acquire() -> Result<Self, String> {
        unsafe {
            let identity = identity()?;
            let mutex = CreateMutexW(null(), 0, wide(&identity).as_ptr());
            if mutex.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let primary = GetLastError() != ERROR_ALREADY_EXISTS;
            let mutex = Handle(mutex);
            let ready = CreateEventW(null(), 1, 0, wide(&format!("{identity}.Ready")).as_ptr());
            if ready.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if primary {
                ResetEvent(ready);
            }
            Ok(Self {
                _mutex: mutex,
                ready: Handle(ready),
                identity,
                primary,
            })
        }
    }
    pub unsafe fn publish(&self, hwnd: HWND) {
        SetPropW(hwnd, wide(&self.identity).as_ptr(), 1usize as HANDLE);
        SetEvent(self.ready.0);
    }
    pub unsafe fn notify(&self, msg: u32) -> bool {
        if WaitForSingleObject(self.ready.0, 1500) != WAIT_OBJECT_0 {
            return false;
        }
        let mut after = null_mut();
        loop {
            let h = FindWindowExW(null_mut(), after, wide("PortaNative").as_ptr(), null());
            if h.is_null() {
                return false;
            }
            if !GetPropW(h, wide(&self.identity).as_ptr()).is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                AllowSetForegroundWindow(pid);
                return PostMessageW(h, msg, 0, 0) != 0;
            }
            after = h;
        }
    }
}
