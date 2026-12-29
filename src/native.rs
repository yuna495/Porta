use crate::config::{self, Config, Entry};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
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
    Graphics::Gdi::*,
    System::{LibraryLoader::*, Threading::*},
    UI::{
        Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};
const TRAY: u32 = WM_APP + 1;
const WM_APP_SHOW_MANAGER: u32 = WM_APP + 2;
const CELL: i32 = 64;
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
struct App {
    config: Config,
    path: PathBuf,
    manager: HWND,
    popup: HWND,
    tooltip: HWND,
    list: HWND,
    fields: Vec<HWND>,
    icons: Vec<HICON>,
    hover: i32,
    page: usize,
    writable: bool,
    taskbar: u32,
    tip_text: Vec<u16>,
    dpi: u32,
    font: HFONT,
    hotkey_id: i32,
    hotkey_registered: bool,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
struct ScaleContext {
    parent: HWND,
    from: i32,
    to: i32,
    font: HFONT,
}
unsafe extern "system" fn scale_child(child: HWND, data: LPARAM) -> BOOL {
    let c = &*(data as *const ScaleContext);
    let mut r: RECT = zeroed();
    GetWindowRect(child, &mut r);
    MapWindowPoints(null_mut(), c.parent, &mut r as *mut RECT as *mut POINT, 2);
    let scale = |n: i32| n * c.to / c.from;
    MoveWindow(
        child,
        scale(r.left),
        scale(r.top),
        scale(r.right - r.left),
        scale(r.bottom - r.top),
        1,
    );
    SendMessageW(child, WM_SETFONT, c.font as usize, 1);
    1
}
unsafe fn scale_manager(a: &mut App, dpi: u32) {
    let font = CreateFontW(
        -(12 * dpi as i32 / 96),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let c = ScaleContext {
        parent: a.manager,
        from: a.dpi as i32,
        to: dpi as i32,
        font,
    };
    EnumChildWindows(a.manager, Some(scale_child), &c as *const _ as isize);
    if !a.font.is_null() {
        DeleteObject(a.font);
    }
    a.font = font;
    a.dpi = dpi;
}
unsafe fn message(owner: HWND, s: &str) {
    MessageBoxW(
        owner,
        wide(s).as_ptr(),
        wide("Porta").as_ptr(),
        MB_OK | MB_ICONINFORMATION,
    );
}
unsafe fn control(
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: usize,
) -> HWND {
    let hwnd = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        parent,
        id as HMENU,
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(
        hwnd,
        WM_SETFONT,
        GetStockObject(DEFAULT_GUI_FONT) as usize,
        1,
    );
    hwnd
}
unsafe fn text(h: HWND) -> String {
    let n = GetWindowTextLengthW(h);
    let mut b = vec![0u16; n as usize + 1];
    GetWindowTextW(h, b.as_mut_ptr(), n + 1);
    String::from_utf16_lossy(&b[..n as usize])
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
unsafe fn refresh(a: &mut App) {
    SendMessageW(a.list, LB_RESETCONTENT, 0, 0);
    for i in a.icons.drain(..) {
        if !i.is_null() {
            DestroyIcon(i);
        }
    }
    for e in &a.config.entries {
        SendMessageW(a.list, LB_ADDSTRING, 0, wide(&e.name).as_ptr() as isize);
        let path = if e.icon_path.is_empty() {
            &e.target
        } else {
            &e.icon_path
        };
        let mut big = null_mut();
        ExtractIconExW(wide(path).as_ptr(), e.icon_index, &mut big, null_mut(), 1);
        if big.is_null() {
            let mut info: SHFILEINFOW = zeroed();
            SHGetFileInfoW(
                wide(path).as_ptr(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            big = info.hIcon;
        }
        a.icons.push(big);
    }
    a.page = 0;
    a.hover = -1;
    InvalidateRect(a.popup, null(), 1);
}
unsafe fn persist(a: &App) {
    if !a.writable {
        message(a.manager,"破損した設定を保護するため保存を停止しています。設定ファイルを修復または移動して再起動してください。");
        return;
    }
    if let Err(e) = config::save(&a.path, &a.config) {
        message(a.manager, &format!("保存できません: {e}"));
    }
}
unsafe fn show_manager(a: &App) {
    ShowWindow(a.popup, SW_HIDE);
    ShowWindow(a.manager, SW_SHOW);
    ShowWindow(a.manager, SW_SHOW);
    SetForegroundWindow(a.manager);
}
unsafe fn register_hotkey(a: &mut App, modifiers: u32, key: u32) -> bool {
    if a.hotkey_registered && (modifiers, key) == (a.config.hotkey_modifiers, a.config.hotkey_key) {
        return true;
    }
    let next = if a.hotkey_id == 1 { 2 } else { 1 };
    if RegisterHotKey(a.manager, next, modifiers | MOD_NOREPEAT, key) == 0 {
        return false;
    }
    if a.hotkey_registered {
        UnregisterHotKey(a.manager, a.hotkey_id);
    }
    a.hotkey_id = next;
    a.hotkey_registered = true;
    a.config.hotkey_modifiers = modifiers;
    a.config.hotkey_key = key;
    true
}
unsafe fn toggle(a: &mut App) {
    if IsWindowVisible(a.popup) != 0 {
        ShowWindow(a.popup, SW_HIDE);
        return;
    }
    a.page = 0;
    a.hover = -1;
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let (mut dx, mut dy) = (96, 96);
    GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let dpi = dx.max(96) as i32;
    let cell = CELL * dpi / 96;
    let pad = 12 * dpi / 96;
    let count = a.config.entries.len().max(1) as i32;
    let cols = (if a.config.entries.is_empty() {
        4
    } else {
        count
    })
    .min(6)
    .min(((mi.rcWork.right - mi.rcWork.left - pad * 2) / cell).max(1));
    let rows = ((count + cols - 1) / cols)
        .min(4)
        .min(((mi.rcWork.bottom - mi.rcWork.top - pad * 2) / cell).max(1));
    let w = cols * cell + pad * 2;
    let h = rows * cell + pad * 2;
    let x = p.x.clamp(mi.rcWork.left, mi.rcWork.right - w);
    let y = p.y.clamp(mi.rcWork.top, mi.rcWork.bottom - h);
    let r = CreateRoundRectRgn(0, 0, w + 1, h + 1, 18, 18);
    SetWindowRgn(a.popup, r, 0);
    SetWindowPos(a.popup, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
    SetForegroundWindow(a.popup);
    SetFocus(a.popup);
    InvalidateRect(a.popup, null(), 1);
}
unsafe fn import(path: &str) -> Result<Entry, String> {
    let p = PathBuf::from(path);
    let mut e = Entry {
        name: p.file_stem().unwrap_or_default().to_string_lossy().into(),
        target: path.into(),
        icon_path: path.into(),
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
unsafe fn add_paths(a: &mut App, paths: Vec<String>) {
    if !a.writable {
        persist(a);
        return;
    }
    for p in paths {
        match import(&p) {
            Ok(e) => a.config.entries.push(e),
            Err(e) => message(a.manager, &e),
        }
    }
    refresh(a);
    persist(a);
}
unsafe fn launch(a: &App, index: usize) {
    let Some(e) = a.config.entries.get(index) else {
        return;
    };
    let result = execute(e, a.popup);
    if !result {
        message(
            a.popup,
            &format!(
                "起動できません: {}\n対象の存在と関連付けを確認してください。",
                e.target
            ),
        );
    } else {
        ShowWindow(a.popup, SW_HIDE);
    }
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
unsafe fn layout(a: &App) -> (i32, i32, i32, i32) {
    let dpi = GetDpiForWindow(a.popup).max(96) as i32;
    let cell = CELL * dpi / 96;
    let pad = 12 * dpi / 96;
    let mut r: RECT = zeroed();
    GetClientRect(a.popup, &mut r);
    (
        cell,
        pad,
        ((r.right - pad * 2) / cell).max(1),
        ((r.bottom - pad * 2) / cell).max(1),
    )
}
unsafe fn hit(a: &App, l: LPARAM) -> i32 {
    let (cell, pad, cols, rows) = layout(a);
    let x = (l as u16 as i16) as i32 - pad;
    let y = ((l >> 16) as u16 as i16) as i32 - pad;
    if x < 0 || y < 0 || x >= cols * cell || y >= rows * cell {
        return -1;
    }
    let i = a.page * (cols * rows) as usize + (y / cell * cols + x / cell) as usize;
    if i < a.config.entries.len() {
        i as i32
    } else {
        -1
    }
}
unsafe fn paint(hwnd: HWND, a: &App) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    let brush = CreateSolidBrush(0x282522);
    FillRect(dc, &r, brush);
    DeleteObject(brush);
    let (cell, pad, cols, rows) = layout(a);
    let start = a.page * (cols * rows) as usize;
    for (n, i) in (start..a.config.entries.len().min(start + (cols * rows) as usize)).enumerate() {
        let x = pad + n as i32 % cols * cell;
        let y = pad + n as i32 / cols * cell;
        if a.hover == i as i32 {
            let b = CreateSolidBrush(0x48433e);
            let rect = RECT {
                left: x + 3,
                top: y + 3,
                right: x + cell - 3,
                bottom: y + cell - 3,
            };
            FillRect(dc, &rect, b);
            DeleteObject(b);
        }
        let icon = a.icons[i];
        let icon = if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        };
        let sz = cell * 3 / 5;
        DrawIconEx(
            dc,
            x + (cell - sz) / 2,
            y + (cell - sz) / 2,
            icon,
            sz,
            sz,
            0,
            null_mut(),
            DI_NORMAL,
        );
    }
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, 0xdddddd);
    if a.config.entries.is_empty() {
        DrawTextW(
            dc,
            wide("トレイからアプリを登録").as_ptr(),
            -1,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    EndPaint(hwnd, &ps);
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Nested messages generated by Win32 calls must fall back without borrowing state twice.
    let handled = APP.with(|state| {
        let Ok(mut slot) = state.try_borrow_mut() else {
            return None;
        };
        let Some(a) = slot.as_mut() else { return None };
        if msg == a.taskbar {
            tray(a.manager, NIM_ADD);
            return Some(0);
        }
        let popup = hwnd == a.popup;
        match msg {
            WM_CLOSE => {
                ShowWindow(hwnd, SW_HIDE);
                Some(0)
            }
            WM_APP_SHOW_MANAGER => {
                show_manager(a);
                Some(0)
            }
            WM_HOTKEY => {
                toggle(a);
                Some(0)
            }
            WM_ACTIVATE if popup && w & 0xffff == WA_INACTIVE as usize => {
                ShowWindow(hwnd, SW_HIDE);
                Some(0)
            }
            WM_KEYDOWN if popup && w == VK_ESCAPE as usize => {
                ShowWindow(hwnd, SW_HIDE);
                Some(0)
            }
            WM_PAINT if popup => {
                paint(hwnd, a);
                Some(0)
            }
            WM_ERASEBKGND if popup => Some(1),
            WM_DPICHANGED => {
                if popup { InvalidateRect(hwnd, null(), 1); return Some(0); }
                scale_manager(a, (w & 0xffff) as u32);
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
                Some(0)
            }
            WM_MOUSEMOVE if popup => {
                let mut tracking = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut tracking);
                let i = hit(a, l);
                if i != a.hover {
                    a.hover = i;
                    SendMessageW(a.tooltip, windows_sys::Win32::UI::Controls::TTM_POP, 0, 0);
                    InvalidateRect(hwnd, null(), 0);
                    SetTimer(hwnd, 1, 600, None);
                }
                Some(0)
            }
            0x02A3 /* WM_MOUSELEAVE */ if popup => {
                a.hover = -1;
                SendMessageW(a.tooltip, windows_sys::Win32::UI::Controls::TTM_POP, 0, 0);
                KillTimer(hwnd, 1);
                InvalidateRect(hwnd, null(), 0);
                Some(0)
            }
            WM_TIMER if popup => {
                KillTimer(hwnd, 1);
                if a.hover >= 0 {
                    a.tip_text = wide(&a.config.entries[a.hover as usize].name); // A native tooltip window follows the hovered icon.
                    let tip = a.tooltip;
                    if !tip.is_null() {
                        let mut ti: windows_sys::Win32::UI::Controls::TTTOOLINFOW = zeroed();
                        ti.cbSize =
                            size_of::<windows_sys::Win32::UI::Controls::TTTOOLINFOW>() as u32;
                        ti.hwnd = hwnd;
                        ti.uId = 1;
                        ti.lpszText = a.tip_text.as_mut_ptr();
                        SendMessageW(
                            tip,
                            windows_sys::Win32::UI::Controls::TTM_UPDATETIPTEXTW,
                            0,
                            &ti as *const _ as isize,
                        );
                        SendMessageW(tip, windows_sys::Win32::UI::Controls::TTM_POPUP, 0, 0);
                    }
                }
                Some(0)
            }
            WM_MOUSEWHEEL if popup => {
                let (_, _, c, r) = layout(a);
                let max = a.config.entries.len().saturating_sub(1) / (c * r) as usize;
                if (w >> 16) as u16 as i16 > 0 {
                    a.page = a.page.saturating_sub(1)
                } else {
                    a.page = (a.page + 1).min(max)
                }
                a.hover = -1;
                InvalidateRect(hwnd, null(), 1);
                Some(0)
            }
            WM_LBUTTONUP if popup => {
                let i = hit(a, l);
                if i >= 0 {
                    launch(a, i as usize)
                }
                Some(0)
            }
            WM_DROPFILES => {
                let drop = w as HDROP;
                let n = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
                let mut paths = vec![];
                for i in 0..n {
                    let n = DragQueryFileW(drop, i, null_mut(), 0);
                    let mut b = vec![0u16; n as usize + 1];
                    DragQueryFileW(drop, i, b.as_mut_ptr(), n + 1);
                    paths.push(String::from_utf16_lossy(&b[..n as usize]));
                }
                DragFinish(drop);
                add_paths(a, paths);
                Some(0)
            }
            TRAY => {
                match l as u32 {
                    WM_LBUTTONUP => show_manager(a),
                    WM_RBUTTONUP => {
                        SetForegroundWindow(hwnd);
                        let menu = CreatePopupMenu();
                        for (id, s) in [(201, "ランチャーを開く"), (202, "管理画面"), (203, "終了")]
                        {
                            AppendMenuW(menu, MF_STRING, id, wide(s).as_ptr());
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
            WM_COMMAND => {
                let id = w & 0xffff;
                let selected = SendMessageW(a.list, LB_GETCURSEL, 0, 0);
                match id {
                    201 => toggle(a),
                    202 => show_manager(a),
                    203 => {
                        PostQuitMessage(0);
                    }
                    108 => {
                        let title=wide("登録するフォルダを選択してください");
                        let mut info:BROWSEINFOW=zeroed();
                        info.hwndOwner=hwnd; info.lpszTitle=title.as_ptr();
                        info.ulFlags=BIF_RETURNONLYFSDIRS|BIF_NEWDIALOGSTYLE;
                        let pidl=SHBrowseForFolderW(&info);
                        if !pidl.is_null() {
                            let mut buffer=vec![0u16;32768];
                            if SHGetPathFromIDListW(pidl,buffer.as_mut_ptr())!=0 {
                                let n=buffer.iter().position(|&v|v==0).unwrap_or(buffer.len());
                                add_paths(a,vec![String::from_utf16_lossy(&buffer[..n])]);
                            }
                            CoTaskMemFree(Some(pidl as *const _));
                        }
                    }
                    101 => {
                        let mut buf = vec![0u16; 65536];
                        let mut of: OPENFILENAMEW = zeroed();
                        of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
                        of.hwndOwner = hwnd;
                        of.lpstrFile = buf.as_mut_ptr();
                        of.nMaxFile = buf.len() as u32;
                        let filter =
                            wide("アプリ・ショートカット\0*.exe;*.lnk;*.url\0すべて\0*.*\0");
                        of.lpstrFilter = filter.as_ptr();
                        of.Flags = OFN_FILEMUSTEXIST
                            | OFN_EXPLORER
                            | OFN_ALLOWMULTISELECT
                            | OFN_NOCHANGEDIR;
                        if GetOpenFileNameW(&mut of) != 0 {
                            let parts: Vec<String> = buf
                                .split(|&x| x == 0)
                                .take_while(|x| !x.is_empty())
                                .map(String::from_utf16_lossy)
                                .collect();
                            let paths = if parts.len() > 1 {
                                parts[1..]
                                    .iter()
                                    .map(|p| {
                                        PathBuf::from(&parts[0]).join(p).to_string_lossy().into()
                                    })
                                    .collect()
                            } else {
                                parts
                            };
                            add_paths(a, paths);
                        }
                    }
                    102 => {
                        let p = text(a.fields[1]);
                        if !p.is_empty() {
                            add_paths(a, vec![p]);
                        }
                    }
                    103 if selected >= 0 && a.writable => {
                        let i = selected as usize;
                        a.config.entries[i] = Entry {
                            name: text(a.fields[0]),
                            target: text(a.fields[1]),
                            arguments: text(a.fields[2]),
                            working_directory: text(a.fields[3]),
                            icon_path: text(a.fields[4]),
                            icon_index: text(a.fields[5]).parse().unwrap_or(0),
                        };
                        refresh(a);
                        persist(a);
                    }
                    104 if selected >= 0 && a.writable => {
                        if MessageBoxW(
                            hwnd,
                            wide("選択項目を削除しますか？").as_ptr(),
                            wide("Porta").as_ptr(),
                            MB_YESNO | MB_ICONQUESTION,
                        ) == IDYES
                        {
                            a.config.entries.remove(selected as usize);
                            refresh(a);
                            persist(a);
                        }
                    }
                    105 | 106 if selected >= 0 && a.writable => {
                        let i = selected as usize;
                        let j = if id == 105 {
                            i.saturating_sub(1)
                        } else {
                            (i + 1).min(a.config.entries.len() - 1)
                        };
                        a.config.entries.swap(i, j);
                        refresh(a);
                        SendMessageW(a.list, LB_SETCURSEL, j, 0);
                        persist(a);
                    }
                    107 => {
                        let mods = text(a.fields[6]).parse::<u32>();
                        let key = text(a.fields[7]).parse::<u32>();
                        if let (Ok(m), Ok(k)) = (mods, key) {
                            if m > 15 || k == 0 || k > 254 {
                                message(
                                    hwnd,
                                    "修飾キーは0〜15、仮想キーは1〜254で指定してください。",
                                );
                            } else if !register_hotkey(a, m, k) {
                                message(
                                    hwnd,
                                    "そのホットキーは登録できません。現在のキーを維持します。",
                                );
                            } else {
                                persist(a);
                            }
                        } else {
                            message(hwnd, "キー設定を数値で入力してください。");
                        }
                    }
                    110 if w >> 16 == LBN_SELCHANGE as usize && selected >= 0 => {
                        let e = &a.config.entries[selected as usize];
                        for (h, s) in a.fields.iter().zip([
                            e.name.clone(),
                            e.target.clone(),
                            e.arguments.clone(),
                            e.working_directory.clone(),
                            e.icon_path.clone(),
                            e.icon_index.to_string(),
                        ]) {
                            SetWindowTextW(*h, wide(&s).as_ptr());
                        }
                    }
                    _ => (),
                };
                Some(0)
            }
            _ => None,
        }
    });
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}
pub fn run() {
    unsafe {
        let mutex = CreateMutexW(null(), 0, wide("Local\\Porta.v0.1.Singleton").as_ptr());
        if mutex.is_null() {
            message(null_mut(), "多重起動防止の初期化に失敗しました。");
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(wide("PortaNative").as_ptr(), wide("Porta — 管理").as_ptr());
            PostMessageW(h, WM_APP_SHOW_MANAGER, 0, 0);
            SetForegroundWindow(h);
            CloseHandle(mutex);
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        if !com {
            message(null_mut(), "COM初期化に失敗しました。");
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
        let ic = windows_sys::Win32::UI::Controls::INITCOMMONCONTROLSEX {
            dwSize: size_of::<windows_sys::Win32::UI::Controls::INITCOMMONCONTROLSEX>() as u32,
            dwICC: windows_sys::Win32::UI::Controls::ICC_WIN95_CLASSES,
        };
        windows_sys::Win32::UI::Controls::InitCommonControlsEx(&ic);
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        wc.hbrBackground = (COLOR_WINDOW + 1) as HBRUSH;
        // Keep class name storage alive while RegisterClassW reads it.
        let class = wide("PortaNative");
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let manager = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            class.as_ptr(),
            wide("Porta — 管理").as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            780,
            570,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        let popup = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            class.as_ptr(),
            wide("Porta").as_ptr(),
            WS_POPUP,
            0,
            0,
            408,
            280,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if manager.is_null() || popup.is_null() {
            message(null_mut(), "ウィンドウを作成できません。");
            CoUninitialize();
            CloseHandle(mutex);
            return;
        }
        SetLayeredWindowAttributes(popup, 0, 245, LWA_ALPHA);
        DragAcceptFiles(manager, 1);
        control(
            manager,
            "STATIC",
            "ファイル・フォルダを追加、またはこの画面にドラッグ＆ドロップ",
            0,
            16,
            12,
            740,
            24,
            0,
        );
        let list = control(
            manager,
            "LISTBOX",
            "",
            WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32,
            16,
            46,
            235,
            360,
            110,
        );
        for (id, s, x, y, w) in [
            (101, "ファイル追加", 16, 420, 110),
            (108, "フォルダ追加", 132, 420, 110),
            (105, "↑", 610, 370, 50),
            (106, "↓", 670, 370, 50),
            (102, "パスを追加", 275, 370, 110),
            (103, "変更を保存", 395, 370, 110),
            (104, "削除", 515, 370, 80),
        ] {
            control(manager, "BUTTON", s, WS_TABSTOP, x, y, w, 30, id);
        }
        let mut fields = vec![];
        for (i, label) in [
            "表示名",
            "対象パス",
            "引数",
            "作業フォルダ",
            "アイコンパス",
            "アイコン番号",
        ]
        .iter()
        .enumerate()
        {
            let y = 46 + i as i32 * 50;
            control(manager, "STATIC", label, 0, 275, y, 450, 18, 0);
            fields.push(control(
                manager,
                "EDIT",
                "",
                WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                275,
                y + 20,
                465,
                25,
                120 + i,
            ));
        }
        control(
            manager,
            "STATIC",
            "ホットキー: 修飾キー合計 Alt=1 Ctrl=2 Shift=4 Win=8 / 仮想キー Space=32",
            0,
            16,
            466,
            730,
            20,
            0,
        );
        fields.push(control(
            manager,
            "EDIT",
            &config.hotkey_modifiers.to_string(),
            WS_BORDER | ES_NUMBER as u32,
            16,
            490,
            80,
            24,
            130,
        ));
        fields.push(control(
            manager,
            "EDIT",
            &config.hotkey_key.to_string(),
            WS_BORDER | ES_NUMBER as u32,
            108,
            490,
            80,
            24,
            131,
        ));
        control(
            manager,
            "BUTTON",
            "キーを適用",
            WS_TABSTOP,
            202,
            488,
            130,
            28,
            107,
        );
        let tip = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("tooltips_class32").as_ptr(),
            null(),
            WS_POPUP | windows_sys::Win32::UI::Controls::TTS_ALWAYSTIP,
            0,
            0,
            0,
            0,
            popup,
            null_mut(),
            instance,
            null(),
        );
        let mut ti: windows_sys::Win32::UI::Controls::TTTOOLINFOW = zeroed();
        ti.cbSize = size_of::<windows_sys::Win32::UI::Controls::TTTOOLINFOW>() as u32;
        ti.uFlags = windows_sys::Win32::UI::Controls::TTF_SUBCLASS;
        ti.hwnd = popup;
        ti.uId = 1;
        ti.rect = RECT {
            left: 0,
            top: 0,
            right: 4096,
            bottom: 4096,
        };
        let empty = wide("");
        ti.lpszText = empty.as_ptr() as *mut u16;
        SendMessageW(
            tip,
            windows_sys::Win32::UI::Controls::TTM_ADDTOOLW,
            0,
            &ti as *const _ as isize,
        );
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let mut a = App {
            config,
            path,
            manager,
            popup,
            tooltip: tip,
            list,
            fields,
            icons: vec![],
            hover: -1,
            page: 0,
            writable,
            taskbar,
            tip_text: wide(""),
            dpi: 96,
            font: null_mut(),
            hotkey_id: 1,
            hotkey_registered: false,
        };
        let dpi = GetDpiForWindow(manager).max(96);
        scale_manager(&mut a, dpi);
        SetWindowPos(
            manager,
            null_mut(),
            0,
            0,
            780 * dpi as i32 / 96,
            570 * dpi as i32 / 96,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        refresh(&mut a);
        let (modifiers, key) = (a.config.hotkey_modifiers, a.config.hotkey_key);
        if !register_hotkey(&mut a, modifiers, key) {
            message(
                manager,
                "ホットキーを登録できません。管理画面のキー設定から変更してください。",
            );
            show_manager(&a);
        }
        if !tray(manager, NIM_ADD) {
            message(
                manager,
                "通知領域への登録に失敗しました。管理画面を表示します。",
            );
            show_manager(&a);
        }
        APP.with(|s| *s.borrow_mut() = Some(a));
        let mut msg: MSG = zeroed();
        loop {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnregisterHotKey(manager, 1);
        UnregisterHotKey(manager, 2);
        tray(manager, NIM_DELETE);
        APP.with(|s| {
            if let Some(a) = s.borrow_mut().take() {
                if !a.font.is_null() {
                    DeleteObject(a.font);
                }
                for i in a.icons {
                    if !i.is_null() {
                        DestroyIcon(i);
                    }
                }
            }
        });
        DestroyWindow(popup);
        DestroyWindow(manager);
        CoUninitialize();
        CloseHandle(mutex);
    }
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
