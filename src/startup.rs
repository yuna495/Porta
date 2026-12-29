//! Current-user Run registration. Never modifies StartupApproved or writes on launch.
use crate::graphics::wide;
use std::{
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::*, System::Registry::*};
pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "Porta";
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub kind: u32,
    pub bytes: Vec<u8>,
}
fn error(code: u32) -> String {
    format!(
        "{} (Win32 {code})",
        std::io::Error::from_raw_os_error(code as i32)
    )
}
fn open(path: &str, access: u32) -> Result<Option<Key>, String> {
    unsafe {
        let mut h = null_mut();
        let e = RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, access, &mut h);
        match e {
            ERROR_SUCCESS => Ok(Some(Key(h))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            _ => Err(error(e)),
        }
    }
}
pub fn read_at(path: &str) -> Result<Option<Value>, String> {
    if path.is_empty() || path.contains("\0") {
        return Err("Invalid registry path".into());
    }
    let Some(k) = open(path, KEY_QUERY_VALUE)? else {
        return Ok(None);
    };
    unsafe {
        let mut kind = 0;
        let mut size = 0;
        let e = RegQueryValueExW(
            k.0,
            wide(NAME).as_ptr(),
            null(),
            &mut kind,
            null_mut(),
            &mut size,
        );
        if e == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if e != ERROR_SUCCESS {
            return Err(error(e));
        }
        if size > 65536 {
            return Err("Registry value exceeds 64KiB".into());
        }
        let mut bytes = vec![0; size as usize];
        let e = RegQueryValueExW(
            k.0,
            wide(NAME).as_ptr(),
            null(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut size,
        );
        if e != ERROR_SUCCESS {
            return Err(error(e));
        }
        bytes.truncate(size as usize);
        Ok(Some(Value { kind, bytes }))
    }
}
pub fn write_at(path: &str, value: Option<&Value>) -> Result<(), String> {
    if path.is_empty() || path.contains("\0") {
        return Err("Invalid registry path".into());
    }
    unsafe {
        if let Some(value) = value {
            let mut h = null_mut();
            let e = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                null(),
                0,
                KEY_SET_VALUE,
                null(),
                &mut h,
                null_mut(),
            );
            if e != ERROR_SUCCESS {
                return Err(error(e));
            }
            let k = Key(h);
            let e = RegSetValueExW(
                k.0,
                wide(NAME).as_ptr(),
                0,
                value.kind,
                value.bytes.as_ptr(),
                value.bytes.len() as u32,
            );
            if e != ERROR_SUCCESS {
                return Err(error(e));
            }
        } else if let Some(k) = open(path, KEY_SET_VALUE)? {
            let e = RegDeleteValueW(k.0, wide(NAME).as_ptr());
            if e != ERROR_SUCCESS && e != ERROR_FILE_NOT_FOUND {
                return Err(error(e));
            }
        }
        Ok(())
    }
}
pub fn command(exe: &Path) -> Result<String, String> {
    let p = exe.to_str().ok_or("Executable path is not valid Unicode")?;
    if !exe.is_absolute() || p.contains(['"', '\0']) {
        return Err("Invalid executable path".into());
    }
    let command = format!("\"{p}\" --autostart");
    // The documented Run command-line limit includes arguments.
    if command.encode_utf16().count() > 260 {
        return Err("Run command exceeds 260 UTF-16 characters".into());
    }
    Ok(command)
}
fn value(command: &str) -> Value {
    Value {
        kind: REG_SZ,
        bytes: wide(command)
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect(),
    }
}
fn decode(v: &Value) -> Option<String> {
    if v.kind != REG_SZ || v.bytes.len() % 2 != 0 {
        return None;
    }
    let mut w: Vec<u16> = v
        .bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    if w.last() == Some(&0) {
        w.pop();
    }
    if w.contains(&0) {
        return None;
    }
    String::from_utf16(&w).ok()
}
#[derive(Debug, PartialEq, Eq)]
pub struct State {
    pub registered: bool,
    pub current: bool,
    pub blocked: bool,
    pub unknown_approval: bool,
}
fn approval(v: Option<&Value>) -> (bool, bool) {
    match v {
        None => (false, false),
        Some(v) if v.kind == REG_BINARY && v.bytes.len() >= 12 => {
            match u32::from_le_bytes(v.bytes[..4].try_into().unwrap()) {
                2 | 6 => (false, false),
                3 | 7 => (true, false),
                _ => (false, true),
            }
        }
        _ => (false, true),
    }
}
pub fn state() -> Result<State, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let expected = command(&exe)?;
    let run = read_at(RUN)?;
    let approved = read_at(APPROVED)?;
    let (blocked, unknown_approval) = approval(approved.as_ref());
    Ok(State {
        registered: run.is_some(),
        current: run
            .as_ref()
            .and_then(decode)
            .is_some_and(|s| s.eq_ignore_ascii_case(&expected)),
        blocked,
        unknown_approval,
    })
}
pub fn set(enabled: bool) -> Result<State, String> {
    let value = if enabled {
        Some(value(&command(
            &std::env::current_exe().map_err(|e| e.to_string())?,
        )?))
    } else {
        None
    };
    write_at(RUN, value.as_ref())?;
    state()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_command_and_approval() {
        assert_eq!(
            command(Path::new(r"D:\日本語 アプリ\Porta.exe")).unwrap(),
            "\"D:\\日本語 アプリ\\Porta.exe\" --autostart"
        );
        assert!(command(Path::new("relative.exe")).is_err());
        let s = "\"D:\\日本語 アプリ\\Porta.exe\" --autostart";
        assert_eq!(decode(&value(s)).as_deref(), Some(s));
        for (flag, expected) in [
            (2, (false, false)),
            (3, (true, false)),
            (6, (false, false)),
            (7, (true, false)),
            (255, (false, true)),
        ] {
            let mut bytes = vec![0; 12];
            bytes[0] = flag;
            assert_eq!(
                approval(Some(&Value {
                    kind: REG_BINARY,
                    bytes
                })),
                expected
            );
        }
    }
    #[test]
    fn registry_isolated_roundtrip() {
        let path = format!(r"Software\Porta.Validation.{}", std::process::id());
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                unsafe {
                    RegDeleteKeyW(HKEY_CURRENT_USER, wide(&self.0).as_ptr());
                }
            }
        }
        let _cleanup = Cleanup(path.clone());
        assert!(read_at(&path).unwrap().is_none());
        let original = value("test");
        write_at(&path, Some(&original)).unwrap();
        assert_eq!(read_at(&path).unwrap(), Some(original));
        let read_only = open(&path, KEY_QUERY_VALUE).unwrap().unwrap();
        let data = value("denied");
        assert_eq!(
            unsafe {
                RegSetValueExW(
                    read_only.0,
                    wide(NAME).as_ptr(),
                    0,
                    data.kind,
                    data.bytes.as_ptr(),
                    data.bytes.len() as u32,
                )
            },
            ERROR_ACCESS_DENIED
        );
        write_at(&path, None).unwrap();
        assert!(read_at(&path).unwrap().is_none());
        assert!(write_at("\0invalid", Some(&value("x"))).is_err());
    }
    #[test]
    #[ignore = "Temporarily exercises the actual current-user Porta Run value, restoring raw bytes"]
    fn actual_run_roundtrip_restores_original() {
        let original = read_at(RUN).unwrap();
        let approved = read_at(APPROVED).unwrap();
        struct Restore(Option<Value>);
        impl Drop for Restore {
            fn drop(&mut self) {
                if let Err(e) = write_at(RUN, self.0.as_ref()) {
                    eprintln!("RUN RESTORE FAILED: {e}");
                }
            }
        }
        let restore = Restore(original.clone());
        set(false).unwrap();
        assert!(!state().unwrap().registered);
        set(true).unwrap();
        assert!(state().unwrap().current);
        let expected = command(&std::env::current_exe().unwrap()).unwrap();
        assert_eq!(
            read_at(RUN).unwrap().as_ref().and_then(decode),
            Some(expected)
        );
        let old = value("\"D:\\古い 場所\\Porta.exe\" --autostart");
        write_at(RUN, Some(&old)).unwrap();
        let s = state().unwrap();
        assert!(s.registered && !s.current);
        set(true).unwrap();
        assert!(state().unwrap().current);
        write_at(RUN, None).unwrap();
        assert!(!state().unwrap().registered);
        assert_eq!(read_at(APPROVED).unwrap(), approved);
        drop(restore);
        assert_eq!(read_at(RUN).unwrap(), original);
    }
}
