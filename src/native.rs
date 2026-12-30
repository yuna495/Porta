use crate::{
    config::{self, Config, Entry, LauncherSettings, Rgb},
    graphics::{self as g, wide, Bitmap, Frame, Theme},
    i18n::{self, tr, Language, Text as T},
    icons,
    layout::{px, Grid, Insertion, PreviewTransform},
    reorder::{self, Drag},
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
    System::LibraryLoader::*,
    UI::{
        Controls::Dialogs::*, Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};
const TRAY: u32 = WM_APP + 1;
const SHOW_MANAGER: u32 = WM_APP + 2;
const CAPTURE: u32 = WM_APP + 3;
const CANCEL_CAPTURE: u32 = WM_APP + 4;
const NOTIFY_ERROR: u32 = WM_APP + 5;
const TRAY_RETRY: usize = 3;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const MOUSE_LEAVE: u32 = 0x02a3;
// The unmanifested system Common Controls v5 rejects TOOLINFO's newer reserved tail.
// Its V2 size also works with v6, and keeps native tooltips available on Windows 10.
const TOOL_INFO_SIZE: u32 = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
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
    popup_icons: Vec<Option<Rc<Bitmap>>>,
    preview: Option<Rc<Bitmap>>,
    selected: Option<usize>,
    grid: Grid,
    page: usize,
    hover: Option<usize>,
    dpi: u32,
    advanced: bool,
    appearance_open: bool,
    status: String,
    status_key: Option<T>,
    status_detail: Option<String>,
    language: Language,
    draft_grid: Grid,
    draft_icons: Vec<Option<Rc<Bitmap>>>,
    draft_style: LauncherSettings,
    preview_page: usize,
    preview_hover: Option<usize>,
    drag_from: Option<usize>,
    drag_point: Option<(i32, i32)>,
    insertion: Option<Insertion>,
    preview_zoom: i32,
    capturing: bool,
    input_frames: Vec<RECT>,
    popup_style: LauncherSettings,
    popup_dpi: u32,
    scroll: i32,
}
struct App {
    config: Config,
    path: PathBuf,
    manager: HWND,
    app_icons: crate::app_icon::AppIcons,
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
    tray_attempts: u8,
    tip_text: Vec<u16>,
    dpi: u32,
    advanced: bool,
    appearance_open: bool,
    hotkey_id: i32,
    hotkey_registered: bool,
    capturing: bool,
    capture_window: HWND,
    test_dpi: Option<u32>,
    scroll: i32,
    hook: HHOOK,
    draft: LauncherSettings,
    sources: Vec<Option<icons::Pixels>>,
    source_request: i32,
    draft_icons: Vec<Option<Rc<Bitmap>>>,
    draft_icon_size: i32,
    draft_grid: Grid,
    preview_page: usize,
    preview_hover: Option<usize>,
    drag: Option<Drag>,
    insertion: Option<Insertion>,
    manager_tooltip: HWND,
    manager_tips: Vec<Vec<u16>>,
    preview_tip_text: Vec<u16>,
}
unsafe fn message(owner: HWND, s: &str) {
    crate::dialog::show(owner, s, false);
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
fn important_error(key: T) -> bool {
    matches!(
        key,
        T::ReadOnly
            | T::SaveFailed
            | T::NeedNamePath
            | T::NeedIconIndex
            | T::InvalidHex
            | T::InvalidSettings
            | T::InvalidAppearance
            | T::ShortcutBusy
            | T::HotkeyUnavailable
            | T::CaptureFailed
            | T::ColorDialogFailed
            | T::TrayFailed
            | T::StartupFailed
    )
}
unsafe fn status(a: &App, s: &str) {
    let changed = VIEW.with(|v| v.borrow().status != s);
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.status = s.into();
        v.status_key = T::ALL.iter().copied().find(|k| tr(*k) == s);
        v.status_detail = None;
    });
    if changed
        && !cfg!(test)
        && IsWindowVisible(a.manager) != 0
        && VIEW.with(|v| v.borrow().status_key.is_some_and(important_error))
    {
        PostMessageW(a.manager, NOTIFY_ERROR, 0, 0);
    }
    InvalidateRect(a.manager, null(), 0);
}
unsafe fn status_error(a: &App, key: T, detail: &str) {
    status(a, &format!("{}: {detail}", tr(key)));
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.status_key = Some(key);
        v.status_detail = Some(detail.into());
    });
    if !cfg!(test) && IsWindowVisible(a.manager) != 0 {
        PostMessageW(a.manager, NOTIFY_ERROR, 0, 0);
    }
}
unsafe fn persist(a: &App) {
    if !a.writable {
        status(a, tr(T::ReadOnly));
        return;
    }
    match config::save(&a.path, &a.config) {
        Ok(()) => status(a, tr(T::Saved)),
        Err(e) => status_error(a, T::SaveFailed, &e),
    }
}
unsafe fn tray(hwnd: HWND, action: u32) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = GetPropW(hwnd, wide(crate::app_icon::TRAY_PROPERTY).as_ptr()) as HICON;
    let tip = wide(tr(T::TrayTip));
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
                format!("{} {key}", tr(T::Key))
            }
        }
    };
    parts.push(name);
    parts.join(" + ")
}
unsafe fn ensure_tray(hwnd: HWND) -> bool {
    // MODIFY succeeds for an existing icon, so repeated restoration never adds duplicates.
    if !tray(hwnd, NIM_MODIFY) && !tray(hwnd, NIM_ADD) {
        return false;
    }
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &n) != 0
}
unsafe fn restore_tray(a: &mut App, fresh: bool) -> bool {
    if let Ok(icons) = crate::app_icon::AppIcons::new(a.dpi, Some(&a.app_icons)) {
        icons.attach(a.manager);
        a.app_icons = icons;
    }
    restore_tray_with(a, fresh, ensure_tray)
}
unsafe fn restore_tray_with(a: &mut App, fresh: bool, register: unsafe fn(HWND) -> bool) -> bool {
    KillTimer(a.manager, TRAY_RETRY);
    if fresh {
        a.tray_attempts = 0;
    }
    if a.tray_attempts >= 3 {
        return false;
    }
    a.tray_attempts += 1;
    if register(a.manager) {
        a.tray_attempts = 0;
        return true;
    }
    if a.tray_attempts < 3 {
        SetTimer(a.manager, TRAY_RETRY, 1000, None);
    }
    status(a, tr(T::TrayFailed));
    false
}
fn settings_items(
    a: &App,
    state: &crate::startup::State,
    read_error: Option<&str>,
) -> Vec<crate::menu::Item> {
    use crate::menu::Item;
    let blocked = state.blocked || state.unknown_approval;
    let mut items = vec![Item::action(1, tr(T::LaunchAtSignIn)).checked(state.current && !blocked)];
    if read_error.is_some() || (blocked && state.current) {
        items[0].enabled = false;
    }
    if let Some(error) = read_error {
        items.push(Item::action(0, &format!("{}: {error}", tr(T::StartupFailed))).disabled());
    } else if blocked {
        items.push(
            Item::action(
                0,
                tr(if state.blocked {
                    T::StartupBlocked
                } else {
                    T::StartupUnknown
                }),
            )
            .disabled(),
        );
    }
    if state.registered && !state.current {
        items.push(Item::action(0, tr(T::StartupOldPath)).disabled());
    }
    if state.registered && (!state.current || blocked) {
        items.push(Item::action(2, tr(T::StartupRemove)));
    }
    items.push(Item::separator());
    items.push(Item::sub(
        tr(T::LanguageSetting),
        tr(if a.config.language == Language::Ja {
            T::Japanese
        } else {
            T::English
        }),
        vec![
            Item::action(152, tr(T::Japanese)).checked(a.config.language == Language::Ja),
            Item::action(153, tr(T::English)).checked(a.config.language == Language::En),
        ],
    ));
    items.push(
        Item::action(107, tr(T::HotkeySetting))
            .value(&hotkey_name(a.config.hotkey_modifiers, a.config.hotkey_key)),
    );
    let last_error = VIEW.with(|v| {
        let v = v.borrow();
        v.status_key
            .filter(|k| important_error(*k))
            .map(|_| v.status.clone())
    });
    if let Some(error) = last_error {
        items.push(Item::separator());
        items.push(Item::action(0, &error).disabled());
    }
    items
}
unsafe fn settings_menu(a: &mut App) {
    end_capture(a);
    let (state, read_error) = match crate::startup::state() {
        Ok(s) => (s, None),
        Err(e) => (
            crate::startup::State {
                registered: false,
                current: false,
                blocked: false,
                unknown_approval: true,
            },
            Some(e),
        ),
    };
    let items = settings_items(a, &state, read_error.as_deref());
    let mut rect: RECT = zeroed();
    GetWindowRect(handle(a, 157), &mut rect);
    let choice = crate::menu::show(a.manager, rect, items, a.dpi);
    if IsWindowVisible(a.manager) != 0 {
        SetFocus(handle(a, 157));
    }
    if choice == 0 {
        return;
    }
    if [107, 152, 153].contains(&choice) {
        command(a, choice as usize, 0);
        return;
    }
    // Re-read after the menu: another application may have changed Run while it was open.
    let result = crate::startup::state().and_then(|s| {
        if choice == 2 {
            crate::startup::set(false)
        } else if s.current && (s.blocked || s.unknown_approval) {
            Ok(s)
        } else {
            crate::startup::set(!s.current)
        }
    });
    match result {
        Ok(s) => status(
            a,
            tr(if !s.registered {
                T::StartupDisabled
            } else if s.blocked {
                T::StartupBlocked
            } else if s.unknown_approval {
                T::StartupUnknown
            } else if s.current {
                T::StartupEnabled
            } else {
                T::StartupDisabled
            }),
        ),
        Err(e) => {
            status_error(a, T::StartupFailed, &e);
        }
    }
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
unsafe extern "system" fn capture_window_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    let owner = GetWindow(hwnd, GW_OWNER);
    match msg {
        WM_CLOSE => {
            PostMessageW(owner, CANCEL_CAPTURE, 0, 0);
            return 0;
        }
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
            PostMessageW(owner, CANCEL_CAPTURE, 0, 0);
        }
        CAPTURE | CANCEL_CAPTURE | WM_COMMAND => {
            PostMessageW(owner, msg, w, l);
            return 0;
        }
        WM_DRAWITEM => {
            draw_item(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(w as HDC, g::MUTED);
            SetBkColor(w as HDC, g::PANEL);
            if let Some(b) = VIEW.with(|v| v.borrow().theme.as_ref().map(|t| t.panel)) {
                return b as isize;
            }
        }
        WM_ERASEBKGND => {
            let mut r: RECT = zeroed();
            GetClientRect(hwnd, &mut r);
            g::fill(w as HDC, r, g::PANEL);
            return 1;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}
unsafe fn open_capture_window(a: &mut App) -> bool {
    let instance = GetModuleHandleW(null());
    let class = wide("PortaHotkeySettings");
    let mut wc: WNDCLASSW = zeroed();
    wc.hInstance = instance;
    wc.lpszClassName = class.as_ptr();
    wc.lpfnWndProc = Some(capture_window_proc);
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    RegisterClassW(&wc);
    let mut r: RECT = zeroed();
    GetWindowRect(a.manager, &mut r);
    let width = px(420, a.dpi);
    let height = px(150, a.dpi);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        wide(tr(T::HotkeySetting)).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        r.left + (r.right - r.left - width) / 2,
        r.top + (r.bottom - r.top - height) / 2,
        width,
        height,
        a.manager,
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return false;
    }
    a.capture_window = hwnd;
    let dark: BOOL = 1;
    DwmSetWindowAttribute(
        hwnd,
        20,
        &dark as *const _ as *const _,
        size_of::<BOOL>() as u32,
    );
    let label = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        wide(tr(T::CaptureGuide)).as_ptr(),
        WS_CHILD | WS_VISIBLE,
        px(16, a.dpi),
        px(14, a.dpi),
        px(380, a.dpi),
        px(36, a.dpi),
        hwnd,
        null_mut(),
        instance,
        null(),
    );
    if let Some(font) = VIEW.with(|v| v.borrow().theme.as_ref().map(|t| t.normal)) {
        SendMessageW(label, WM_SETFONT, font as usize, 0);
    }
    SetParent(handle(a, 107), hwnd);
    SetWindowPos(
        handle(a, 107),
        null_mut(),
        px(16, a.dpi),
        px(60, a.dpi),
        px(380, a.dpi),
        px(32, a.dpi),
        SWP_NOZORDER | SWP_SHOWWINDOW,
    );
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(handle(a, 107));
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
    if !a.capture_window.is_null() {
        ShowWindow(h, SW_HIDE);
        SetParent(h, a.manager);
        let popup = a.capture_window;
        a.capture_window = null_mut();
        DestroyWindow(popup);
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
        status(a, tr(T::Cancelled));
        return;
    }
    if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].contains(&(key as u16)) {
        return;
    }
    if !a.writable {
        end_capture(a);
        status(a, tr(T::ReadOnly));
        return;
    }
    let ok = register_hotkey(a, mods, key);
    end_capture(a);
    if ok {
        persist(a)
    } else {
        status(a, tr(T::ShortcutBusy));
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
    a.draft = a.config.launcher.clone();
    a.preview_page = 0;
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.theme = Some(Theme::new(a.dpi));
        v.dpi = a.dpi;
        v.language = a.config.language;
    });
    for (id, key) in [
        (101, T::AddFile),
        (108, T::AddFolder),
        (103, T::Save),
        (104, T::Delete),
        (109, T::DetailsClosed),
        (150, T::Apply),
        (190, T::AppearanceClosed),
        (191, T::ResetAppearance),
        (192, T::BorderOff),
    ] {
        create_control(a, id, "BUTTON", tr(key), WS_TABSTOP | BS_OWNERDRAW as u32);
    }
    for (id, title) in [(107, ""), (157, "⚙"), (154, "‹"), (155, "›")] {
        create_control(a, id, "BUTTON", title, WS_TABSTOP | BS_OWNERDRAW as u32);
    }
    for (i, key) in [
        T::Name,
        T::Target,
        T::Arguments,
        T::WorkDirectory,
        T::IconPath,
        T::IconIndex,
        T::IconSize,
        T::Columns,
        T::CellSize,
        T::Opacity,
    ]
    .iter()
    .enumerate()
    {
        let id = if i < 6 { 120 + i } else { 140 + i - 6 };
        let label = if i < 6 { 300 + i } else { 310 + i - 6 };
        create_control(a, label, "STATIC", tr(*key), 0);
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
    for i in 0..8 {
        create_control(
            a,
            170 + i,
            "BUTTON",
            if i % 2 == 0 { "−" } else { "+" },
            WS_TABSTOP | BS_OWNERDRAW as u32,
        );
    }
    create_control(
        a,
        351,
        "STATIC",
        "",
        2 | 0x0100, /* SS_RIGHT | SS_NOTIFY */
    );
    create_control(
        a,
        352,
        "STATIC",
        "",
        2 | 0x0100, /* SS_RIGHT | SS_NOTIFY */
    );
    let small = VIEW.with(|v| v.borrow().theme.as_ref().unwrap().small);
    SendMessageW(handle(a, 351), WM_SETFONT, small as usize, 0);
    SendMessageW(handle(a, 352), WM_SETFONT, small as usize, 0);
    create_control(a, 160, "PortaPreview", "", WS_TABSTOP);
    DragAcceptFiles(handle(a, 160), 1);
    for (i, key) in [
        T::BackgroundColor,
        T::HoverColor,
        T::BorderColor,
        T::CornerRadius,
        T::Padding,
        T::HoverRadius,
    ]
    .iter()
    .enumerate()
    {
        create_control(a, 320 + i, "STATIC", tr(*key), 0);
        let id = if i < 3 { 196 + i } else { 210 + i - 3 };
        create_control(
            a,
            id,
            "EDIT",
            "",
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | if i >= 3 { ES_NUMBER as u32 } else { 0 },
        );
        SendMessageW(
            handle(a, id),
            EM_SETLIMITTEXT,
            if i < 3 { 16 } else { 3 },
            0,
        );
    }
    for i in 0..3 {
        create_control(
            a,
            193 + i,
            "BUTTON",
            tr([T::BackgroundColor, T::HoverColor, T::BorderColor][i]),
            WS_TABSTOP | BS_OWNERDRAW as u32,
        );
    }
    for i in 0..6 {
        create_control(
            a,
            220 + i,
            "BUTTON",
            if i % 2 == 0 { "−" } else { "+" },
            WS_TABSTOP | BS_OWNERDRAW as u32,
        );
    }
    write_settings(a);
    localize(a);
    layout_manager(a);
    refresh(a);
    status(a, tr(T::Idle));
}
unsafe fn write_settings(a: &App) {
    write_basic_settings(a);
    for (id, color) in [
        (196, a.draft.background_color),
        (197, a.draft.hover_color),
        (198, a.draft.border_color),
    ] {
        SetWindowTextW(handle(a, id), wide(&color.hex()).as_ptr());
    }
    for (id, value) in [
        (210, a.draft.corner_radius),
        (211, a.draft.padding),
        (212, a.draft.hover_radius),
    ] {
        SetWindowTextW(handle(a, id), wide(&value.to_string()).as_ptr());
    }
    sync_appearance_controls(a);
}
unsafe fn write_basic_settings(a: &App) {
    for (id, value) in [
        (140, a.draft.icon_size),
        (141, a.draft.max_columns),
        (142, a.draft.cell_size),
        (143, a.draft.opacity),
    ] {
        SetWindowTextW(handle(a, id), wide(&value.to_string()).as_ptr());
    }
}
fn appearance_controls() -> &'static [usize] {
    &[
        191, 192, 193, 194, 195, 196, 197, 198, 210, 211, 212, 220, 221, 222, 223, 224, 225, 320,
        321, 322, 323, 324, 325,
    ]
}
unsafe fn sync_appearance_controls(a: &App) {
    SetWindowTextW(
        handle(a, 190),
        wide(tr(if a.appearance_open {
            T::AppearanceOpen
        } else {
            T::AppearanceClosed
        }))
        .as_ptr(),
    );
    SetWindowTextW(
        handle(a, 192),
        wide(tr(if a.draft.border_enabled {
            T::BorderOn
        } else {
            T::BorderOff
        }))
        .as_ptr(),
    );
    for id in [195, 198] {
        EnableWindow(handle(a, id), a.draft.border_enabled as i32);
        InvalidateRect(handle(a, id), null(), 0);
    }
}
unsafe fn colors_valid(a: &App) -> bool {
    [196, 197]
        .into_iter()
        .chain(a.draft.border_enabled.then_some(198))
        .all(|id| Rgb::parse_hex(&text(handle(a, id))).is_some())
}
unsafe fn choose_color(a: &mut App, id: usize) {
    end_capture(a);
    a.preview_hover = None;
    update_preview_tip(a);
    let color = match id {
        193 => a.draft.background_color,
        194 => a.draft.hover_color,
        _ => a.draft.border_color,
    };
    let mut custom = [0xffffffu32; 16];
    let mut dialog: CHOOSECOLORW = zeroed();
    dialog.lStructSize = size_of::<CHOOSECOLORW>() as u32;
    dialog.hwndOwner = a.manager;
    dialog.rgbResult = g::rgb(color.0);
    dialog.lpCustColors = custom.as_mut_ptr();
    dialog.Flags = CC_RGBINIT | CC_FULLOPEN;
    if ChooseColorW(&mut dialog) != 0 {
        let value = Rgb(g::rgb(dialog.rgbResult));
        SetWindowTextW(handle(a, id + 3), wide(&value.hex()).as_ptr());
        edit_settings(a);
    } else if CommDlgExtendedError() != 0 {
        status(a, tr(T::ColorDialogFailed));
    }
}
unsafe fn localize(a: &mut App) {
    i18n::set(a.config.language);
    VIEW.with(|v| v.borrow_mut().language = a.config.language);
    SetWindowTextW(a.manager, wide(tr(T::ManagerTitle)).as_ptr());
    for (id, key) in [
        (101, T::AddFile),
        (108, T::AddFolder),
        (103, T::Save),
        (104, T::Delete),
        (150, T::Apply),
        (300, T::Name),
        (301, T::Target),
        (302, T::Arguments),
        (303, T::WorkDirectory),
        (304, T::IconPath),
        (305, T::IconIndex),
        (310, T::IconSize),
        (311, T::Columns),
        (312, T::CellSize),
        (313, T::Opacity),
        (193, T::BackgroundColor),
        (194, T::HoverColor),
        (195, T::BorderColor),
        (191, T::ResetAppearance),
        (320, T::BackgroundColor),
        (321, T::HoverColor),
        (322, T::BorderColor),
        (323, T::CornerRadius),
        (324, T::Padding),
        (325, T::HoverRadius),
    ] {
        SetWindowTextW(handle(a, id), wide(tr(key)).as_ptr());
    }
    SetWindowTextW(
        handle(a, 109),
        wide(tr(if a.advanced {
            T::DetailsOpen
        } else {
            T::DetailsClosed
        }))
        .as_ptr(),
    );
    sync_appearance_controls(a);
    let key_name = if a.capturing {
        tr(T::CaptureWaiting).to_string()
    } else {
        hotkey_name(a.config.hotkey_modifiers, a.config.hotkey_key)
    };
    SetWindowTextW(handle(a, 107), wide(&key_name).as_ptr());
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        let key = v.status_key.unwrap_or(T::Idle);
        let value = if let Some(detail) = &v.status_detail {
            format!("{}: {detail}", tr(key))
        } else {
            tr(key).into()
        };
        v.status = value.clone();
        v.status_key = Some(key);
        value
    });
    SetWindowTextW(handle(a, 157), wide("⚙").as_ptr());
    manager_tips(a);
    tray(a.manager, NIM_MODIFY);
    InvalidateRect(a.manager, null(), 0);
    InvalidateRect(handle(a, 160), null(), 0);
}
unsafe fn manager_tips(a: &mut App) {
    if !a.manager_tooltip.is_null() {
        DestroyWindow(a.manager_tooltip);
        a.manager_tooltip = null_mut();
    }
    a.manager_tips.clear();
    if a.controls.is_empty() {
        return;
    }
    let tip = CreateWindowExW(
        WS_EX_TOPMOST,
        wide("tooltips_class32").as_ptr(),
        null(),
        WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
        0,
        0,
        0,
        0,
        a.manager,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    a.manager_tooltip = tip;
    SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, px(420, a.dpi) as isize);
    for (id, key) in [
        (157, T::AppSettings),
        (160, T::PreviewHelp),
        (351, T::ZoomHint),
        (352, T::PageHint),
        (154, T::PreviousPage),
        (155, T::NextPage),
    ] {
        a.manager_tips.push(wide(tr(key)));
        let mut ti: TTTOOLINFOW = zeroed();
        ti.cbSize = TOOL_INFO_SIZE;
        ti.uFlags = TTF_IDISHWND
            | if id == 160 {
                TTF_TRACK | TTF_ABSOLUTE
            } else {
                TTF_SUBCLASS
            };
        ti.hwnd = a.manager;
        ti.uId = handle(a, id) as usize;
        ti.lpszText = if id == 160 {
            a.preview_tip_text = wide(
                a.preview_hover
                    .and_then(|i| a.config.entries.get(i))
                    .map(|e| e.name.as_str())
                    .unwrap_or(tr(T::PreviewHelp)),
            );
            a.preview_tip_text.as_mut_ptr()
        } else {
            a.manager_tips.last_mut().unwrap().as_mut_ptr()
        };
        SendMessageW(tip, TTM_ADDTOOLW, 0, &ti as *const _ as isize);
    }
}
unsafe fn layout_manager(a: &mut App) {
    if a.controls.is_empty() {
        return;
    }
    // A moved/scaled grid invalidates the last hover hit and its screen position.
    a.preview_hover = None;
    VIEW.with(|v| v.borrow_mut().preview_hover = None);
    update_preview_tip(a);
    let mut r: RECT = zeroed();
    GetClientRect(a.manager, &mut r);
    let actual_h = r.bottom * 96 / a.dpi as i32;
    let w = r.right * 96 / a.dpi as i32;
    let multi_page = preview_pages(a) > 1;
    let layout = crate::manager_layout::ManagerLayout::new(
        w,
        actual_h,
        a.advanced,
        a.selected.is_some(),
        multi_page,
        a.appearance_open,
    );
    a.scroll = a.scroll.clamp(0, (layout.content_height - actual_h).max(0));
    let si = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: layout.content_height.max(actual_h) - 1,
        nPage: actual_h.max(1) as u32,
        nPos: a.scroll,
        nTrackPos: 0,
    };
    SetScrollInfo(a.manager, SB_VERT, &si, 1);
    // Showing/hiding the nonclient scrollbar changes the usable width synchronously.
    GetClientRect(a.manager, &mut r);
    let layout = crate::manager_layout::ManagerLayout::new(
        r.right * 96 / a.dpi as i32,
        actual_h,
        a.advanced,
        a.selected.is_some(),
        multi_page,
        a.appearance_open,
    );
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.dpi = a.dpi;
        v.advanced = a.advanced;
        v.appearance_open = a.appearance_open;
        v.scroll = a.scroll;
        v.input_frames = layout
            .frames
            .iter()
            .map(|r| {
                g::rect(
                    px(r.x, a.dpi),
                    px(r.y, a.dpi),
                    px(r.w, a.dpi),
                    px(r.h, a.dpi),
                )
            })
            .collect();
    });
    for (id, r, fixed) in layout.controls {
        let y = if fixed { r.y } else { r.y - a.scroll };
        let advanced = ![122, 123, 124, 125, 302, 303, 304, 305].contains(&id) || a.advanced;
        let detail =
            (120..126).contains(&id) || (300..306).contains(&id) || [103, 104, 109].contains(&id);
        let pager = ![154, 155].contains(&id) || multi_page;
        let appearance = !appearance_controls().contains(&id) || a.appearance_open;
        let visible = appearance
            && advanced
            && pager
            && (!detail || a.selected.is_some())
            && (fixed || y >= 12);
        SetWindowPos(
            handle(a, id),
            null_mut(),
            px(r.x, a.dpi),
            px(y, a.dpi),
            px(r.w.max(1), a.dpi),
            px(r.h, a.dpi),
            SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_NOREDRAW
                | if visible {
                    SWP_SHOWWINDOW
                } else {
                    SWP_HIDEWINDOW
                },
        );
    }
    if !a.capturing {
        ShowWindow(handle(a, 107), SW_HIDE);
    }
    update_preview_caption(a);
    // A full subtree invalidation prevents Win32's valid-pixel copies from leaving
    // moved owner-drawn controls or a previous preview behind after scrolling.
    RedrawWindow(
        a.manager,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
}
unsafe fn ensure_sources(a: &mut App) {
    let request = px(64, a.dpi);
    if a.source_request == request && a.sources.len() == a.config.entries.len() {
        return;
    }
    a.sources = a
        .config
        .entries
        .iter()
        .map(|e| icons::load(e, request))
        .collect();
    a.source_request = request;
}
unsafe fn derived_icons(a: &App, size: i32) -> Vec<Option<Rc<Bitmap>>> {
    a.sources
        .iter()
        .map(|p| p.as_ref().and_then(|p| p.fit(size as usize).bitmap()))
        .collect()
}
unsafe fn ensure_icons(a: &mut App, size: i32) {
    if !a.cache_dirty && a.cache_size == size {
        return;
    }
    a.icons = if !a.sources.is_empty()
        && a.sources.len() == a.config.entries.len()
        && a.source_request >= size
    {
        derived_icons(a, size)
    } else {
        a.config
            .entries
            .iter()
            .map(|e| icons::load(e, size).and_then(|p| p.bitmap()))
            .collect()
    };
    a.cache_size = size;
    a.cache_dirty = false;
    VIEW.with(|v| v.borrow_mut().popup_icons = a.icons.clone());
}
unsafe fn preview_grid(a: &App) -> Grid {
    let mut monitor: MONITORINFO = zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromWindow(a.manager, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    );
    Grid::new(
        &a.draft,
        a.config.entries.len(),
        a.dpi,
        monitor.rcWork.right - monitor.rcWork.left,
        monitor.rcWork.bottom - monitor.rcWork.top,
    )
}
unsafe fn preview_transform(a: &App) -> PreviewTransform {
    let mut r: RECT = zeroed();
    GetClientRect(handle(a, 160), &mut r);
    PreviewTransform::fit(a.draft_grid, r.right, r.bottom, px(8, a.dpi))
}
fn preview_pages(a: &App) -> usize {
    a.config
        .entries
        .len()
        .max(1)
        .div_ceil(a.draft_grid.capacity().max(1))
}
unsafe fn update_preview_caption(a: &App) {
    if a.controls.is_empty() {
        return;
    }
    let pages = preview_pages(a);
    let zoom = preview_transform(a).percent();
    SetWindowTextW(handle(a, 351), wide(&format!("{zoom}%")).as_ptr());
    SetWindowTextW(
        handle(a, 352),
        wide(&format!("{}/{}", a.preview_page + 1, pages)).as_ptr(),
    );
    let multi = pages > 1;
    ShowWindow(handle(a, 154), if multi { SW_SHOW } else { SW_HIDE });
    ShowWindow(handle(a, 155), if multi { SW_SHOW } else { SW_HIDE });
    EnableWindow(handle(a, 154), (a.preview_page > 0) as i32);
    EnableWindow(handle(a, 155), (a.preview_page + 1 < pages) as i32);
    VIEW.with(|v| v.borrow_mut().preview_zoom = zoom);
}
unsafe fn update_preview(a: &mut App) {
    if a.controls.is_empty() {
        return;
    }
    let was_multi = preview_pages(a) > 1;
    ensure_sources(a);
    let size = px(a.draft.icon_size as i32, a.dpi);
    if a.draft_icon_size != size || a.draft_icons.len() != a.config.entries.len() {
        a.draft_icons = if !a.cache_dirty && a.cache_size == size {
            a.icons.clone()
        } else {
            derived_icons(a, size)
        };
        a.draft_icon_size = size;
    }
    a.draft_grid = preview_grid(a);
    let max = a.config.entries.len().saturating_sub(1) / a.draft_grid.capacity().max(1);
    a.preview_page = a.preview_page.min(max);
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.draft_grid = a.draft_grid;
        v.draft_icons = a.draft_icons.clone();
        v.draft_style = a.draft.clone();
        v.preview_page = a.preview_page;
        v.preview_hover = a.preview_hover;
    });
    update_preview_caption(a);
    if was_multi != (preview_pages(a) > 1) {
        layout_manager(a);
    }
    for id in 193..196 {
        InvalidateRect(handle(a, id), null(), 0);
    }
    InvalidateRect(handle(a, 160), null(), 0);
}
unsafe fn read_settings(a: &App) -> Option<LauncherSettings> {
    let v: Option<Vec<u32>> = (140..144)
        .map(|i| text(handle(a, i)).parse().ok())
        .collect();
    let v = v?;
    let mut settings = LauncherSettings {
        icon_size: v[0],
        max_columns: v[1],
        cell_size: v[2],
        opacity: v[3],
        ..a.draft.clone()
    };
    for (id, slot) in [
        (196, &mut settings.background_color),
        (197, &mut settings.hover_color),
        (198, &mut settings.border_color),
    ] {
        if let Some(c) = Rgb::parse_hex(&text(handle(a, id))) {
            *slot = c;
        }
    }
    settings.corner_radius = text(handle(a, 210)).parse().ok()?;
    settings.padding = text(handle(a, 211)).parse().ok()?;
    settings.hover_radius = text(handle(a, 212)).parse().ok()?;
    settings.valid().then_some(settings)
}
unsafe fn edit_settings(a: &mut App) {
    if let Some(settings) = read_settings(a) {
        a.draft = settings;
        a.preview_hover = None;
        update_preview_tip(a);
        update_preview(a);
        status(
            a,
            tr(if colors_valid(a) {
                T::DraftHint
            } else {
                T::InvalidHex
            }),
        );
    }
}
unsafe fn refresh(a: &mut App) {
    if !a.controls.is_empty() {
        a.preview_hover = None;
        update_preview_tip(a);
        ensure_sources(a);
        ensure_icons(a, px(a.config.launcher.icon_size as i32, a.dpi));
        VIEW.with(|v| {
            v.borrow_mut().names = a.config.entries.iter().map(|e| e.name.clone()).collect()
        });
        let selected = a
            .selected
            .unwrap_or(0)
            .min(a.config.entries.len().saturating_sub(1));
        a.draft_icons.clear();
        a.draft_icon_size = 0;
        update_preview(a);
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
    a.selected = index.filter(|&i| i < a.config.entries.len());
    let index = a.selected;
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
        .and_then(|i| a.sources.get(i))
        .and_then(|p| p.as_ref())
        .and_then(|p| p.fit(px(40, a.dpi) as usize).bitmap());
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.preview = preview;
        v.selected = index;
    });
    if let Some(i) = index {
        a.preview_page = i / a.draft_grid.capacity().max(1);
        update_preview(a);
    }
    layout_manager(a);
    InvalidateRect(handle(a, 160), null(), 0);
}
unsafe fn hide_popup(a: &mut App) {
    KillTimer(a.popup, 1);
    SendMessageW(a.tooltip, TTM_POP, 0, 0);
    ShowWindow(a.popup, SW_HIDE);
    a.hover = None;
}
unsafe fn hide_manager(a: &mut App) {
    cancel_drag(a, false);
    end_capture(a);
    ShowWindow(a.manager, SW_HIDE);
    if !a.manager_tooltip.is_null() {
        DestroyWindow(a.manager_tooltip);
        a.manager_tooltip = null_mut();
    }
    a.manager_tips.clear();
    for (_, h) in std::mem::take(&mut a.controls) {
        DestroyWindow(h);
    }
    a.sources.clear();
    a.sources.shrink_to_fit();
    a.source_request = 0;
    a.draft_icons.clear();
    a.draft_icons.shrink_to_fit();
    a.draft_icon_size = 0;
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.preview = None;
        v.draft_icons.clear();
        v.draft_icons.shrink_to_fit();
        v.theme = None;
        v.input_frames.clear();
        v.drag_from = None;
        v.insertion = None;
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
        v.popup_style = a.config.launcher.clone();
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
    let first = a.config.entries.len();
    let mut failed = vec![];
    for path in paths {
        match import(&path) {
            Ok(e) => a.config.entries.push(e),
            Err(e) => failed.push(e),
        }
    }
    a.selected = (a.config.entries.len() > first)
        .then_some(first)
        .or(a.selected);
    a.cache_dirty = true;
    a.sources.clear();
    a.source_request = 0;
    a.draft_icon_size = 0;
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
    a.sources.clear();
    a.source_request = 0;
    a.draft_icon_size = 0;
    a.selected = (!a.config.entries.is_empty())
        .then_some(index.min(a.config.entries.len().saturating_sub(1)));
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
            let h = r.bottom * 96 / dpi as i32;
            let multi_page = v
                .names
                .len()
                .max(1)
                .div_ceil(v.draft_grid.capacity().max(1))
                > 1;
            let m = crate::manager_layout::ManagerLayout::new(
                w,
                h,
                v.advanced,
                v.selected.is_some(),
                multi_page,
                v.appearance_open,
            );
            let label = |key| v.language.text(key);
            g::fill(dc, r, g::BG);
            let saved = SaveDC(dc);
            IntersectClipRect(dc, 0, s(12), r.right, r.bottom);
            SetViewportOrgEx(dc, 0, -s(v.scroll), null_mut());
            for panel in [m.editor, m.launcher] {
                g::rounded(
                    dc,
                    g::rect(s(panel.x), s(panel.y), s(panel.w), s(panel.h)),
                    g::PANEL,
                    g::PANEL,
                    s(10),
                );
            }
            if v.selected.is_some() {
                if let Some(icon) = &v.preview {
                    icon.draw(
                        dc,
                        s(m.icon.x) + (s(m.icon.w) - icon.width) / 2,
                        s(m.icon.y) + (s(m.icon.h) - icon.height) / 2,
                    );
                } else {
                    g::rounded(
                        dc,
                        g::rect(s(m.icon.x), s(m.icon.y), s(m.icon.w), s(m.icon.h)),
                        g::INPUT,
                        g::BORDER,
                        s(6),
                    );
                }
            } else {
                g::label(
                    dc,
                    t.normal,
                    label(T::SelectOrAdd),
                    g::rect(s(32), s(m.editor.y + 20), s(w - 64), s(44)),
                    g::MUTED,
                    DT_CENTER | DT_VCENTER | DT_WORDBREAK,
                );
            }
            for frame in &v.input_frames {
                if v.selected.is_none() && frame.top >= s(m.editor.y) {
                    continue;
                }
                g::rounded(dc, *frame, g::INPUT, g::BORDER, s(5));
            }
            g::label(
                dc,
                t.heading,
                label(T::Launcher),
                g::rect(s(32), s(27), s(w - 360), s(22)),
                g::TEXT,
                DT_SINGLELINE,
            );
            let right_reserved = if multi_page { 204 } else { 140 };
            g::label(
                dc,
                t.small,
                label(T::PreviewHint),
                g::rect(
                    s(32),
                    s(m.canvas.y + m.canvas.h + 12),
                    s((w - 32 - right_reserved).max(80)),
                    s(28),
                ),
                g::MUTED,
                DT_LEFT | DT_WORDBREAK,
            );
            RestoreDC(dc, saved);
        });
    }
    EndPaint(hwnd, &ps);
}
unsafe fn draw_preview(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let target = BeginPaint(hwnd, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    if let Some(frame) = Frame::new(target, r.right, r.bottom) {
        let dc = frame.dc;
        VIEW.with(|v| {
            let v = v.borrow();
            let tile = px(12, v.dpi).max(1);
            let dark = CreateSolidBrush(g::rgb(0x292c33));
            let light = CreateSolidBrush(g::rgb(0x363a44));
            let mut y = 0;
            while y < r.bottom {
                let mut x = 0;
                while x < r.right {
                    FillRect(
                        dc,
                        &g::rect(x, y, tile, tile),
                        if (x / tile + y / tile) % 2 == 0 {
                            dark
                        } else {
                            light
                        },
                    );
                    x += tile;
                }
                y += tile;
            }
            DeleteObject(dark);
            DeleteObject(light);
            if v.names.is_empty() {
                if let Some(t) = &v.theme {
                    g::label(
                        dc,
                        t.small,
                        v.language.text(T::EmptyPreview),
                        r,
                        g::MUTED,
                        DT_CENTER | DT_VCENTER | DT_WORDBREAK,
                    );
                }
                return;
            }
            let grid = v.draft_grid;
            let transform = PreviewTransform::fit(grid, r.right, r.bottom, px(8, v.dpi));
            let hover = v.drag_from.or(v.preview_hover);
            let pixels = crate::scene::render(
                grid,
                &v.draft_icons,
                v.preview_page,
                hover,
                &v.draft_style,
                v.dpi,
            );
            let image = pixels.fit(transform.width.max(transform.height) as usize);
            if let Some(bitmap) = image.bitmap() {
                bitmap.draw(dc, transform.x, transform.y);
            }
            // Management-only selection. The shared scene and the real launcher have no selection decoration.
            if let Some(index) = v.selected {
                let start = v.preview_page * grid.capacity();
                if index >= start && index < start + grid.capacity() {
                    let n = index - start;
                    let (x, y) = transform.screen(
                        grid.pad + (n % grid.columns) as i32 * grid.cell,
                        grid.pad + (n / grid.columns) as i32 * grid.cell,
                    );
                    let (ex, ey) = transform.screen(
                        grid.pad + (n % grid.columns + 1) as i32 * grid.cell,
                        grid.pad + (n / grid.columns + 1) as i32 * grid.cell,
                    );
                    g::outline(
                        dc,
                        g::rect(x + 1, y + 1, (ex - x - 2).max(1), (ey - y - 2).max(1)),
                        g::ACCENT,
                        px(6, v.dpi),
                        1,
                    );
                }
            }
            if let Some(from) = v.drag_from {
                let start = v.preview_page * grid.capacity();
                if from >= start && from < start + grid.capacity() {
                    let local = from - start;
                    let (x, y) = transform.screen(
                        grid.pad + (local % grid.columns) as i32 * grid.cell,
                        grid.pad + (local / grid.columns) as i32 * grid.cell,
                    );
                    let (endx, endy) = transform.screen(
                        grid.pad + (local % grid.columns + 1) as i32 * grid.cell,
                        grid.pad + (local / grid.columns + 1) as i32 * grid.cell,
                    );
                    g::outline(
                        dc,
                        g::rect(x + 1, y + 1, (endx - x - 2).max(1), (endy - y - 2).max(1)),
                        g::ACCENT,
                        px(5, v.dpi),
                        2,
                    );
                }
            }
            if let (Some(from), Some(point)) = (v.drag_from, v.drag_point) {
                if let Some(Some(icon)) = v.draft_icons.get(from) {
                    let source = icons::Pixels {
                        width: icon.width as usize,
                        height: icon.height as usize,
                        bytes: icon.pixels().to_vec(),
                    };
                    let mut ghost = source.fit(
                        (icon.width.max(icon.height) * transform.width / grid.width.max(1)).max(1)
                            as usize,
                    );
                    for byte in &mut ghost.bytes {
                        *byte = (*byte as u32 * 180 / 255) as u8;
                    }
                    if let Some(bitmap) = ghost.bitmap() {
                        bitmap.draw(dc, point.0 - bitmap.width / 2, point.1 - bitmap.height / 2);
                    }
                }
            }
            if let Some(insert) = v.insertion.filter(|i| i.height > 0) {
                let (x, y) = transform.screen(insert.x, insert.y);
                let (_, bottom) = transform.screen(insert.x, insert.y + insert.height);
                g::fill(dc, g::rect(x - 1, y, 3, (bottom - y).max(2)), g::ACCENT);
                g::fill(dc, g::rect(x - 4, y, 9, 3), g::ACCENT);
                g::fill(dc, g::rect(x - 4, bottom - 3, 9, 3), g::ACCENT);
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
    let pixels = VIEW
        .with(|v| {
            let v = v.borrow();
            crate::scene::render(
                v.grid,
                &v.popup_icons,
                v.page,
                v.hover,
                &v.popup_style,
                v.popup_dpi,
            )
        })
        .bytes;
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
        g::fill(dc, r, g::PANEL);
        let disabled = item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let hovered = !GetPropW(item.hwndItem, wide("PortaHover").as_ptr()).is_null();
        if (193..=195).contains(&item.CtlID) {
            let color = match item.CtlID {
                193 => v.draft_style.background_color,
                194 => v.draft_style.hover_color,
                _ => v.draft_style.border_color,
            };
            g::rounded(
                dc,
                r,
                if disabled { g::SELECT } else { g::rgb(color.0) },
                if item.itemState & ODS_FOCUS != 0 {
                    g::ACCENT
                } else {
                    g::BORDER
                },
                s(5),
            );
            return;
        }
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
    let filter = wide(tr(T::FileFilter));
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
    let title = wide(tr(T::FolderPicker));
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
        181 => focus_details(a),
        103 => {
            if !a.writable {
                persist(a);
                return;
            }
            if let Some(i) = a.selected {
                let name = text(handle(a, 120));
                let target = text(handle(a, 121));
                if name.trim().is_empty() || target.trim().is_empty() {
                    status(a, tr(T::NeedNamePath));
                    return;
                }
                let icon_number = text(handle(a, 125));
                let Ok(index) = icon_number.parse::<i32>() else {
                    status(a, tr(T::NeedIconIndex));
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
                a.sources.clear();
                a.source_request = 0;
                a.draft_icon_size = 0;
                refresh(a);
                persist(a);
            } else {
                status(a, tr(T::NeedSelection));
            }
        }
        104 => {
            if !a.writable {
                persist(a);
                return;
            }
            if let Some(i) = a.selected {
                if crate::dialog::show(a.manager, tr(T::DeleteConfirm), true) {
                    remove_entry(a, i);
                }
            }
        }
        109 => {
            a.advanced = !a.advanced;
            SetWindowTextW(
                handle(a, 109),
                wide(if a.advanced {
                    tr(T::DetailsOpen)
                } else {
                    tr(T::DetailsClosed)
                })
                .as_ptr(),
            );
            layout_manager(a);
        }
        157 => settings_menu(a),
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
                status(a, tr(T::CaptureFailed));
                return;
            }
            a.capturing = true;
            SetPropW(
                handle(a, 107),
                wide("PortaCapture").as_ptr(),
                1usize as HANDLE,
            );
            SetWindowTextW(handle(a, 107), wide(tr(T::CaptureWaiting)).as_ptr());
            VIEW.with(|v| v.borrow_mut().capturing = true);
            if !open_capture_window(a) {
                end_capture(a);
                status(a, tr(T::CaptureFailed));
            } else {
                status(a, tr(T::CaptureGuide));
            }
        }
        140..=143 | 196..=198 | 210..=212 if notification == EN_CHANGE as usize => edit_settings(a),
        190 => {
            a.appearance_open = !a.appearance_open;
            sync_appearance_controls(a);
            layout_manager(a);
        }
        191 => {
            a.draft = LauncherSettings::default();
            write_settings(a);
            update_preview(a);
            layout_manager(a);
            status(a, tr(T::DraftHint));
        }
        192 => {
            a.draft.border_enabled = !a.draft.border_enabled;
            sync_appearance_controls(a);
            edit_settings(a);
            update_preview(a);
        }
        193..=195 => choose_color(a, id),
        220..=225 => {
            let index = (id - 220) / 2;
            let control = 210 + index;
            let last = [a.draft.corner_radius, a.draft.padding, a.draft.hover_radius][index];
            let value = text(handle(a, control)).parse::<u32>().unwrap_or(last);
            let value = if id % 2 == 0 {
                value.saturating_sub(1)
            } else {
                value.saturating_add(1)
            }
            .min(if index == 2 { 24 } else { 32 });
            SetWindowTextW(handle(a, control), wide(&value.to_string()).as_ptr());
            edit_settings(a);
        }
        150 => {
            if !a.writable {
                persist(a);
                return;
            }
            if !colors_valid(a) {
                status(a, tr(T::InvalidHex));
                return;
            }
            let Some(settings) = read_settings(a) else {
                let extra_valid = [(210, 32), (211, 32), (212, 24)]
                    .iter()
                    .all(|(id, max)| text(handle(a, *id)).parse::<u32>().is_ok_and(|v| v <= *max));
                status(
                    a,
                    tr(if extra_valid {
                        T::InvalidSettings
                    } else {
                        T::InvalidAppearance
                    }),
                );
                return;
            };
            a.draft = settings.clone();
            update_preview(a);
            a.config.launcher = settings;
            a.icons = a.draft_icons.clone();
            a.cache_size = a.draft_icon_size;
            a.cache_dirty = false;
            VIEW.with(|v| v.borrow_mut().popup_icons = a.icons.clone());
            if IsWindowVisible(a.popup) != 0 {
                hide_popup(a);
                toggle(a);
            }
            persist(a);
        }
        152 => change_language(a, Language::Ja),
        153 => change_language(a, Language::En),
        154 => change_page(a, -1),
        155 => change_page(a, 1),
        170..=177 => {
            let index = (id - 170) / 2;
            let mut values = [
                a.draft.icon_size,
                a.draft.max_columns,
                a.draft.cell_size,
                a.draft.opacity,
            ];
            let step = [4, 1, 4, 5][index];
            values[index] = if id % 2 == 0 {
                values[index].saturating_sub(step)
            } else {
                values[index] + step
            };
            a.draft = LauncherSettings {
                icon_size: values[0],
                max_columns: values[1],
                cell_size: values[2],
                opacity: values[3],
                ..a.draft.clone()
            };
            a.draft.normalize();
            write_basic_settings(a);
            update_preview(a);
            status(a, tr(T::DraftHint));
        }
        _ => (),
    }
}
unsafe fn sync_dpi(a: &mut App, dpi: u32) {
    if let Ok(icons) = crate::app_icon::AppIcons::new(a.test_dpi.unwrap_or(dpi), Some(&a.app_icons))
    {
        icons.attach(a.manager);
        a.app_icons = icons;
        tray(a.manager, NIM_MODIFY);
    }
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
    if matches!(msg, WM_CLOSE | WM_HOTKEY) && crate::menu::active_for(hwnd) {
        crate::menu::dismiss();
        PostMessageW(hwnd, msg, w, l);
        return 0;
    }
    // Synchronous owner draw can reenter while an action mutates App. Its immutable view is separate.
    match msg {
        WM_DRAWITEM => {
            draw_item(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let dc = w as HDC;
            let is_input = msg == WM_CTLCOLOREDIT || GetDlgCtrlID(l as HWND) == 198;
            SetTextColor(
                dc,
                if msg == WM_CTLCOLORSTATIC {
                    g::MUTED
                } else {
                    g::TEXT
                },
            );
            let is_status = msg == WM_CTLCOLORSTATIC && GetDlgCtrlID(l as HWND) == 350;
            let color = if is_input {
                g::INPUT
            } else if is_status {
                g::BG
            } else {
                g::PANEL
            };
            SetBkColor(dc, color);
            let brush = VIEW.with(|v| {
                v.borrow().theme.as_ref().map(|t| {
                    if is_input {
                        t.input
                    } else if is_status {
                        t.bg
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
        WM_PAINT => {
            let is_popup = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0;
            if GetDlgCtrlID(hwnd) == 160 {
                draw_preview(hwnd)
            } else if is_popup {
                draw_popup(hwnd)
            } else {
                draw_manager(hwnd)
            }
            return 0;
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            if GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_CHILD as isize != 0 {
                return DefWindowProcW(hwnd, msg, w, l);
            }
            let info = &mut *(l as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT {
                x: px(600, dpi),
                y: px(520, dpi),
            };
            return 0;
        }
        _ => (),
    }
    let handled = APP.with(|state| {
        let Ok(mut slot) = state.try_borrow_mut() else {
            return (msg == WM_CLOSE).then_some(0);
        };
        let Some(a) = slot.as_mut() else { return None };
        let popup = hwnd == a.popup;
        let preview = GetDlgCtrlID(hwnd) == 160;
        if preview {
            let (x, y) = (l as u16 as i16 as i32, (l >> 16) as u16 as i16 as i32);
            match msg {
                WM_GETDLGCODE if a.drag.is_some() => return Some(DLGC_WANTALLKEYS as isize),
                WM_CONTEXTMENU => {
                    preview_menu(a, l);
                    return Some(0);
                }
                WM_LBUTTONDOWN => {
                    begin_drag(a, x, y);
                    return Some(0);
                }
                WM_MOUSEMOVE => {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                    if a.drag.is_some() {
                        drag_move(a, x, y)
                    } else {
                        preview_hover(a, x, y)
                    }
                    return Some(0);
                }
                WM_LBUTTONUP if a.drag.is_some() => {
                    end_drag(a, x, y);
                    return Some(0);
                }
                WM_KEYDOWN if w == VK_ESCAPE as usize => {
                    cancel_drag(a, true);
                    return Some(0);
                }
                WM_CAPTURECHANGED if a.drag.is_some() => {
                    cancel_drag(a, true);
                    return Some(0);
                }
                WM_MOUSEWHEEL => {
                    change_page(a, if (w >> 16) as u16 as i16 > 0 { -1 } else { 1 });
                    return Some(0);
                }
                WM_TIMER if w == 2 => {
                    KillTimer(hwnd, 2);
                    if a.drag.is_none() && a.preview_hover.is_some() {
                        let mut p: POINT = zeroed();
                        GetCursorPos(&mut p);
                        SendMessageW(
                            a.manager_tooltip,
                            TTM_TRACKPOSITION,
                            0,
                            ((p.x + 12) as u16 as u32 | (((p.y + 20) as u16 as u32) << 16))
                                as isize,
                        );
                        let mut ti: TTTOOLINFOW = zeroed();
                        ti.cbSize = TOOL_INFO_SIZE;
                        ti.hwnd = a.manager;
                        ti.uId = hwnd as usize;
                        SendMessageW(
                            a.manager_tooltip,
                            TTM_TRACKACTIVATE,
                            1,
                            &ti as *const _ as isize,
                        );
                    }
                    return Some(0);
                }
                MOUSE_LEAVE => {
                    if a.drag.is_none() {
                        a.preview_hover = None;
                        VIEW.with(|v| v.borrow_mut().preview_hover = None);
                        update_preview_tip(a);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return Some(0);
                }
                _ => (),
            }
        }
        if a.taskbar != 0 && msg == a.taskbar && hwnd == a.manager {
            restore_tray(a, true);
            return Some(0);
        }
        match msg {
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE if hwnd == a.manager => {
                restore_tray(a, true);
                Some(0)
            }
            WM_TIMER if hwnd == a.manager && w == TRAY_RETRY => {
                restore_tray(a, false);
                Some(0)
            }
            WM_CLOSE => {
                if popup {
                    hide_popup(a)
                } else {
                    hide_manager(a)
                }
                Some(0)
            }
            NOTIFY_ERROR => {
                let error = VIEW.with(|v| {
                    let v = v.borrow();
                    v.status_key
                        .filter(|k| important_error(*k))
                        .map(|_| v.status.clone())
                });
                if let Some(error) = error {
                    message(a.manager, &error);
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
                    status(a, tr(T::Cancelled));
                }
                Some(0)
            }
            WM_SIZE if hwnd == a.manager => {
                cancel_drag(a, false);
                layout_manager(a);
                Some(0)
            }
            WM_VSCROLL if hwnd == a.manager => {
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
            WM_MOUSEWHEEL if hwnd == a.manager => {
                a.scroll -= ((w >> 16) as u16 as i16 as i32) / 120 * 48;
                layout_manager(a);
                Some(0)
            }
            WM_DPICHANGED => {
                if hwnd == a.manager {
                    cancel_drag(a, false);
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
                    ti.cbSize = TOOL_INFO_SIZE;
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
                        message(hwnd, tr(T::LaunchFailed));
                    }
                }
                Some(0)
            }
            WM_DROPFILES => {
                cancel_drag(a, false);
                drop_files(a, w as HDROP);
                Some(0)
            }
            TRAY => {
                match l as u32 & 0xffff {
                    WM_LBUTTONUP | NIN_SELECT | NIN_KEYSELECT => show_manager(a),
                    WM_RBUTTONUP | WM_CONTEXTMENU => {
                        let mut p: POINT = zeroed();
                        GetCursorPos(&mut p);
                        let id = crate::menu::show(
                            hwnd,
                            g::rect(p.x, p.y, 0, 0),
                            vec![
                                crate::menu::Item::action(201, tr(T::OpenLauncher)),
                                crate::menu::Item::action(202, tr(T::Manage)),
                                crate::menu::Item::separator(),
                                crate::menu::Item::action(203, tr(T::Exit)),
                            ],
                            a.test_dpi.unwrap_or_else(|| {
                                let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
                                if tray.is_null() {
                                    GetDpiForSystem().max(96)
                                } else {
                                    GetDpiForWindow(tray).max(96)
                                }
                            }),
                        );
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
    i18n::set(config.language);
    let draft = config.launcher.clone();
    let instance = GetModuleHandleW(null());
    let class = wide("PortaNative");
    let mut wc: WNDCLASSEXW = zeroed();
    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = instance;
    wc.lpszClassName = class.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hIcon = crate::app_icon::class_icon(32);
    wc.hIconSm = crate::app_icon::class_icon(16);
    RegisterClassExW(&wc);
    let preview_class = wide("PortaPreview");
    wc.lpszClassName = preview_class.as_ptr();
    RegisterClassExW(&wc);
    let dpi = test_dpi.unwrap_or(GetDpiForSystem().max(96));
    let app_icons = crate::app_icon::AppIcons::new(dpi, None)
        .map_err(|e| format!("{}: {e}", tr(T::WindowFailed)))?;
    let mut cursor: POINT = zeroed();
    GetCursorPos(&mut cursor);
    let mut monitor: MONITORINFO = zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    );
    let work = monitor.rcWork;
    let width = px(640, dpi).min((work.right - work.left - px(24, dpi)).max(320));
    let height = px(780, dpi).min((work.bottom - work.top - px(24, dpi)).max(320));
    let manager = CreateWindowExW(
        WS_EX_ACCEPTFILES,
        class.as_ptr(),
        wide(tr(T::ManagerTitle)).as_ptr(),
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
    app_icons.attach(manager);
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
        return Err(tr(T::WindowFailed).into());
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
    ti.cbSize = TOOL_INFO_SIZE;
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
        app_icons,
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
        tray_attempts: 0,
        taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        tip_text: wide(""),
        dpi,
        advanced: false,
        appearance_open: false,
        hotkey_id: 1,
        hotkey_registered: false,
        capturing: false,
        capture_window: null_mut(),
        test_dpi,
        scroll: 0,
        hook: null_mut(),
        draft,
        sources: vec![],
        source_request: 0,
        draft_icons: vec![],
        draft_icon_size: 0,
        draft_grid: Grid::default(),
        preview_page: 0,
        preview_hover: None,
        drag: None,
        insertion: None,
        manager_tooltip: null_mut(),
        manager_tips: vec![],
        preview_tip_text: wide(""),
    })
}
unsafe fn destroy_app(mut a: App) {
    hide_popup(&mut a);
    hide_manager(&mut a);
    UnregisterHotKey(a.manager, 1);
    UnregisterHotKey(a.manager, 2);
    KillTimer(a.manager, TRAY_RETRY);
    tray(a.manager, NIM_DELETE);
    VIEW.with(|v| *v.borrow_mut() = View::default());
    a.icons.clear();
    DestroyWindow(a.tooltip);
    DestroyWindow(a.popup);
    RemovePropW(a.manager, wide(crate::app_icon::TRAY_PROPERTY).as_ptr());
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
        let final_metrics = args.get(1).is_some_and(|s| s == "--final-metrics");
        let instance = match crate::resident::Instance::acquire() {
            Ok(i) => i,
            Err(e) => {
                message(null_mut(), &format!("{}: {e}", tr(T::SingletonFailed)));
                return;
            }
        };
        let autostart = args.iter().any(|a| a == "--autostart");
        if !instance.primary {
            if !autostart {
                instance.notify(SHOW_MANAGER);
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let ic = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&ic);
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            message(null_mut(), tr(T::ComFailed));
            return;
        }
        let path = match config::location() {
            Ok(p) => p,
            Err(e) => {
                message(null_mut(), &e);
                CoUninitialize();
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
            .filter(|d| [96, 120, 144, 192].contains(d));
        match create_app(config, path, writable, test_dpi) {
            Err(e) => message(null_mut(), &e),
            Ok(mut a) => {
                let (mods, key) = (a.config.hotkey_modifiers, a.config.hotkey_key);
                if !register_hotkey(&mut a, mods, key) {
                    if !autostart {
                        show_manager(&mut a);
                    }
                    status(&a, tr(T::HotkeyUnavailable));
                }
                if !restore_tray(&mut a, true) {
                    if !autostart {
                        show_manager(&mut a);
                    }
                    status(&a, tr(T::TrayFailed));
                }
                if final_metrics {
                    let output = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from(".verification/final/metrics.json"));
                    collect_final_metrics(&mut a, &output);
                    destroy_app(a);
                } else if diagnostic {
                    let output = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from(".verification/v015/diagnostics.json"));
                    diagnostics(&mut a, &output);
                    destroy_app(a);
                } else {
                    let host = a.manager;
                    APP.with(|s| *s.borrow_mut() = Some(a));
                    instance.publish(host);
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
    }
}
unsafe fn pump() {
    let mut m: MSG = zeroed();
    while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}
unsafe fn metric_idle(duration: std::time::Duration) {
    let start = std::time::Instant::now();
    while start.elapsed() < duration {
        let left = duration
            .saturating_sub(start.elapsed())
            .as_millis()
            .min(u32::MAX as u128)
            .max(1) as u32;
        MsgWaitForMultipleObjects(0, null(), 0, left, QS_ALLINPUT);
        pump();
    }
}
thread_local! {static MENU_METRIC:RefCell<Option<serde_json::Value>>=const{RefCell::new(None)};static METRIC_FOLDER:RefCell<PathBuf>=const{RefCell::new(PathBuf::new())};}
unsafe extern "system" fn sample_menu(_: HWND, _: u32, id: usize, _: u32) {
    KillTimer(null_mut(), id);
    let folder = METRIC_FOLDER.with(|p| p.borrow().clone());
    let value =
        crate::metrics::external_snapshot("settings_menu_visible", &folder, |t| metric_idle(t));
    MENU_METRIC.with(|v| *v.borrow_mut() = Some(value));
    crate::menu::dismiss();
}
unsafe extern "system" fn dismiss_menu(_: HWND, _: u32, id: usize, _: u32) {
    KillTimer(null_mut(), id);
    crate::menu::dismiss();
}
unsafe fn collect_final_metrics(a: &mut App, output: &std::path::Path) {
    let folder = output.parent().unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(folder).unwrap();
    let snap = |phase| crate::metrics::external_snapshot(phase, folder, |t| metric_idle(t));
    let disk = std::fs::read(&a.path).ok();
    let mut samples = vec![snap("startup")];
    show_manager(a);
    UpdateWindow(a.manager);
    pump();
    samples.push(snap("manager_visible"));
    METRIC_FOLDER.with(|v| *v.borrow_mut() = folder.to_path_buf());
    MENU_METRIC.with(|v| *v.borrow_mut() = None);
    let timer = SetTimer(null_mut(), 0, 200, Some(sample_menu));
    settings_menu(a);
    KillTimer(null_mut(), timer);
    samples.push(MENU_METRIC.with(|v|v.borrow_mut().take()).unwrap_or_else(||serde_json::json!({"phase":"settings_menu_visible","unmeasured":"popup closed before sampling"})));
    for i in 0..200 {
        let timer = SetTimer(null_mut(), 0, 10, Some(dismiss_menu));
        settings_menu(a);
        KillTimer(null_mut(), timer);
        if i == 99 {
            samples.push(snap("after_100_settings_menus"));
        }
    }
    samples.push(snap("after_200_settings_menus"));
    hide_manager(a);
    pump();
    samples.push(snap("manager_closed"));
    toggle(a);
    UpdateWindow(a.popup);
    pump();
    samples.push(snap("launcher_visible"));
    hide_popup(a);
    for _ in 0..30 {
        toggle(a);
        UpdateWindow(a.popup);
        pump();
        hide_popup(a);
        pump();
    }
    samples.push(snap("after_30_launcher_cycles"));
    assert!(a.controls.is_empty());
    for i in 0..200 {
        let timer = SetTimer(null_mut(), 0, 10, Some(dismiss_menu));
        crate::menu::show(
            a.manager,
            g::rect(400, 200, 0, 0),
            vec![
                crate::menu::Item::action(201, tr(T::OpenLauncher)),
                crate::menu::Item::action(202, tr(T::Manage)),
                crate::menu::Item::separator(),
                crate::menu::Item::action(203, tr(T::Exit)),
            ],
            a.dpi,
        );
        KillTimer(null_mut(), timer);
        if i == 99 {
            samples.push(snap("after_100_tray_menus"));
        }
    }
    assert!(a.controls.is_empty());
    samples.push(snap("after_200_tray_menus"));
    assert_eq!(
        std::fs::read(&a.path).ok(),
        disk,
        "metrics must not mutate configuration"
    );
    std::fs::write(output, serde_json::to_vec_pretty(&samples).unwrap()).unwrap();
}
unsafe fn diagnostics(a: &mut App, output: &std::path::Path) {
    let mut samples = vec![crate::metrics::current("startup")];
    show_manager(a);
    UpdateWindow(a.manager);
    pump();
    samples.push(crate::metrics::current("manager_visible"));
    // Diagnostic-only stress; normal operation stays blocked on GetMessageW.
    update_preview(a);
    UpdateWindow(handle(a, 160));
    samples.push(crate::metrics::current("before_200_preview_updates"));
    let original = a.draft.clone();
    for i in 0..200 {
        a.draft.icon_size = if i % 2 == 0 { 24 } else { 40 };
        a.draft.cell_size = a.draft.icon_size + 16;
        a.draft.opacity = if i % 2 == 0 { 40 } else { 96 };
        a.draft.background_color = if i % 2 == 0 {
            Rgb(0x203040)
        } else {
            Rgb(0x402030)
        };
        a.draft.hover_color = if i % 2 == 0 {
            Rgb(0x80B0E0)
        } else {
            Rgb(0xB080E0)
        };
        a.draft.corner_radius = if i % 2 == 0 { 0 } else { 32 };
        a.draft.padding = if i % 2 == 0 { 0 } else { 32 };
        a.draft.hover_radius = if i % 2 == 0 { 0 } else { 24 };
        a.draft.border_enabled = i % 2 != 0;
        a.draft_icon_size = 0;
        update_preview(a);
        if !a.config.entries.is_empty() {
            let g = a.draft_grid;
            let p = preview_transform(a).screen(g.pad + g.cell / 2, g.pad + g.cell / 2);
            begin_drag(a, p.0, p.1);
            drag_move(a, p.0 + px(12, a.dpi), p.1);
            UpdateWindow(handle(a, 160));
            cancel_drag(a, false);
        }
        UpdateWindow(handle(a, 160));
        pump();
    }
    a.draft = original;
    a.draft_icon_size = 0;
    update_preview(a);
    UpdateWindow(handle(a, 160));
    pump();
    samples.push(crate::metrics::current("after_200_preview_updates"));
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
    for _ in 0..30 {
        toggle(a);
        UpdateWindow(a.popup);
        pump();
        hide_popup(a);
        pump();
    }
    samples.push(crate::metrics::current("after_30_cycles"));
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
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| {
                format!(
                    "{} (0x{:08X})",
                    tr(T::ShortcutReadFailed),
                    e.code().0 as u32
                )
            })?;
        let file: IPersistFile = link.cast().map_err(|e| {
            format!(
                "{} (0x{:08X})",
                tr(T::ShortcutReadFailed),
                e.code().0 as u32
            )
        })?;
        file.Load(PCWSTR(wide(path).as_ptr()), STGM_READ)
            .map_err(|e| {
                format!(
                    "{} (0x{:08X})",
                    tr(T::ShortcutReadFailed),
                    e.code().0 as u32
                )
            })?;
        let mut b = vec![0u16; 32768];
        let mut fd: WIN32_FIND_DATAW = zeroed();
        link.GetPath(&mut b, &mut fd, 0).map_err(|e| {
            format!(
                "{} (0x{:08X})",
                tr(T::ShortcutReadFailed),
                e.code().0 as u32
            )
        })?;
        let decode = |b: &[u16]| {
            String::from_utf16_lossy(&b[..b.iter().position(|&x| x == 0).unwrap_or(b.len())])
        };
        let target = decode(&b);
        if !target.is_empty() {
            e.target = target;
        }
        b.fill(0);
        link.GetArguments(&mut b).map_err(|e| {
            format!(
                "{} (0x{:08X})",
                tr(T::ShortcutReadFailed),
                e.code().0 as u32
            )
        })?;
        e.arguments = decode(&b);
        b.fill(0);
        link.GetWorkingDirectory(&mut b).map_err(|e| {
            format!(
                "{} (0x{:08X})",
                tr(T::ShortcutReadFailed),
                e.code().0 as u32
            )
        })?;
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
                .join(".verification/v013/legacy-flow");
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
                assert!(apply_reorder(a, 0, 2));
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
#[cfg(test)]
#[path = "native_v013_tests.rs"]
mod v013_tests;
#[cfg(test)]
#[path = "native_v015_tests.rs"]
mod v015_tests;
#[cfg(test)]
#[path = "native_v016_tests.rs"]
mod v016_tests;
#[cfg(test)]
#[path = "native_v020_tests.rs"]
mod v020_tests;
unsafe fn change_language(a: &mut App, language: Language) {
    cancel_drag(a, false);
    end_capture(a);
    a.config.language = language;
    localize(a);
    persist(a);
}
unsafe fn change_page(a: &mut App, delta: i32) {
    let max = a.config.entries.len().saturating_sub(1) / a.draft_grid.capacity().max(1);
    a.preview_page = (a.preview_page as i32 + delta).clamp(0, max as i32) as usize;
    a.preview_hover = None;
    update_preview_tip(a);
    update_preview(a);
    if let Some(d) = a.drag {
        drag_move(a, d.point.0, d.point.1);
    }
}
unsafe fn apply_reorder(a: &mut App, from: usize, gap: usize) -> bool {
    if !a.writable {
        status(a, tr(T::ReadOnly));
        return false;
    }
    let len = a.config.entries.len();
    let Some(to) = reorder::destination(from, gap, len) else {
        return false;
    };
    if from == to {
        return false;
    }
    reorder::insert(&mut a.config.entries, from, gap);
    a.preview_hover = None;
    update_preview_tip(a);
    a.selected = a.selected.map(|i| reorder::remap(i, from, to));
    if a.icons.len() == len {
        reorder::insert(&mut a.icons, from, gap);
    } else {
        a.cache_dirty = true
    }
    if a.sources.len() == len {
        reorder::insert(&mut a.sources, from, gap);
    } else {
        a.sources.clear();
        a.source_request = 0;
    }
    if a.draft_icons.len() == len {
        reorder::insert(&mut a.draft_icons, from, gap);
    } else {
        a.draft_icon_size = 0;
    }
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.names = a.config.entries.iter().map(|e| e.name.clone()).collect();
        v.selected = a.selected;
        v.popup_icons = a.icons.clone();
        v.draft_icons = a.draft_icons.clone();
    });
    update_preview(a);
    InvalidateRect(a.popup, null(), 0);
    persist(a);
    // Keep an I/O error visible instead of replacing it with a success notice.
    if VIEW.with(|v| v.borrow().status_key == Some(T::Saved)) {
        status(a, tr(T::Reordered));
    }
    true
}
unsafe fn source_item(a: &App, x: i32, y: i32) -> Option<usize> {
    let (x, y) = preview_transform(a).point(x, y)?;
    a.draft_grid
        .hit(x, y, a.preview_page, a.config.entries.len())
}
unsafe fn begin_drag(a: &mut App, x: i32, y: i32) {
    cancel_drag(a, false);
    let Some(index) = source_item(a, x, y) else {
        return;
    };
    let hwnd = handle(a, 160);
    a.drag = Some(Drag::new(index, x, y));
    SetFocus(hwnd);
    SetPropW(hwnd, wide("PortaDragging").as_ptr(), 1usize as HANDLE);
    KillTimer(hwnd, 2);
    let mut ti: TTTOOLINFOW = zeroed();
    ti.cbSize = TOOL_INFO_SIZE;
    ti.hwnd = a.manager;
    ti.uId = hwnd as usize;
    SendMessageW(
        a.manager_tooltip,
        TTM_TRACKACTIVATE,
        0,
        &ti as *const _ as isize,
    );
    SendMessageW(a.manager_tooltip, TTM_POP, 0, 0);
    SendMessageW(a.manager_tooltip, TTM_ACTIVATE, 0, 0);
    SetCapture(hwnd);
}
unsafe fn drag_move(a: &mut App, x: i32, y: i32) {
    let Some(mut drag) = a.drag else { return };
    let previous = drag.active;
    drag.update(x, y, px(4, a.dpi).max(4));
    let insertion = preview_transform(a).point(x, y).and_then(|(sx, sy)| {
        a.draft_grid
            .insertion(sx, sy, a.preview_page, a.config.entries.len())
    });
    drag.gap = insertion.map(|i| i.gap);
    a.insertion = if drag.active { insertion } else { None };
    a.drag = Some(drag);
    if drag.active {
        if !previous {
            status(a, tr(T::DragGuide));
        }
        SetCursor(LoadCursorW(
            null_mut(),
            if drag.gap.is_some() {
                IDC_SIZEALL
            } else {
                IDC_NO
            },
        ));
    }
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.drag_from = drag.active.then_some(drag.from);
        v.insertion = a.insertion;
        v.drag_point = drag.active.then_some((x, y));
    });
    InvalidateRect(handle(a, 160), null(), 0);
}
unsafe fn cancel_drag(a: &mut App, notify: bool) {
    let Some(drag) = a.drag.take() else { return };
    a.insertion = None;
    let hwnd = handle(a, 160);
    RemovePropW(hwnd, wide("PortaDragging").as_ptr());
    if GetCapture() == hwnd {
        ReleaseCapture();
    }
    SendMessageW(a.manager_tooltip, TTM_ACTIVATE, 1, 0);
    update_preview_tip(a);
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        v.drag_from = None;
        v.insertion = None;
        v.drag_point = None;
    });
    InvalidateRect(handle(a, 160), null(), 0);
    if notify && drag.active {
        status(a, tr(T::DragCancelled));
    }
}
unsafe fn end_drag(a: &mut App, x: i32, y: i32) {
    drag_move(a, x, y);
    let Some(drag) = a.drag else { return };
    cancel_drag(a, false);
    if drag.active {
        if let Some(gap) = drag.gap {
            if !apply_reorder(a, drag.from, gap) {
                status(a, tr(T::Idle));
            }
        } else {
            status(a, tr(T::DragCancelled));
        }
    } else if source_item(a, x, y) == Some(drag.from) {
        select(a, Some(drag.from));
    }
}
unsafe fn preview_hover(a: &mut App, x: i32, y: i32) {
    let hover = source_item(a, x, y);
    if hover != a.preview_hover {
        a.preview_hover = hover;
        VIEW.with(|v| v.borrow_mut().preview_hover = hover);
        update_preview_tip(a);
        InvalidateRect(handle(a, 160), null(), 0);
    }
}
unsafe fn update_preview_tip(a: &mut App) {
    KillTimer(handle(a, 160), 2);
    SendMessageW(a.manager_tooltip, TTM_POP, 0, 0);
    // Tooltip owns a copy after UPDATETIPTEXT; keep the UTF-16 buffer alive as well.
    a.preview_tip_text = wide(
        a.preview_hover
            .and_then(|i| a.config.entries.get(i))
            .map(|e| e.name.as_str())
            .unwrap_or(tr(T::PreviewHelp)),
    );
    let mut ti: TTTOOLINFOW = zeroed();
    ti.cbSize = TOOL_INFO_SIZE;
    ti.hwnd = a.manager;
    ti.uId = handle(a, 160) as usize;
    ti.uFlags = TTF_IDISHWND | TTF_TRACK | TTF_ABSOLUTE;
    ti.lpszText = a.preview_tip_text.as_mut_ptr();
    SendMessageW(
        a.manager_tooltip,
        TTM_TRACKACTIVATE,
        0,
        &ti as *const _ as isize,
    );
    SendMessageW(
        a.manager_tooltip,
        TTM_UPDATETIPTEXTW,
        0,
        &ti as *const _ as isize,
    );
    if a.preview_hover.is_some() && a.drag.is_none() {
        SetTimer(handle(a, 160), 2, 600, None);
    }
}
unsafe fn focus_details(a: &mut App) {
    if a.selected.is_none() {
        return;
    }
    let mut r: RECT = zeroed();
    GetClientRect(a.manager, &mut r);
    let m = crate::manager_layout::ManagerLayout::new(
        r.right * 96 / a.dpi as i32,
        r.bottom * 96 / a.dpi as i32,
        a.advanced,
        true,
        preview_pages(a) > 1,
        a.appearance_open,
    );
    a.scroll = (m.editor.y - 20).max(0);
    layout_manager(a);
    SetFocus(handle(a, 120));
}
unsafe fn preview_menu(a: &mut App, l: LPARAM) {
    cancel_drag(a, false);
    a.preview_hover = None;
    update_preview_tip(a);
    let mut p = POINT {
        x: l as u16 as i16 as i32,
        y: (l >> 16) as u16 as i16 as i32,
    };
    let index = if l == -1 {
        a.selected
    } else {
        let mut local = p;
        ScreenToClient(handle(a, 160), &mut local);
        source_item(a, local.x, local.y)
    };
    let Some(index) = index else {
        return;
    };
    if a.selected != Some(index) {
        select(a, Some(index));
    }
    if l == -1 {
        let g = a.draft_grid;
        let n = index % g.capacity().max(1);
        let (x, y) = preview_transform(a).screen(
            g.pad + (n % g.columns) as i32 * g.cell + g.cell / 2,
            g.pad + (n / g.columns) as i32 * g.cell + g.cell / 2,
        );
        p = POINT { x, y };
        ClientToScreen(handle(a, 160), &mut p);
    }
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, 181, wide(tr(T::Edit)).as_ptr());
    AppendMenuW(menu, MF_STRING, 104, wide(tr(T::Delete)).as_ptr());
    let chosen = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        a.manager,
        null(),
    );
    DestroyMenu(menu);
    if chosen != 0 {
        PostMessageW(a.manager, WM_COMMAND, chosen as usize, 0);
    }
}
