use crate::{
    config::{self, Config, Entry},
    graphics::{self as g, wide, Bitmap, Frame, Theme},
    icons,
    layout::{px, Grid},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        Storage::FileSystem::WIN32_FIND_DATAW,
        System::Com::*,
        UI::Shell::{IShellLinkW, ShellLink},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::*, Threading::*},
    UI::{
        Controls::Dialogs::*, Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};
const TRAY: u32 = WM_APP + 1;
const SHOW_MANAGER: u32 = WM_APP + 2;
const CAPTURE: u32 = WM_APP + 3;
const CANCEL_CAPTURE: u32 = WM_APP + 4;
const MOUSE_LEAVE: u32 = 0x02a3;
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};static VIEW:RefCell<View>=RefCell::new(View::default());}
#[derive(Clone, Copy)]
struct HookCapture {
    host: HWND,
    modifiers: u32,
}
thread_local! {static HOOK_CAPTURE:Cell<Option<HookCapture>>=const{Cell::new(None)};}
#[derive(Default)]
struct View {
    theme: Option<Theme>,
    names: Vec<String>,
    list_icons: Vec<Option<Rc<Bitmap>>>,
    popup_icons: Vec<Option<Rc<Bitmap>>>,
    preview: Option<Rc<Bitmap>>,
    selected: Option<usize>,
    grid: Grid,
    page: usize,
    hover: Option<usize>,
    dpi: u32,
    advanced: bool,
    status: String,
    capturing: bool,
    input_frames: Vec<RECT>,
    opacity: u8,
    popup_dpi: u32,
    scroll: i32,
}
struct App {
    config: Config,
    path: PathBuf,
    manager: HWND,
    popup: HWND,
    tooltip: HWND,
    controls: BTreeMap<usize, HWND>,
    icons: Vec<Option<Rc<Bitmap>>>,
    cache_size: i32,
    cache_dirty: bool,
    grid: Grid,
    page: usize,
    hover: Option<usize>,
    selected: Option<usize>,
    writable: bool,
    taskbar: u32,
    tip_text: Vec<u16>,
    dpi: u32,
    advanced: bool,
    hotkey_id: i32,
    hotkey_registered: bool,
    capturing: bool,
    test_dpi: Option<u32>,
    scroll: i32,
    hook: HHOOK,
}
unsafe fn message(owner: HWND, s: &str) {
    MessageBoxW(
        owner,
        wide(s).as_ptr(),
        wide("Porta").as_ptr(),
        MB_OK | MB_ICONINFORMATION,
    );
}
unsafe fn text(h: HWND) -> String {
    let n = GetWindowTextLengthW(h).max(0);
    let mut b = vec![0; n as usize + 1];
    GetWindowTextW(h, b.as_mut_ptr(), n + 1);
    String::from_utf16_lossy(&b[..n as usize])
}
fn handle(a: &App, id: usize) -> HWND {
    a.controls.get(&id).copied().unwrap_or(null_mut())
}
unsafe fn status(a: &App, s: &str) {
    VIEW.with(|v| v.borrow_mut().status = s.into());
    InvalidateRect(a.manager, null(), 0);
}
unsafe fn persist(a: &App) {
    if !a.writable {
        status(
            a,
            "設定ファイルを保護しています。修復してから再起動してください。",
        );
        return;
    }
    match config::save(&a.path, &a.config) {
        Ok(()) => status(a, "保存しました。"),
        Err(e) => status(a, &format!("保存できません: {e}")),
    }
}
unsafe fn tray(hwnd: HWND, action: u32) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    let tip = wide("Porta — 左クリックで管理");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(action, &n) != 0
}
fn hotkey_name(mods: u32, key: u32) -> String {
    let mut parts = vec![];
    for (mask, name) in [
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
        (MOD_WIN, "Win"),
    ] {
        if mods & mask != 0 {
            parts.push(name.to_string())
        }
    }
    let name = if key == VK_SPACE as u32 {
        "Space".into()
    } else {
        unsafe {
            let scan = MapVirtualKeyW(key, MAPVK_VK_TO_VSC);
            let mut b = [0u16; 128];
            let n = GetKeyNameTextW((scan << 16) as i32, b.as_mut_ptr(), b.len() as i32);
            if n > 0 {
                String::from_utf16_lossy(&b[..n as usize])
            } else {
                format!("Key {key}")
            }
        }
    };
    parts.push(name);
    parts.join(" + ")
}
unsafe fn register_hotkey(a: &mut App, mods: u32, key: u32) -> bool {
    if a.hotkey_registered && (mods, key) == (a.config.hotkey_modifiers, a.config.hotkey_key) {
        return true;
    }
    let next = if a.hotkey_id == 1 { 2 } else { 1 };
    if RegisterHotKey(a.manager, next, mods | MOD_NOREPEAT, key) == 0 {
        return false;
    }
    if a.hotkey_registered {
        UnregisterHotKey(a.manager, a.hotkey_id);
    }
    a.hotkey_id = next;
    a.hotkey_registered = true;
    a.config.hotkey_modifiers = mods;
    a.config.hotkey_key = key;
    true
}
unsafe fn end_capture(a: &mut App) {
    if !a.hook.is_null() {
        UnhookWindowsHookEx(a.hook);
        a.hook = null_mut();
    }
    HOOK_CAPTURE.with(|state| state.set(None));
    a.capturing = false;
    let h = handle(a, 107);
    if !h.is_null() {
        RemovePropW(h, wide("PortaCapture").as_ptr());
        SetWindowTextW(
            h,
            wide(&hotkey_name(a.config.hotkey_modifiers, a.config.hotkey_key)).as_ptr(),
        );
        InvalidateRect(h, null(), 0);
    }
    VIEW.with(|v| v.borrow_mut().capturing = false);
}
unsafe extern "system" fn capture_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let event = &*(l as *const KBDLLHOOKSTRUCT);
        if let Some(mut capture) = HOOK_CAPTURE.with(|s| s.get()) {
            let down = w as u32 == WM_KEYDOWN || w as u32 == WM_SYSKEYDOWN;
            let mask = match event.vkCode as u16 {
                VK_SHIFT | VK_LSHIFT | VK_RSHIFT => MOD_SHIFT,
                VK_CONTROL | VK_LCONTROL | VK_RCONTROL => MOD_CONTROL,
                VK_MENU | VK_LMENU | VK_RMENU => MOD_ALT,
                VK_LWIN | VK_RWIN => MOD_WIN,
                _ => 0,
            };
            if mask != 0 {
                if down {
                    capture.modifiers |= mask
                } else {
                    capture.modifiers &= !mask
                }
                HOOK_CAPTURE.with(|s| s.set(Some(capture)));
            } else {
                if down {
                    PostMessageW(
                        capture.host,
                        CAPTURE,
                        capture.modifiers as usize,
                        event.vkCode as isize,
                    );
                }
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe fn capture_key(a: &mut App, mods: u32, key: u32) {
    if !a.capturing {
        return;
    }
    if key == VK_ESCAPE as u32 {
        end_capture(a);
        status(a, "変更をキャンセルしました。");
        return;
    }
    if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].contains(&(key as u16)) {
        return;
    }
    if !a.writable {
        end_capture(a);
        status(a, "設定ファイルが読み取り専用のため変更できません。");
        return;
    }
    let ok = register_hotkey(a, mods, key);
    end_capture(a);
    if ok {
        persist(a)
    } else {
        status(
            a,
            "この組み合わせは使用中、またはWindowsで予約されています。以前の設定を維持しました。",
        );
    }
}
unsafe extern "system" fn button_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        if GetPropW(hwnd, wide("PortaHover").as_ptr()).is_null() {
            SetPropW(hwnd, wide("PortaHover").as_ptr(), 1usize as HANDLE);
            InvalidateRect(hwnd, null(), 0);
        }
        let mut t = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        TrackMouseEvent(&mut t);
    }
    if msg == MOUSE_LEAVE {
        RemovePropW(hwnd, wide("PortaHover").as_ptr());
        InvalidateRect(hwnd, null(), 0);
    }
    let capturing = !GetPropW(hwnd, wide("PortaCapture").as_ptr()).is_null();
    if capturing && msg == WM_GETDLGCODE {
        return (DLGC_WANTALLKEYS | DLGC_WANTCHARS) as isize;
    }
    if capturing && (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) {
        let mut mods = 0;
        for (vk, mask) in [
            (VK_CONTROL, MOD_CONTROL),
            (VK_MENU, MOD_ALT),
            (VK_SHIFT, MOD_SHIFT),
            (VK_LWIN, MOD_WIN),
            (VK_RWIN, MOD_WIN),
        ] {
            if GetKeyState(vk as i32) < 0 {
                mods |= mask
            }
        }
        PostMessageW(GetParent(hwnd), CAPTURE, mods as usize, w as isize);
        return 0;
    }
    if capturing && msg == WM_KILLFOCUS {
        PostMessageW(GetParent(hwnd), CANCEL_CAPTURE, 0, 0);
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(button_proc), 1);
        RemovePropW(hwnd, wide("PortaHover").as_ptr());
        RemovePropW(hwnd, wide("PortaCapture").as_ptr());
    }
    DefSubclassProc(hwnd, msg, w, l)
}
unsafe fn create_control(a: &mut App, id: usize, class: &str, title: &str, style: u32) {
    let hwnd = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        0,
        0,
        1,
        1,
        a.manager,
        id as HMENU,
        GetModuleHandleW(null()),
        null(),
    );
    a.controls.insert(id, hwnd);
    let font = VIEW.with(|v| v.borrow().theme.as_ref().unwrap().normal);
    SendMessageW(hwnd, WM_SETFONT, font as usize, 0);
    if class == "BUTTON" {
        SetWindowSubclass(hwnd, Some(button_proc), 1, 0);
    }
}
unsafe fn build_manager(a: &mut App) {
    a.dpi = a.test_dpi.unwrap_or(GetDpiForWindow(a.manager).max(96));
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.theme = Some(Theme::new(a.dpi));
        v.dpi = a.dpi;
        v.status = "変更後は「保存」で反映します。".into();
    });
    for (id, title) in [
        (101, "ファイル追加"),
        (108, "フォルダ追加"),
        (102, "パスから追加"),
        (103, "保存"),
        (104, "削除"),
        (105, "↑"),
        (106, "↓"),
        (107, ""),
        (109, "詳細設定 ▸"),
        (150, "適用"),
    ] {
        create_control(a, id, "BUTTON", title, WS_TABSTOP | BS_OWNERDRAW as u32);
    }
    create_control(
        a,
        110,
        "LISTBOX",
        "登録済みアプリ",
        WS_TABSTOP
            | WS_VSCROLL
            | LBS_NOTIFY as u32
            | LBS_OWNERDRAWFIXED as u32
            | LBS_HASSTRINGS as u32
            | LBS_NOINTEGRALHEIGHT as u32,
    );
    SetWindowTheme(handle(a, 110), wide("DarkMode_Explorer").as_ptr(), null());
    for (i, title) in [
        "表示名",
        "対象パス",
        "起動引数",
        "作業フォルダ",
        "アイコンのパス",
        "番号",
        "アイコン px",
        "最大列数",
        "セル px",
        "不透明度 %",
    ]
    .iter()
    .enumerate()
    {
        let id = if i < 6 { 120 + i } else { 140 + i - 6 };
        let label_id = if i < 6 { 300 + i } else { 310 + i - 6 };
        create_control(a, label_id, "STATIC", title, 0);
        create_control(
            a,
            id,
            "EDIT",
            "",
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | if i >= 6 { ES_NUMBER as u32 } else { 0 },
        );
        SendMessageW(
            handle(a, id),
            EM_SETLIMITTEXT,
            if i >= 6 { 3 } else { 32767 },
            0,
        );
    }
    for (id, value) in [
        (140, a.config.launcher.icon_size),
        (141, a.config.launcher.max_columns),
        (142, a.config.launcher.cell_size),
        (143, a.config.launcher.opacity),
    ] {
        SetWindowTextW(handle(a, id), wide(&value.to_string()).as_ptr());
    }
    SetWindowTextW(
        handle(a, 107),
        wide(&hotkey_name(a.config.hotkey_modifiers, a.config.hotkey_key)).as_ptr(),
    );
    layout_manager(a);
    refresh(a);
}
unsafe fn layout_manager(a: &mut App) {
    if a.controls.is_empty() {
        return;
    }
    let mut r: RECT = zeroed();
    GetClientRect(a.manager, &mut r);
    let w = r.right * 96 / a.dpi as i32;
    let actual_h = r.bottom * 96 / a.dpi as i32;
    let h = actual_h.max(800);
    a.scroll = a.scroll.clamp(0, h - actual_h);
    let si = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: h - 1,
        nPage: actual_h.max(1) as u32,
        nPos: a.scroll,
        nTrackPos: 0,
    };
    SetScrollInfo(a.manager, SB_VERT, &si, 1);
    let right = 308;
    let inner = w - right - 64;
    let half = (inner - 16) / 2;
    let mut positions = vec![
        (110, 32, 138, 244, h - 328),
        (101, 40, h - 184, 106, 34),
        (108, 154, h - 184, 106, 34),
        (105, 40, h - 68, 48, 32),
        (106, 96, h - 68, 48, 32),
        (300, 328, 188, inner, 20),
        (120, 336, 216, inner - 16, 20),
        (301, 328, 252, inner, 20),
        (121, 336, 280, inner - 16, 20),
        (302, 328, 316, half, 20),
        (122, 336, 344, half - 16, 20),
        (303, 328 + half + 16, 316, half, 20),
        (123, 336 + half + 16, 344, half - 16, 20),
        (109, 328, 386, 138, 32),
        (304, 328, 430, inner - 96, 20),
        (124, 336, 458, inner - 112, 20),
        (305, w - 128, 430, 72, 20),
        (125, w - 120, 458, 56, 20),
        (102, 328, h - 280, 130, 34),
        (103, w - 268, h - 280, 110, 34),
        (104, w - 148, h - 280, 92, 34),
        (107, w - 300, h - 66, 244, 34),
        (150, w - 148, h - 154, 92, 34),
    ];
    let settings_width = (inner - 108) / 4;
    for i in 0..4 {
        positions.push((
            310 + i,
            328 + i as i32 * settings_width,
            h - 180,
            settings_width - 8,
            20,
        ));
        positions.push((
            140 + i,
            336 + i as i32 * settings_width,
            h - 152,
            settings_width - 24,
            20,
        ));
    }
    let mut frames = vec![
        g::rect(
            px(328, a.dpi),
            px(208, a.dpi),
            px(inner, a.dpi),
            px(36, a.dpi),
        ),
        g::rect(
            px(328, a.dpi),
            px(272, a.dpi),
            px(inner, a.dpi),
            px(36, a.dpi),
        ),
        g::rect(
            px(328, a.dpi),
            px(336, a.dpi),
            px(half, a.dpi),
            px(36, a.dpi),
        ),
        g::rect(
            px(328 + half + 16, a.dpi),
            px(336, a.dpi),
            px(half, a.dpi),
            px(36, a.dpi),
        ),
    ];
    if a.advanced {
        frames.push(g::rect(
            px(328, a.dpi),
            px(450, a.dpi),
            px(inner - 96, a.dpi),
            px(36, a.dpi),
        ));
        frames.push(g::rect(
            px(w - 128, a.dpi),
            px(450, a.dpi),
            px(72, a.dpi),
            px(36, a.dpi),
        ));
    }
    for i in 0..4 {
        frames.push(g::rect(
            px(328 + i * settings_width, a.dpi),
            px(h - 160, a.dpi),
            px(settings_width - 8, a.dpi),
            px(36, a.dpi),
        ));
    }
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.input_frames = frames;
        v.advanced = a.advanced;
        v.dpi = a.dpi;
        v.scroll = a.scroll;
    });
    for (id, x, y, width, height) in positions.drain(..) {
        MoveWindow(
            handle(a, id),
            px(x, a.dpi),
            px(y - a.scroll, a.dpi),
            px(width.max(1), a.dpi),
            px(height, a.dpi),
            1,
        );
    }
    for id in [124, 125, 304, 305] {
        ShowWindow(handle(a, id), if a.advanced { SW_SHOW } else { SW_HIDE });
    }
    SendMessageW(handle(a, 110), LB_SETITEMHEIGHT, 0, px(48, a.dpi) as isize);
    InvalidateRect(a.manager, null(), 0);
}
unsafe fn ensure_icons(a: &mut App, size: i32) {
    if !a.cache_dirty && a.cache_size == size {
        return;
    }
    a.icons = a
        .config
        .entries
        .iter()
        .map(|e| icons::load(e, size).and_then(|p| p.bitmap()))
        .collect();
    a.cache_size = size;
    a.cache_dirty = false;
    VIEW.with(|v| v.borrow_mut().popup_icons = a.icons.clone());
}
unsafe fn refresh(a: &mut App) {
    if !a.controls.is_empty() {
        ensure_icons(a, px(a.config.launcher.icon_size as i32, a.dpi));
        let list_icons = a
            .config
            .entries
            .iter()
            .map(|e| icons::load(e, px(24, a.dpi)).and_then(|p| p.bitmap()))
            .collect();
        VIEW.with(|v| {
            let mut v = v.borrow_mut();
            v.names = a.config.entries.iter().map(|e| e.name.clone()).collect();
            v.list_icons = list_icons;
        });
        let list = handle(a, 110);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for e in &a.config.entries {
            SendMessageW(list, LB_ADDSTRING, 0, wide(&e.name).as_ptr() as isize);
        }
        let selected = a
            .selected
            .unwrap_or(0)
            .min(a.config.entries.len().saturating_sub(1));
        select(
            a,
            if a.config.entries.is_empty() {
                None
            } else {
                Some(selected)
            },
        );
    }
    a.page = 0;
    a.hover = None;
    InvalidateRect(a.popup, null(), 0);
}
unsafe fn select(a: &mut App, index: Option<usize>) {
    a.selected = index;
    let values = if let Some(e) = index.and_then(|i| a.config.entries.get(i)) {
        [
            e.name.clone(),
            e.target.clone(),
            e.arguments.clone(),
            e.working_directory.clone(),
            e.icon_path.clone(),
            e.icon_index.to_string(),
        ]
    } else {
        std::array::from_fn(|_| String::new())
    };
    for (i, value) in values.iter().enumerate() {
        SetWindowTextW(handle(a, 120 + i), wide(value).as_ptr());
    }
    let preview = index
        .and_then(|i| a.config.entries.get(i))
        .and_then(|e| icons::load(e, px(48, a.dpi)))
        .and_then(|p| p.bitmap());
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.preview = preview;
        v.selected = index;
    });
    SendMessageW(
        handle(a, 110),
        LB_SETCURSEL,
        index.map_or(usize::MAX, |i| i),
        0,
    );
    InvalidateRect(a.manager, null(), 0);
}
unsafe fn hide_popup(a: &mut App) {
    KillTimer(a.popup, 1);
    SendMessageW(a.tooltip, TTM_POP, 0, 0);
    ShowWindow(a.popup, SW_HIDE);
    a.hover = None;
}
unsafe fn hide_manager(a: &mut App) {
    end_capture(a);
    ShowWindow(a.manager, SW_HIDE);
    for (_, h) in std::mem::take(&mut a.controls) {
        DestroyWindow(h);
    }
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.preview = None;
        v.list_icons.clear();
        v.list_icons.shrink_to_fit();
        v.theme = None;
        v.input_frames.clear();
    });
}
unsafe fn show_manager(a: &mut App) {
    hide_popup(a);
    if a.controls.is_empty() {
        build_manager(a);
    }
    ShowWindow(a.manager, SW_SHOW);
    ShowWindow(a.manager, SW_SHOW);
    SetForegroundWindow(a.manager);
}
unsafe fn toggle(a: &mut App) {
    if a.capturing {
        return;
    }
    if IsWindowVisible(a.popup) != 0 {
        hide_popup(a);
        return;
    }
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let (mut dx, mut dy) = (96, 96);
    GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let dpi = a.test_dpi.unwrap_or(dx.max(96));
    a.grid = Grid::new(
        &a.config.launcher,
        a.config.entries.len(),
        dpi,
        mi.rcWork.right - mi.rcWork.left,
        mi.rcWork.bottom - mi.rcWork.top,
    );
    ensure_icons(a, a.grid.icon);
    a.page = 0;
    a.hover = None;
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.grid = a.grid;
        v.opacity = (a.config.launcher.opacity * 255 / 100) as u8;
        v.popup_dpi = dpi;
        v.page = 0;
        v.hover = None;
        v.names = a.config.entries.iter().map(|e| e.name.clone()).collect();
    });
    let (w, h) = (a.grid.width, a.grid.height);
    let x =
        p.x.clamp(mi.rcWork.left, (mi.rcWork.right - w).max(mi.rcWork.left));
    let y =
        p.y.clamp(mi.rcWork.top, (mi.rcWork.bottom - h).max(mi.rcWork.top));
    SetWindowPos(a.popup, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
    SetForegroundWindow(a.popup);
    SetFocus(a.popup);
    InvalidateRect(a.popup, null(), 0);
    UpdateWindow(a.popup);
}
unsafe fn add_paths(a: &mut App, paths: Vec<String>) {
    if !a.writable {
        persist(a);
        return;
    }
    let mut failed = vec![];
    for path in paths {
        match import(&path) {
            Ok(e) => a.config.entries.push(e),
            Err(e) => failed.push(e),
        }
    }
    a.selected = a.config.entries.len().checked_sub(1);
    a.cache_dirty = true;
    refresh(a);
    persist(a);
    if !failed.is_empty() {
        status(a, &failed.join(" / "));
    }
}
unsafe fn remove_entry(a: &mut App, index: usize) {
    if index >= a.config.entries.len() {
        return;
    }
    a.config.entries.remove(index);
    a.cache_dirty = true;
    a.selected = index.checked_sub(1);
    refresh(a);
    persist(a);
}
unsafe fn draw_manager(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let target = BeginPaint(hwnd, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    if let Some(frame) = Frame::new(target, r.right, r.bottom) {
        let dc = frame.dc;
        VIEW.with(|v| {
            let v = v.borrow();
            let Some(t) = &v.theme else {
                g::fill(dc, r, g::BG);
                return;
            };
            let dpi = v.dpi;
            let s = |n| px(n, dpi);
            let w = r.right * 96 / dpi as i32;
            let h = (r.bottom * 96 / dpi as i32).max(800);
            g::fill(dc, r, g::BG);
            SetViewportOrgEx(dc, 0, -s(v.scroll), null_mut());
            g::label(
                dc,
                t.title,
                "Porta",
                g::rect(s(28), s(22), s(130), s(40)),
                g::TEXT,
                DT_SINGLELINE,
            );
            g::label(
                dc,
                t.small,
                "アプリを、手元から。",
                g::rect(s(156), s(39), s(150), s(22)),
                g::MUTED,
                DT_SINGLELINE,
            );
            g::label(
                dc,
                t.small,
                &v.status,
                g::rect(s(328), s(39), s(w - 360), s(28)),
                g::MUTED,
                DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            for panel in [
                g::rect(24, 88, 260, h - 112),
                g::rect(308, 88, w - 332, h - 330),
                g::rect(308, h - 218, w - 332, 132),
                g::rect(308, h - 74, w - 332, 50),
            ] {
                g::rounded(
                    dc,
                    g::rect(
                        s(panel.left),
                        s(panel.top),
                        s(panel.right - panel.left),
                        s(panel.bottom - panel.top),
                    ),
                    g::PANEL,
                    g::PANEL,
                    s(10),
                );
            }
            g::label(
                dc,
                t.heading,
                "アプリ",
                g::rect(s(40), s(106), s(160), s(24)),
                g::TEXT,
                DT_SINGLELINE,
            );
            g::label(
                dc,
                t.small,
                &format!("{} 件", v.names.len()),
                g::rect(s(204), s(108), s(56), s(22)),
                g::MUTED,
                DT_RIGHT | DT_SINGLELINE,
            );
            let drop = g::rect(s(40), s(h - 140), s(220), s(56));
            g::rounded(dc, drop, g::INPUT, g::BORDER, s(6));
            g::label(
                dc,
                t.small,
                "＋  ここにドロップ",
                g::rect(s(48), s(h - 132), s(204), s(22)),
                g::TEXT,
                DT_CENTER | DT_SINGLELINE,
            );
            g::label(
                dc,
                t.small,
                "ファイル・ショートカット・フォルダ",
                g::rect(s(44), s(h - 110), s(212), s(18)),
                g::MUTED,
                DT_CENTER | DT_SINGLELINE,
            );
            if let Some(icon) = &v.preview {
                icon.draw(
                    dc,
                    s(328) + (s(56) - icon.width) / 2,
                    s(108) + (s(56) - icon.height) / 2,
                );
            } else {
                g::rounded(
                    dc,
                    g::rect(s(328), s(108), s(56), s(56)),
                    g::INPUT,
                    g::BORDER,
                    s(8),
                );
            }
            g::label(
                dc,
                t.small,
                "アプリの詳細",
                g::rect(s(400), s(110), s(w - 456), s(20)),
                g::MUTED,
                DT_SINGLELINE,
            );
            let name = v
                .selected
                .and_then(|i| v.names.get(i))
                .map(String::as_str)
                .unwrap_or("アプリを追加してください");
            g::label(
                dc,
                t.heading,
                name,
                g::rect(s(400), s(136), s(w - 456), s(28)),
                g::TEXT,
                DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            for frame in &v.input_frames {
                g::rounded(dc, *frame, g::INPUT, g::BORDER, s(6));
            }
            g::label(
                dc,
                t.heading,
                "ランチャー",
                g::rect(s(328), s(h - 202), s(180), s(22)),
                g::TEXT,
                DT_SINGLELINE,
            );
            g::label(
                dc,
                t.small,
                "ホットキー",
                g::rect(s(328), s(h - 58), s(170), s(22)),
                g::MUTED,
                DT_SINGLELINE,
            );
            if v.names.is_empty() {
                g::label(
                    dc,
                    t.small,
                    "下のボタンから追加できます",
                    g::rect(s(48), s(168), s(212), s(48)),
                    g::MUTED,
                    DT_CENTER | DT_WORDBREAK,
                );
            }
        });
    }
    EndPaint(hwnd, &ps);
}
unsafe fn draw_popup(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    BeginPaint(hwnd, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    let (width, height) = (r.right.max(1), r.bottom.max(1));
    let pixels = VIEW.with(|v| {
        let v = v.borrow();
        let grid = v.grid;
        let start = v.page * grid.capacity();
        let mut sprites = vec![];
        let mut hover = None;
        for (n, index) in (start..v.popup_icons.len().min(start + grid.capacity())).enumerate() {
            let x = grid.pad + (n % grid.columns) as i32 * grid.cell;
            let y = grid.pad + (n / grid.columns) as i32 * grid.cell;
            if v.hover == Some(index) {
                let inset = (grid.cell / 16).max(2);
                hover = Some([
                    x + inset,
                    y + inset,
                    x + grid.cell - inset,
                    y + grid.cell - inset,
                ]);
            }
            if let Some(icon) = &v.popup_icons[index] {
                sprites.push(crate::composite::Sprite {
                    x: x + (grid.cell - icon.width) / 2,
                    y: y + (grid.cell - icon.height) / 2,
                    width: icon.width as usize,
                    height: icon.height as usize,
                    pixels: icon.pixels(),
                });
            }
        }
        crate::composite::compose(
            width as usize,
            height as usize,
            px(10, v.popup_dpi.max(96)),
            v.opacity,
            hover,
            &sprites,
        )
    });
    if let Some(bitmap) = Bitmap::from_pixels(width, height, &pixels) {
        let dc = CreateCompatibleDC(null_mut());
        if !dc.is_null() {
            let old = SelectObject(dc, bitmap.handle);
            let mut screen: RECT = zeroed();
            GetWindowRect(hwnd, &mut screen);
            let dest = POINT {
                x: screen.left,
                y: screen.top,
            };
            let source = POINT { x: 0, y: 0 };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &dest,
                &size,
                dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            DeleteDC(dc);
        }
    }
    EndPaint(hwnd, &ps);
}
unsafe fn draw_item(item: &DRAWITEMSTRUCT) {
    VIEW.with(|v| {
        let v = v.borrow();
        let Some(t) = &v.theme else { return };
        let s = |n| px(n, v.dpi);
        let dc = item.hDC;
        let r = item.rcItem;
        if item.CtlID == 110 {
            g::fill(dc, r, g::PANEL);
            let index = item.itemID as usize;
            if let Some(name) = v.names.get(index) {
                if item.itemState & ODS_SELECTED != 0 {
                    let row = g::rect(
                        r.left + s(4),
                        r.top + s(3),
                        r.right - r.left - s(8),
                        r.bottom - r.top - s(6),
                    );
                    g::rounded(
                        dc,
                        row,
                        g::SELECT,
                        if item.itemState & ODS_FOCUS != 0 {
                            g::BORDER
                        } else {
                            g::SELECT
                        },
                        s(6),
                    );
                }
                if let Some(Some(icon)) = v.list_icons.get(index) {
                    icon.draw(
                        dc,
                        r.left + s(14) + (s(28) - icon.width) / 2,
                        r.top + (r.bottom - r.top - icon.height) / 2,
                    );
                }
                g::label(
                    dc,
                    t.normal,
                    name,
                    g::rect(
                        r.left + s(54),
                        r.top + s(2),
                        r.right - r.left - s(68),
                        r.bottom - r.top - s(4),
                    ),
                    g::TEXT,
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }
            return;
        }
        g::fill(dc, r, g::PANEL);
        let disabled = item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let hovered = !GetPropW(item.hwndItem, wide("PortaHover").as_ptr()).is_null();
        let primary = item.CtlID == 103 || item.CtlID == 150;
        let color = if pressed {
            g::BORDER
        } else if hovered || primary {
            g::SELECT
        } else {
            g::PANEL
        };
        let border = if item.itemState & ODS_FOCUS != 0 {
            g::ACCENT
        } else {
            g::BORDER
        };
        g::rounded(dc, r, color, border, s(6));
        g::label(
            dc,
            t.normal,
            &text(item.hwndItem),
            r,
            if disabled { g::MUTED } else { g::TEXT },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    });
}
unsafe fn file_picker(a: &mut App) {
    let mut b = vec![0u16; 65536];
    let mut o: OPENFILENAMEW = zeroed();
    o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    o.hwndOwner = a.manager;
    o.lpstrFile = b.as_mut_ptr();
    o.nMaxFile = b.len() as u32;
    let filter = wide("アプリ・ショートカット\0*.exe;*.lnk;*.url\0すべて\0*.*\0");
    o.lpstrFilter = filter.as_ptr();
    o.Flags = OFN_FILEMUSTEXIST | OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_NOCHANGEDIR;
    if GetOpenFileNameW(&mut o) != 0 {
        let parts: Vec<String> = b
            .split(|&c| c == 0)
            .take_while(|p| !p.is_empty())
            .map(String::from_utf16_lossy)
            .collect();
        let paths = if parts.len() > 1 {
            parts[1..]
                .iter()
                .map(|s| PathBuf::from(&parts[0]).join(s).to_string_lossy().into())
                .collect()
        } else {
            parts
        };
        add_paths(a, paths);
    }
}
unsafe fn folder_picker(a: &mut App) {
    let title = wide("登録するフォルダを選択してください");
    let mut info: BROWSEINFOW = zeroed();
    info.hwndOwner = a.manager;
    info.lpszTitle = title.as_ptr();
    info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let pidl = SHBrowseForFolderW(&info);
    if !pidl.is_null() {
        let mut b = vec![0; 32768];
        if SHGetPathFromIDListW(pidl, b.as_mut_ptr()) != 0 {
            let n = b.iter().position(|&v| v == 0).unwrap_or(b.len());
            add_paths(a, vec![String::from_utf16_lossy(&b[..n])]);
        }
        CoTaskMemFree(Some(pidl as *const _));
    }
}
unsafe fn command(a: &mut App, id: usize, notification: usize) {
    match id {
        201 => toggle(a),
        202 => show_manager(a),
        203 => PostQuitMessage(0),
        101 => file_picker(a),
        108 => folder_picker(a),
        102 => {
            let path = text(handle(a, 121));
            if path.is_empty() {
                status(a, "対象パスを入力してください。")
            } else {
                add_paths(a, vec![path]);
            }
        }
        103 => {
            if !a.writable {
                persist(a);
                return;
            }
            if let Some(i) = a.selected {
                let name = text(handle(a, 120));
                let target = text(handle(a, 121));
                if name.trim().is_empty() || target.trim().is_empty() {
                    status(a, "表示名と対象パスを入力してください。");
                    return;
                }
                let icon_number = text(handle(a, 125));
                let Ok(index) = icon_number.parse::<i32>() else {
                    status(a, "アイコン番号は整数で指定してください。");
                    return;
                };
                let source_path = a.config.entries[i].source_path.clone();
                a.config.entries[i] = Entry {
                    name,
                    target,
                    arguments: text(handle(a, 122)),
                    working_directory: text(handle(a, 123)),
                    icon_path: text(handle(a, 124)),
                    icon_index: index,
                    source_path,
                };
                a.cache_dirty = true;
                refresh(a);
                persist(a);
            } else {
                status(a, "編集するアプリを一覧から選択してください。");
            }
        }
        104 => {
            if !a.writable {
                persist(a);
                return;
            }
            if let Some(i) = a.selected {
                if MessageBoxW(
                    a.manager,
                    wide("選択したアプリを登録から削除しますか？\n元のファイルは削除されません。")
                        .as_ptr(),
                    wide("Porta").as_ptr(),
                    MB_YESNO | MB_ICONQUESTION,
                ) == IDYES
                {
                    remove_entry(a, i);
                }
            }
        }
        105 | 106 => {
            if !a.writable {
                persist(a);
                return;
            }
            if let Some(i) = a.selected {
                let j = if id == 105 {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(a.config.entries.len() - 1)
                };
                a.config.entries.swap(i, j);
                a.cache_dirty = true;
                a.selected = Some(j);
                refresh(a);
                persist(a);
            }
        }
        109 => {
            a.advanced = !a.advanced;
            SetWindowTextW(
                handle(a, 109),
                wide(if a.advanced {
                    "詳細設定 ▾"
                } else {
                    "詳細設定 ▸"
                })
                .as_ptr(),
            );
            layout_manager(a);
        }
        107 => {
            if a.capturing {
                end_capture(a);
                return;
            }
            let mut modifiers = 0;
            for (key, flag) in [
                (VK_CONTROL, MOD_CONTROL),
                (VK_SHIFT, MOD_SHIFT),
                (VK_MENU, MOD_ALT),
                (VK_LWIN, MOD_WIN),
                (VK_RWIN, MOD_WIN),
            ] {
                if GetAsyncKeyState(key as i32) < 0 {
                    modifiers |= flag
                }
            }
            HOOK_CAPTURE.with(|s| {
                s.set(Some(HookCapture {
                    host: a.manager,
                    modifiers,
                }))
            });
            a.hook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(capture_hook),
                GetModuleHandleW(null()),
                0,
            );
            if a.hook.is_null() {
                HOOK_CAPTURE.with(|s| s.set(None));
                status(a, "キー入力を開始できません。もう一度お試しください。");
                return;
            }
            a.capturing = true;
            SetPropW(
                handle(a, 107),
                wide("PortaCapture").as_ptr(),
                1usize as HANDLE,
            );
            SetWindowTextW(handle(a, 107), wide("キーを押してください…").as_ptr());
            VIEW.with(|v| v.borrow_mut().capturing = true);
            SetFocus(handle(a, 107));
            status(
                a,
                "キーの組み合わせを押してください。Escでキャンセルします。",
            );
        }
        110 if notification == LBN_SELCHANGE as usize => {
            let i = SendMessageW(handle(a, 110), LB_GETCURSEL, 0, 0);
            select(a, (i >= 0).then_some(i as usize));
        }
        150 => {
            if !a.writable {
                persist(a);
                return;
            }
            let values: Option<Vec<u32>> = (140..144)
                .map(|i| text(handle(a, i)).parse().ok())
                .collect();
            let Some(v) = values else {
                status(a, "ランチャー設定には数値を入力してください。");
                return;
            };
            if !(16..=64).contains(&v[0])
                || !(1..=12).contains(&v[1])
                || !(v[0] + 8..=96).contains(&v[2])
                || !(40..=100).contains(&v[3])
            {
                status(a,"アイコン16–64 / 列1–12 / セルはアイコン+8〜96 / 不透明度40–100で指定してください。");
                return;
            }
            a.cache_dirty |= a.config.launcher.icon_size != v[0];
            a.config.launcher = crate::config::LauncherSettings {
                icon_size: v[0],
                max_columns: v[1],
                cell_size: v[2],
                opacity: v[3],
            };
            let visible = IsWindowVisible(a.popup) != 0;
            if visible {
                hide_popup(a);
                toggle(a);
            }
            persist(a);
        }
        _ => (),
    }
}
unsafe fn sync_dpi(a: &mut App, dpi: u32) {
    if a.controls.is_empty() {
        a.dpi = dpi;
        return;
    }
    a.dpi = a.test_dpi.unwrap_or(dpi);
    let new_theme = Theme::new(a.dpi);
    let font = new_theme.normal;
    let old = VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.dpi = a.dpi;
        v.theme.replace(new_theme)
    });
    for h in a.controls.values() {
        SendMessageW(*h, WM_SETFONT, font as usize, 0);
    }
    drop(old);
    layout_manager(a);
    refresh(a);
}
unsafe fn drop_files(a: &mut App, drop: HDROP) {
    let n = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
    let mut paths = vec![];
    for i in 0..n {
        let len = DragQueryFileW(drop, i, null_mut(), 0);
        let mut b = vec![0u16; len as usize + 1];
        DragQueryFileW(drop, i, b.as_mut_ptr(), len + 1);
        paths.push(String::from_utf16_lossy(&b[..len as usize]));
    }
    DragFinish(drop);
    add_paths(a, paths);
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Synchronous owner draw can reenter while an action mutates App. Its immutable view is separate.
    match msg {
        WM_DRAWITEM => {
            draw_item(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = w as HDC;
            SetTextColor(
                dc,
                if msg == WM_CTLCOLORSTATIC {
                    g::MUTED
                } else {
                    g::TEXT
                },
            );
            let color = if msg == WM_CTLCOLOREDIT {
                g::INPUT
            } else {
                g::PANEL
            };
            SetBkColor(dc, color);
            let brush = VIEW.with(|v| {
                v.borrow().theme.as_ref().map(|t| {
                    if msg == WM_CTLCOLOREDIT {
                        t.input
                    } else {
                        t.panel
                    }
                })
            });
            if let Some(b) = brush {
                return b as isize;
            }
        }
        WM_ERASEBKGND => return 1,
        WM_MEASUREITEM => {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            item.itemHeight = VIEW.with(|v| px(48, v.borrow().dpi.max(96))) as u32;
            return 1;
        }
        WM_PAINT => {
            let is_popup = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0;
            if is_popup {
                draw_popup(hwnd)
            } else {
                draw_manager(hwnd)
            }
            return 0;
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let info = &mut *(l as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT {
                x: px(800, dpi),
                y: px(520, dpi),
            };
            return 0;
        }
        _ => (),
    }
    let handled = APP.with(|state| {
        let Ok(mut slot) = state.try_borrow_mut() else {
            return None;
        };
        let Some(a) = slot.as_mut() else { return None };
        let popup = hwnd == a.popup;
        if msg == a.taskbar {
            tray(a.manager, NIM_ADD);
            return Some(0);
        }
        match msg {
            WM_CLOSE => {
                if popup {
                    hide_popup(a)
                } else {
                    hide_manager(a)
                }
                Some(0)
            }
            SHOW_MANAGER => {
                show_manager(a);
                Some(0)
            }
            WM_COMMAND => {
                command(a, w & 0xffff, w >> 16);
                Some(0)
            }
            WM_HOTKEY => {
                if !a.capturing {
                    toggle(a)
                }
                Some(0)
            }
            CAPTURE => {
                capture_key(a, w as u32, l as u32);
                Some(0)
            }
            CANCEL_CAPTURE => {
                if a.capturing {
                    end_capture(a);
                    status(a, "ホットキーの変更をキャンセルしました。");
                }
                Some(0)
            }
            WM_SIZE if !popup => {
                layout_manager(a);
                Some(0)
            }
            WM_VSCROLL if !popup => {
                let mut si: SCROLLINFO = zeroed();
                si.cbSize = size_of::<SCROLLINFO>() as u32;
                si.fMask = SIF_ALL;
                GetScrollInfo(hwnd, SB_VERT, &mut si);
                a.scroll = match (w & 0xffff) as i32 {
                    SB_LINEUP => a.scroll - 32,
                    SB_LINEDOWN => a.scroll + 32,
                    SB_PAGEUP => a.scroll - si.nPage as i32,
                    SB_PAGEDOWN => a.scroll + si.nPage as i32,
                    SB_THUMBTRACK => si.nTrackPos,
                    _ => a.scroll,
                };
                layout_manager(a);
                Some(0)
            }
            WM_MOUSEWHEEL if !popup => {
                a.scroll -= ((w >> 16) as u16 as i16 as i32) / 120 * 48;
                layout_manager(a);
                Some(0)
            }
            WM_DPICHANGED => {
                if !popup {
                    sync_dpi(a, (w & 0xffff) as u32);
                    let r = &*(l as *const RECT);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    PostMessageW(hwnd, WM_SIZE, 0, 0);
                }
                Some(0)
            }
            WM_ACTIVATE if popup && w & 0xffff == WA_INACTIVE as usize => {
                hide_popup(a);
                Some(0)
            }
            WM_KEYDOWN if popup && w == VK_ESCAPE as usize => {
                hide_popup(a);
                Some(0)
            }
            WM_MOUSEMOVE if popup => {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                let index = a.grid.hit(
                    l as u16 as i16 as i32,
                    (l >> 16) as u16 as i16 as i32,
                    a.page,
                    a.config.entries.len(),
                );
                if index != a.hover {
                    a.hover = index;
                    VIEW.with(|v| v.borrow_mut().hover = index);
                    SendMessageW(a.tooltip, TTM_POP, 0, 0);
                    InvalidateRect(hwnd, null(), 0);
                    KillTimer(hwnd, 1);
                    if index.is_some() {
                        SetTimer(hwnd, 1, 600, None);
                    }
                }
                Some(0)
            }
            MOUSE_LEAVE if popup => {
                a.hover = None;
                VIEW.with(|v| v.borrow_mut().hover = None);
                KillTimer(hwnd, 1);
                SendMessageW(a.tooltip, TTM_POP, 0, 0);
                InvalidateRect(hwnd, null(), 0);
                Some(0)
            }
            WM_TIMER if popup => {
                KillTimer(hwnd, 1);
                if let Some(i) = a.hover {
                    a.tip_text = wide(&a.config.entries[i].name);
                    let mut ti: TTTOOLINFOW = zeroed();
                    ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
                    ti.hwnd = hwnd;
                    ti.uId = 1;
                    ti.lpszText = a.tip_text.as_mut_ptr();
                    SendMessageW(a.tooltip, TTM_UPDATETIPTEXTW, 0, &ti as *const _ as isize);
                    SendMessageW(a.tooltip, TTM_POPUP, 0, 0);
                }
                Some(0)
            }
            WM_MOUSEWHEEL if popup => {
                let max = a.config.entries.len().saturating_sub(1) / a.grid.capacity();
                a.page = if (w >> 16) as u16 as i16 > 0 {
                    a.page.saturating_sub(1)
                } else {
                    (a.page + 1).min(max)
                };
                a.hover = None;
                SendMessageW(a.tooltip, TTM_POP, 0, 0);
                VIEW.with(|v| {
                    let mut v = v.borrow_mut();
                    v.page = a.page;
                    v.hover = None;
                });
                InvalidateRect(hwnd, null(), 0);
                Some(0)
            }
            WM_LBUTTONUP if popup => {
                if let Some(i) = a.grid.hit(
                    l as u16 as i16 as i32,
                    (l >> 16) as u16 as i16 as i32,
                    a.page,
                    a.config.entries.len(),
                ) {
                    if execute(&a.config.entries[i], hwnd) {
                        hide_popup(a)
                    } else {
                        message(
                            hwnd,
                            "起動できません。対象の存在と関連付けを確認してください。",
                        );
                    }
                }
                Some(0)
            }
            WM_DROPFILES => {
                drop_files(a, w as HDROP);
                Some(0)
            }
            TRAY => {
                match l as u32 {
                    WM_LBUTTONUP => show_manager(a),
                    WM_RBUTTONUP => {
                        SetForegroundWindow(hwnd);
                        let menu = CreatePopupMenu();
                        for (id, title) in
                            [(201, "ランチャーを開く"), (202, "管理画面"), (203, "終了")]
                        {
                            AppendMenuW(menu, MF_STRING, id, wide(title).as_ptr());
                        }
                        let mut p: POINT = zeroed();
                        GetCursorPos(&mut p);
                        let id = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            p.x,
                            p.y,
                            0,
                            hwnd,
                            null(),
                        );
                        DestroyMenu(menu);
                        PostMessageW(hwnd, WM_COMMAND, id as usize, 0);
                        PostMessageW(hwnd, WM_NULL, 0, 0);
                    }
                    _ => (),
                }
                Some(0)
            }
            _ => None,
        }
    });
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}
unsafe fn create_app(
    config: Config,
    path: PathBuf,
    writable: bool,
    test_dpi: Option<u32>,
) -> Result<App, String> {
    let instance = GetModuleHandleW(null());
    let class = wide("PortaNative");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = instance;
    wc.lpszClassName = class.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    RegisterClassW(&wc);
    let dpi = test_dpi.unwrap_or(GetDpiForSystem().max(96));
    let mut cursor: POINT = zeroed();
    GetCursorPos(&mut cursor);
    let mut monitor: MONITORINFO = zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    );
    let work = monitor.rcWork;
    let width = px(1040, dpi).min((work.right - work.left - px(24, dpi)).max(320));
    let height = px(880, dpi).min((work.bottom - work.top - px(24, dpi)).max(320));
    let manager = CreateWindowExW(
        WS_EX_ACCEPTFILES,
        class.as_ptr(),
        wide("Porta — 管理").as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VSCROLL,
        work.left + (work.right - work.left - width) / 2,
        work.top + (work.bottom - work.top - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    SetWindowTheme(manager, wide("DarkMode_Explorer").as_ptr(), null());
    let popup = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
        class.as_ptr(),
        wide("Porta").as_ptr(),
        WS_POPUP,
        0,
        0,
        64,
        64,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if manager.is_null() || popup.is_null() {
        if !manager.is_null() {
            DestroyWindow(manager);
        }
        if !popup.is_null() {
            DestroyWindow(popup);
        }
        return Err("ウィンドウを作成できません。".into());
    }
    let dark: BOOL = 1;
    if DwmSetWindowAttribute(
        manager,
        20,
        &dark as *const _ as *const _,
        size_of::<BOOL>() as u32,
    ) < 0
    {
        DwmSetWindowAttribute(
            manager,
            19,
            &dark as *const _ as *const _,
            size_of::<BOOL>() as u32,
        );
    }
    DragAcceptFiles(manager, 1);
    let tooltip = CreateWindowExW(
        WS_EX_TOPMOST,
        wide("tooltips_class32").as_ptr(),
        null(),
        WS_POPUP | TTS_ALWAYSTIP,
        0,
        0,
        0,
        0,
        popup,
        null_mut(),
        instance,
        null(),
    );
    let mut ti: TTTOOLINFOW = zeroed();
    ti.cbSize = size_of::<TTTOOLINFOW>() as u32;
    ti.uFlags = TTF_SUBCLASS;
    ti.hwnd = popup;
    ti.uId = 1;
    ti.rect = g::rect(0, 0, 8192, 8192);
    let empty = wide("");
    ti.lpszText = empty.as_ptr() as *mut _;
    SendMessageW(tooltip, TTM_ADDTOOLW, 0, &ti as *const _ as isize);
    Ok(App {
        config,
        path,
        manager,
        popup,
        tooltip,
        controls: BTreeMap::new(),
        icons: vec![],
        cache_size: 0,
        cache_dirty: true,
        grid: Grid::default(),
        page: 0,
        hover: None,
        selected: None,
        writable,
        taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        tip_text: wide(""),
        dpi,
        advanced: false,
        hotkey_id: 1,
        hotkey_registered: false,
        capturing: false,
        test_dpi,
        scroll: 0,
        hook: null_mut(),
    })
}
unsafe fn destroy_app(mut a: App) {
    hide_popup(&mut a);
    hide_manager(&mut a);
    UnregisterHotKey(a.manager, 1);
    UnregisterHotKey(a.manager, 2);
    tray(a.manager, NIM_DELETE);
    VIEW.with(|v| *v.borrow_mut() = View::default());
    a.icons.clear();
    DestroyWindow(a.tooltip);
    DestroyWindow(a.popup);
    DestroyWindow(a.manager);
}
pub fn run() {
    unsafe {
        let args: Vec<String> = std::env::args().collect();
        if args.get(1).is_some_and(|s| s == "--measure-process") {
            crate::metrics::measure_command(&args);
            return;
        }
        let diagnostic = args.get(1).is_some_and(|s| s == "--diagnostics");
        let mutex = CreateMutexW(null(), 0, wide("Local\\Porta.v0.1.Singleton").as_ptr());
        if mutex.is_null() {
            message(null_mut(), "多重起動防止の初期化に失敗しました。");
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(wide("PortaNative").as_ptr(), wide("Porta — 管理").as_ptr());
            PostMessageW(h, SHOW_MANAGER, 0, 0);
            SetForegroundWindow(h);
            CloseHandle(mutex);
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let ic = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&ic);
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            message(null_mut(), "COMの初期化に失敗しました。");
            CloseHandle(mutex);
            return;
        }
        let path = match config::location() {
            Ok(p) => p,
            Err(e) => {
                message(null_mut(), &e);
                CoUninitialize();
                CloseHandle(mutex);
                return;
            }
        };
        let (config, writable) = match config::load(&path) {
            Ok(c) => (c, true),
            Err(e) => {
                message(null_mut(), &e);
                (Config::default(), false)
            }
        };
        let test_dpi = args
            .iter()
            .position(|a| a == "--test-dpi")
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|d| [96, 120, 144].contains(d));
        match create_app(config, path, writable, test_dpi) {
            Err(e) => message(null_mut(), &e),
            Ok(mut a) => {
                let (mods, key) = (a.config.hotkey_modifiers, a.config.hotkey_key);
                if !register_hotkey(&mut a, mods, key) {
                    show_manager(&mut a);
                    status(
                        &a,
                        "ホットキーを登録できません。設定欄から別の組み合わせを指定してください。",
                    );
                }
                if !tray(a.manager, NIM_ADD) {
                    show_manager(&mut a);
                    status(&a, "通知領域に登録できませんでした。");
                }
                if diagnostic {
                    let output = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from(".verification/v011/diagnostics.json"));
                    diagnostics(&mut a, &output);
                    destroy_app(a);
                } else {
                    APP.with(|s| *s.borrow_mut() = Some(a));
                    let mut msg: MSG = zeroed();
                    loop {
                        let result = GetMessageW(&mut msg, null_mut(), 0, 0);
                        if result <= 0 {
                            break;
                        }
                        let manager = APP
                            .with(|s| s.borrow().as_ref().map(|a| a.manager).unwrap_or(null_mut()));
                        if msg.message == WM_HOTKEY
                            || (msg.hwnd != manager && IsChild(manager, msg.hwnd) == 0)
                            || IsDialogMessageW(manager, &msg) == 0
                        {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    APP.with(|s| {
                        if let Some(a) = s.borrow_mut().take() {
                            destroy_app(a);
                        }
                    });
                }
            }
        }
        CoUninitialize();
        CloseHandle(mutex);
    }
}
unsafe fn pump() {
    let mut m: MSG = zeroed();
    while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}
unsafe fn diagnostics(a: &mut App, output: &std::path::Path) {
    let mut samples = vec![crate::metrics::current("startup")];
    show_manager(a);
    UpdateWindow(a.manager);
    pump();
    samples.push(crate::metrics::current("manager_visible"));
    hide_manager(a);
    pump();
    samples.push(crate::metrics::current("manager_closed"));
    toggle(a);
    UpdateWindow(a.popup);
    pump();
    samples.push(crate::metrics::current("launcher_visible"));
    hide_popup(a);
    pump();
    // Warm the exact same window/bitmap path once before measuring a repetition slope.
    toggle(a);
    UpdateWindow(a.popup);
    pump();
    hide_popup(a);
    pump();
    let before = crate::metrics::current("before_500_cycles");
    samples.push(before);
    for _ in 0..500 {
        toggle(a);
        UpdateWindow(a.popup);
        pump();
        hide_popup(a);
        pump();
    }
    samples.push(crate::metrics::current("after_500_cycles"));
    for _ in 0..20 {
        show_manager(a);
        UpdateWindow(a.manager);
        pump();
        hide_manager(a);
        pump();
    }
    samples.push(crate::metrics::current("after_20_manager_cycles"));
    for _ in 0..20 {
        show_manager(a);
        UpdateWindow(a.manager);
        pump();
        hide_manager(a);
        pump();
    }
    samples.push(crate::metrics::current("after_40_manager_cycles"));
    let json = serde_json::to_vec_pretty(&samples).unwrap();
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(output, json);
}
unsafe fn import(path: &str) -> Result<Entry, String> {
    let p = PathBuf::from(path);
    let mut e = Entry {
        name: p.file_stem().unwrap_or_default().to_string_lossy().into(),
        target: path.into(),
        icon_path: path.into(),
        source_path: path.into(),
        ..Default::default()
    };
    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let file: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        file.Load(PCWSTR(wide(path).as_ptr()), STGM_READ)
            .map_err(|e| e.to_string())?;
        let mut b = vec![0u16; 32768];
        let mut fd: WIN32_FIND_DATAW = zeroed();
        link.GetPath(&mut b, &mut fd, 0)
            .map_err(|e| e.to_string())?;
        let decode = |b: &[u16]| {
            String::from_utf16_lossy(&b[..b.iter().position(|&x| x == 0).unwrap_or(b.len())])
        };
        let target = decode(&b);
        if !target.is_empty() {
            e.target = target;
        }
        b.fill(0);
        link.GetArguments(&mut b).map_err(|e| e.to_string())?;
        e.arguments = decode(&b);
        b.fill(0);
        link.GetWorkingDirectory(&mut b)
            .map_err(|e| e.to_string())?;
        e.working_directory = decode(&b);
        b.fill(0);
        let mut index = 0;
        if link.GetIconLocation(&mut b, &mut index).is_ok() {
            let icon = decode(&b);
            if !icon.is_empty() {
                e.icon_path = icon;
                e.icon_index = index;
            }
        }
    }
    Ok(e)
}

unsafe fn execute(e: &Entry, owner: HWND) -> bool {
    let directory = wide(&e.working_directory);
    let result = ShellExecuteW(
        owner,
        wide("open").as_ptr(),
        wide(&e.target).as_ptr(),
        wide(&e.arguments).as_ptr(),
        if e.working_directory.is_empty() {
            null()
        } else {
            directory.as_ptr()
        },
        SW_SHOWNORMAL,
    );
    result as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Opens Windows Notepad for manual smoke validation"]
    fn shell_launch_smoke() {
        unsafe {
            assert!(execute(
                &Entry {
                    target: std::env::var("PORTA_SMOKE_TARGET")
                        .unwrap_or_else(|_| r"C:\Windows\System32\notepad.exe".into()),
                    ..Default::default()
                },
                null_mut()
            ));
        }
    }
    #[test]
    fn shortcut_shell_roundtrip() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let result = (|| -> windows::core::Result<()> {
                let folder = std::env::current_dir().unwrap().join(".verification");
                std::fs::create_dir_all(&folder).unwrap();
                let path = folder.join("日本語 ショートカット.lnk");
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(PCWSTR(wide(r"C:\Windows\System32\notepad.exe").as_ptr()))?;
                link.SetArguments(PCWSTR(wide("\"日本語 ファイル.txt\"").as_ptr()))?;
                link.SetWorkingDirectory(PCWSTR(wide(r"C:\Windows").as_ptr()))?;
                let file: IPersistFile = link.cast()?;
                file.Save(PCWSTR(wide(&path.to_string_lossy()).as_ptr()), true)?;
                let e = import(&path.to_string_lossy()).unwrap();
                assert!(e.target.to_lowercase().ends_with("notepad.exe"));
                assert_eq!(e.arguments, "\"日本語 ファイル.txt\"");
                assert_eq!(e.working_directory, r"C:\Windows");
                let config_path = folder.join("roundtrip.json");
                let mut c = Config::default();
                c.entries.push(e);
                config::save(&config_path, &c).unwrap();
                let loaded = config::load(&config_path).unwrap();
                assert_eq!(loaded.entries[0].arguments, c.entries[0].arguments);
                Ok(())
            })();
            CoUninitialize();
            result.unwrap();
        }
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    use windows_sys::Win32::System::Memory::*;
    #[test]
    #[ignore = "Creates native manager controls; run separately with one test thread"]
    fn manager_flow_regression() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let folder = std::env::current_dir()
                .unwrap()
                .join(".verification/v011/flow");
            std::fs::create_dir_all(&folder).unwrap();
            let shortcut = folder.join("日本語ドラッグ.lnk");
            {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(PCWSTR(wide(r"C:\Windows\System32\notepad.exe").as_ptr()))
                    .unwrap();
                link.SetArguments(PCWSTR(wide("--original").as_ptr()))
                    .unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Save(PCWSTR(wide(&shortcut.to_string_lossy()).as_ptr()), true)
                    .unwrap();
            }
            let path = folder.join("config.json");
            let mut a = create_app(Config::default(), path.clone(), true, Some(96)).unwrap();
            build_manager(&mut a);
            let manager = a.manager;
            APP.with(|s| *s.borrow_mut() = Some(a));
            let mut names = wide(&shortcut.to_string_lossy());
            names.extend(wide(&folder.to_string_lossy()));
            names.push(0);
            let allocation = GlobalAlloc(
                GMEM_MOVEABLE | GMEM_ZEROINIT,
                size_of::<DROPFILES>() + names.len() * 2,
            );
            assert!(!allocation.is_null());
            let data = GlobalLock(allocation);
            assert!(!data.is_null());
            std::ptr::write(
                data as *mut DROPFILES,
                DROPFILES {
                    pFiles: size_of::<DROPFILES>() as u32,
                    pt: POINT { x: 0, y: 0 },
                    fNC: 0,
                    fWide: 1,
                },
            );
            std::ptr::copy_nonoverlapping(
                names.as_ptr(),
                (data as *mut u8).add(size_of::<DROPFILES>()) as *mut u16,
                names.len(),
            );
            GlobalUnlock(allocation);
            SendMessageW(manager, WM_DROPFILES, allocation as usize, 0);
            APP.with(|s| {
                let mut slot = s.borrow_mut();
                let a = slot.as_mut().unwrap();
                assert_eq!(a.config.entries.len(), 2);
                assert_eq!(a.config.entries[0].arguments, "--original");
                assert_eq!(a.config.entries[0].source_path, shortcut.to_string_lossy());
                select(a, Some(0));
                SetWindowTextW(handle(a, 120), wide("編集後の日本語").as_ptr());
                SetWindowTextW(handle(a, 122), wide("--edited").as_ptr());
                command(a, 103, 0);
                assert_eq!(a.config.entries[0].name, "編集後の日本語");
                command(a, 106, 0);
                assert_eq!(a.config.entries[1].arguments, "--edited");
                remove_entry(a, 1);
                assert_eq!(a.config.entries.len(), 1);
                assert!(shortcut.exists());
                for (id, value) in [(140, "40"), (141, "4"), (142, "56"), (143, "88")] {
                    SetWindowTextW(handle(a, id), wide(value).as_ptr());
                }
                command(a, 150, 0);
                let saved = config::load(&path).unwrap();
                assert_eq!(saved.launcher.icon_size, 40);
                assert_eq!(saved.launcher.opacity, 88);
                assert_eq!(saved.entries.len(), 1);
            });
            let a = APP.with(|s| s.borrow_mut().take().unwrap());
            destroy_app(a);
            CoUninitialize();
        }
    }
}
