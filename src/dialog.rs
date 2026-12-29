//! A small native modal, with application-owned translated action labels.
use crate::{
    graphics::{self as g, wide, Theme},
    i18n::{tr, Text},
    layout::px,
};
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::*,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
struct Data {
    theme: Theme,
    dpi: u32,
    text: String,
    confirm: bool,
    prompt: bool,
    result: Option<bool>,
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
    }
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Data;
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    match msg {
        WM_CREATE => {
            let d = &*p;
            let s = |n| px(n, d.dpi);
            let instance = GetModuleHandleW(null());
            let label = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide(&d.text).as_ptr(),
                WS_CHILD | WS_VISIBLE,
                s(20),
                s(22),
                s(440),
                s(if d.prompt { 48 } else { 112 }),
                hwnd,
                null_mut(),
                instance,
                null(),
            );
            SendMessageW(label, WM_SETFONT, d.theme.normal as usize, 0);
            if d.prompt {
                let edit = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    wide("EDIT").as_ptr(),
                    wide("").as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    s(20),
                    s(80),
                    s(440),
                    s(32),
                    hwnd,
                    3 as HMENU,
                    instance,
                    null(),
                );
                SendMessageW(edit, WM_SETFONT, d.theme.normal as usize, 0);
                SendMessageW(edit, EM_SETLIMITTEXT, 32767, 0);
            }
            for (id, title, x) in if d.prompt {
                vec![(1, tr(Text::Add), 250), (2, tr(Text::Cancel), 360)]
            } else if d.confirm {
                vec![(1, tr(Text::Delete), 250), (2, tr(Text::Cancel), 360)]
            } else {
                vec![(1, "OK", 360)]
            } {
                let h = CreateWindowExW(
                    0,
                    wide("BUTTON").as_ptr(),
                    wide(title).as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                    s(x),
                    s(146),
                    s(100),
                    s(34),
                    hwnd,
                    id as HMENU,
                    instance,
                    null(),
                );
                SendMessageW(h, WM_SETFONT, d.theme.normal as usize, 0);
            }
            return 0;
        }
        WM_COMMAND => {
            match w & 0xffff {
                1 => (*p).result = Some(true),
                2 => (*p).result = Some(false),
                _ => (),
            }
            return 0;
        }
        WM_CLOSE => {
            (*p).result = Some(false);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut r: RECT = zeroed();
            GetClientRect(hwnd, &mut r);
            g::fill(dc, r, g::BG);
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(w as HDC, g::TEXT);
            SetBkColor(w as HDC, g::INPUT);
            return (*p).theme.input as isize;
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(w as HDC, g::TEXT);
            SetBkColor(w as HDC, g::BG);
            return (*p).theme.bg as isize;
        }
        WM_DRAWITEM => {
            let i = &*(l as *const DRAWITEMSTRUCT);
            let d = &*p;
            g::fill(i.hDC, i.rcItem, g::BG);
            g::rounded(
                i.hDC,
                i.rcItem,
                g::SELECT,
                if i.itemState & ODS_FOCUS != 0 {
                    g::ACCENT
                } else {
                    g::BORDER
                },
                px(6, d.dpi),
            );
            let title = if i.CtlID == 2 {
                tr(Text::Cancel)
            } else if d.prompt {
                tr(Text::Add)
            } else if d.confirm {
                tr(Text::Delete)
            } else {
                "OK"
            };
            g::label(
                i.hDC,
                d.theme.normal,
                title,
                i.rcItem,
                g::TEXT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            return 1;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}
pub unsafe fn show(owner: HWND, text: &str, confirm: bool) -> bool {
    inner(owner, text, confirm, false).0
}
pub unsafe fn prompt_path(owner: HWND) -> Option<String> {
    let (ok, path) = inner(owner, tr(Text::PathPrompt), false, true);
    ok.then_some(path)
}
unsafe fn inner(owner: HWND, text: &str, confirm: bool, prompt: bool) -> (bool, String) {
    let dpi = if owner.is_null() {
        GetDpiForSystem()
    } else {
        GetDpiForWindow(owner)
    }
    .max(96);
    let class = wide("PortaDialog");
    let mut wc: WNDCLASSW = zeroed();
    wc.hInstance = GetModuleHandleW(null());
    wc.lpszClassName = class.as_ptr();
    wc.lpfnWndProc = Some(proc);
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    RegisterClassW(&wc);
    let mut data = Data {
        theme: Theme::new(dpi),
        dpi,
        text: text.into(),
        confirm,
        prompt,
        result: None,
    };
    let mut r: RECT = zeroed();
    if owner.is_null() {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as *mut _, 0);
    } else {
        GetWindowRect(owner, &mut r);
    }
    let (w, h) = (px(496, dpi), px(234, dpi));
    let hwnd = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        class.as_ptr(),
        wide("Porta").as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        r.left + (r.right - r.left - w) / 2,
        r.top + (r.bottom - r.top - h) / 2,
        w,
        h,
        owner,
        null_mut(),
        wc.hInstance,
        &mut data as *mut _ as *const _,
    );
    if hwnd.is_null() {
        return (false, String::new());
    }
    let dark: BOOL = 1;
    DwmSetWindowAttribute(
        hwnd,
        20,
        &dark as *const _ as *const _,
        size_of::<BOOL>() as u32,
    );
    if !owner.is_null() {
        EnableWindow(owner, 0);
    }
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(GetDlgItem(
        hwnd,
        if prompt {
            3
        } else if confirm {
            2
        } else {
            1
        },
    ));
    let mut m: MSG = zeroed();
    while data.result.is_none() {
        let result = GetMessageW(&mut m, null_mut(), 0, 0);
        if result <= 0 {
            if result == 0 {
                PostQuitMessage(m.wParam as i32)
            }
            break;
        }
        if m.message == WM_KEYDOWN && m.wParam == VK_ESCAPE as usize {
            data.result = Some(false);
            continue;
        }
        if m.message == WM_KEYDOWN && m.wParam == VK_RETURN as usize {
            data.result =
                Some(GetDlgCtrlID(GetFocus()) == 1 || (prompt && GetDlgCtrlID(GetFocus()) == 3));
            continue;
        }
        if IsDialogMessageW(hwnd, &m) == 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    let input = GetDlgItem(hwnd, 3);
    let n = GetWindowTextLengthW(input).max(0);
    let mut value = vec![0u16; n as usize + 1];
    GetWindowTextW(input, value.as_mut_ptr(), n + 1);
    let value = String::from_utf16_lossy(&value[..n as usize]);
    DestroyWindow(hwnd);
    if !owner.is_null() {
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
    }
    (data.result.unwrap_or(false), value)
}
