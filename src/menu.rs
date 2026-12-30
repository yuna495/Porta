//! Small dark popup shared by settings and tray. Native buttons expose names/focus
//! through Windows accessibility; one owned popup contains both menu panels.
use crate::{
    graphics::{self as g, wide, Frame, Theme},
    layout::px,
};
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::*,
    UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
#[derive(Clone)]
pub struct Item {
    pub label: String,
    pub value: String,
    pub id: u32,
    pub enabled: bool,
    pub checked: bool,
    pub children: Vec<Item>,
    pub separator: bool,
}
impl Item {
    pub fn action(id: u32, label: &str) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            id,
            enabled: true,
            checked: false,
            children: vec![],
            separator: false,
        }
    }
    pub fn value(mut self, value: &str) -> Self {
        self.value = value.into();
        self
    }
    pub fn checked(mut self, value: bool) -> Self {
        self.checked = value;
        self
    }
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
    pub fn sub(label: &str, value: &str, children: Vec<Item>) -> Self {
        let mut i = Self::action(0, label).value(value);
        i.children = children;
        i
    }
    pub fn separator() -> Self {
        let mut i = Self::action(0, "");
        i.enabled = false;
        i.separator = true;
        i
    }
}
thread_local! {static ACTIVE:Cell<HWND>=const{Cell::new(null_mut())};}
pub unsafe fn active_for(owner: HWND) -> bool {
    ACTIVE.with(|h| !h.get().is_null() && GetWindow(h.get(), GW_OWNER) == owner)
}
pub unsafe fn dismiss() {
    ACTIVE.with(|h| {
        if !h.get().is_null() {
            PostMessageW(h.get(), WM_CLOSE, 0, 0);
        }
    });
}
#[derive(Clone)]
struct Panel {
    rect: RECT,
    rows: Vec<RECT>,
}
#[derive(Clone)]
struct Placement {
    root: Panel,
    sub: Option<Panel>,
    bounds: RECT,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            rect: g::rect(0, 0, 0, 0),
            rows: vec![],
        }
    }
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            root: Panel::default(),
            sub: None,
            bounds: g::rect(0, 0, 0, 0),
        }
    }
}
fn bounded(value: i32, min: i32, max: i32) -> i32 {
    value.clamp(min, max.max(min))
}
fn placement(
    anchor: RECT,
    work: RECT,
    root: (i32, i32),
    sub: Option<(i32, i32, i32)>,
    gap: i32,
) -> Placement {
    let rw = root.0.min(work.right - work.left).max(1);
    let rh = root.1.min(work.bottom - work.top).max(1);
    let rx = bounded(anchor.right - rw, work.left, work.right - rw);
    let ry = bounded(
        if anchor.bottom + rh <= work.bottom {
            anchor.bottom
        } else {
            anchor.top - rh
        },
        work.top,
        work.bottom - rh,
    );
    let root_rect = g::rect(rx, ry, rw, rh);
    let mut result = Placement {
        root: Panel {
            rect: root_rect,
            rows: vec![],
        },
        sub: None,
        bounds: root_rect,
    };
    if let Some((cw, ch, row)) = sub {
        let cw = cw.min(work.right - work.left).max(1);
        let ch = ch.min(work.bottom - work.top).max(1);
        let x = if rw + gap + cw > work.right - work.left {
            rx
        } else if rx + rw + gap + cw <= work.right {
            rx + rw + gap
        } else {
            rx - gap - cw
        };
        let x = bounded(x, work.left, work.right - cw);
        let y = bounded(ry + row, work.top, work.bottom - ch);
        let r = g::rect(x, y, cw, ch);
        result.sub = Some(Panel {
            rect: r,
            rows: vec![],
        });
        result.bounds = RECT {
            left: rx.min(x),
            top: ry.min(y),
            right: (rx + rw).max(x + cw),
            bottom: (ry + rh).max(y + ch),
        };
    }
    result
}
fn local(mut r: RECT, b: RECT) -> RECT {
    r.left -= b.left;
    r.right -= b.left;
    r.top -= b.top;
    r.bottom -= b.top;
    r
}
fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
struct Data {
    items: Vec<Item>,
    theme: Theme,
    dpi: u32,
    anchor: RECT,
    work: RECT,
    hwnd: Cell<HWND>,
    hot: Cell<Option<usize>>,
    sub: Cell<Option<usize>>,
    done: Cell<bool>,
    choice: Cell<u32>,
    layout: RefCell<Placement>,
    buttons: RefCell<Vec<(usize, HWND)>>,
    pressed: Cell<Option<usize>>,
}
impl Data {
    fn item(&self, id: usize) -> Option<&Item> {
        if id >= 1000 {
            self.sub
                .get()
                .and_then(|s| self.items.get(s))
                .and_then(|s| s.children.get(id - 1000))
        } else {
            self.items.get(id.checked_sub(100)?)
        }
    }
    unsafe fn measure(&self, items: &[Item]) -> (i32, Vec<i32>) {
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, self.theme.normal);
        let max = (self.work.right - self.work.left).min(px(460, self.dpi));
        let mut width = px(180, self.dpi);
        for i in items.iter().filter(|i| !i.separator) {
            let mut r: RECT = zeroed();
            DrawTextW(
                dc,
                wide(&i.label).as_ptr(),
                -1,
                &mut r,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            let mut v: RECT = zeroed();
            DrawTextW(
                dc,
                wide(&i.value).as_ptr(),
                -1,
                &mut v,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            width = width.max(r.right + v.right + px(72, self.dpi));
        }
        width = width.min(max);
        let heights = items
            .iter()
            .map(|i| {
                if i.separator {
                    return px(9, self.dpi);
                }
                let mut v: RECT = zeroed();
                DrawTextW(
                    dc,
                    wide(&i.value).as_ptr(),
                    -1,
                    &mut v,
                    DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
                );
                let mut r = g::rect(
                    0,
                    0,
                    (width - px(48, self.dpi) - v.right).max(px(70, self.dpi)),
                    0,
                );
                DrawTextW(
                    dc,
                    wide(&i.label).as_ptr(),
                    -1,
                    &mut r,
                    DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
                );
                px(34, self.dpi).max(r.bottom + px(16, self.dpi))
            })
            .collect();
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
        (width, heights)
    }
    unsafe fn arrange(&self) {
        let (rw, rh) = self.measure(&self.items);
        let pad = px(6, self.dpi);
        let height = rh.iter().sum::<i32>() + pad * 2;
        let sub = self.sub.get().map(|i| {
            let (w, h) = self.measure(&self.items[i].children);
            (w, h, i)
        });
        let sub_size = sub.as_ref().map(|(w, h, i)| {
            (
                *w,
                h.iter().sum::<i32>() + pad * 2,
                pad + rh[..*i].iter().sum::<i32>(),
            )
        });
        let mut p = placement(
            self.anchor,
            self.work,
            (rw, height),
            sub_size,
            px(4, self.dpi),
        );
        p.root.rect = local(p.root.rect, p.bounds);
        if let Some(s) = p.sub.as_mut() {
            s.rect = local(s.rect, p.bounds);
        }
        let rows = |r: RECT, heights: &[i32]| {
            let mut y = r.top + pad;
            heights
                .iter()
                .map(|h| {
                    let v = g::rect(r.left + pad, y, r.right - r.left - pad * 2, *h);
                    y += *h;
                    v
                })
                .collect::<Vec<_>>()
        };
        p.root.rows = rows(p.root.rect, &rh);
        if let (Some(s), Some((_, h, _))) = (p.sub.as_mut(), sub.as_ref()) {
            s.rows = rows(s.rect, h);
        }
        *self.layout.borrow_mut() = p.clone();
        let old = std::mem::take(&mut *self.buttons.borrow_mut());
        for (_, h) in old {
            DestroyWindow(h);
        }
        SetWindowPos(
            self.hwnd.get(),
            HWND_TOPMOST,
            p.bounds.left,
            p.bounds.top,
            p.bounds.right - p.bounds.left,
            p.bounds.bottom - p.bounds.top,
            SWP_NOACTIVATE,
        );
        let region = CreateRoundRectRgn(
            p.root.rect.left,
            p.root.rect.top,
            p.root.rect.right + 1,
            p.root.rect.bottom + 1,
            px(14, self.dpi),
            px(14, self.dpi),
        );
        if let Some(s) = &p.sub {
            let r = CreateRoundRectRgn(
                s.rect.left,
                s.rect.top,
                s.rect.right + 1,
                s.rect.bottom + 1,
                px(14, self.dpi),
                px(14, self.dpi),
            );
            CombineRgn(region, region, r, RGN_OR);
            DeleteObject(r);
        }
        if SetWindowRgn(self.hwnd.get(), region, 1) == 0 {
            DeleteObject(region);
        }
        let mut list = vec![];
        for (base, rects) in [
            (100, &p.root.rows),
            (
                1000,
                &p.sub.as_ref().map(|p| p.rows.clone()).unwrap_or_default(),
            ),
        ] {
            for (i, r) in rects.iter().enumerate() {
                let id = base + i;
                let item = self.item(id).unwrap();
                if item.separator {
                    continue;
                }
                let name = format!(
                    "{} {} {}",
                    item.label,
                    item.value,
                    if item.checked { "✓" } else { "" }
                );
                let h = CreateWindowExW(
                    0,
                    wide("BUTTON").as_ptr(),
                    wide(&name).as_ptr(),
                    WS_CHILD
                        | WS_VISIBLE
                        | WS_TABSTOP
                        | BS_OWNERDRAW as u32
                        | if item.enabled { 0 } else { WS_DISABLED },
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    self.hwnd.get(),
                    id as HMENU,
                    GetModuleHandleW(null()),
                    null(),
                );
                SetWindowSubclass(h, Some(button_proc), 1, 0);
                SendMessageW(h, WM_SETFONT, self.theme.normal as usize, 0);
                list.push((id, h));
            }
        }
        *self.buttons.borrow_mut() = list;
        InvalidateRect(self.hwnd.get(), null(), 0);
    }
    unsafe fn select(&self, id: Option<usize>) {
        self.hot.set(id);
        if let Some(id) = id {
            let h = self
                .buttons
                .borrow()
                .iter()
                .find(|b| b.0 == id)
                .map(|b| b.1);
            if let Some(h) = h {
                SetFocus(h);
            }
        }
        RedrawWindow(
            self.hwnd.get(),
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN,
        );
    }
    unsafe fn open_sub(&self, id: usize) {
        if id >= 1000 {
            return;
        }
        let i = id - 100;
        if self.items[i].children.is_empty() {
            return;
        }
        if self.sub.get() != Some(i) {
            self.sub.set(Some(i));
            #[cfg(test)]
            tests::SUB_OPENS.with(|v| v.set(v.get() + 1));
            self.arrange();
        }
        let first = self.items[i]
            .children
            .iter()
            .position(|i| i.enabled && !i.separator)
            .map(|i| 1000 + i);
        self.select(first);
    }
    unsafe fn execute(&self, id: usize) {
        let Some(i) = self.item(id) else {
            return;
        };
        if !i.enabled || i.separator {
            return;
        }
        if !i.children.is_empty() {
            self.open_sub(id);
        } else {
            self.choice.set(i.id);
            self.done.set(true);
        }
    }
    unsafe fn key(&self, key: u16) {
        match key {
            VK_ESCAPE | VK_LEFT if self.sub.get().is_some() => {
                let id = 100 + self.sub.replace(None).unwrap();
                self.arrange();
                self.select(Some(id));
            }
            VK_ESCAPE => self.done.set(true),
            VK_RETURN | VK_SPACE => {
                if let Some(id) = self.hot.get() {
                    self.execute(id);
                }
            }
            VK_RIGHT => {
                if let Some(id) = self.hot.get() {
                    self.open_sub(id);
                }
            }
            VK_UP | VK_DOWN | VK_HOME | VK_END => {
                let base = if self.hot.get().is_some_and(|id| id >= 1000) {
                    1000
                } else {
                    100
                };
                let rows = if base == 1000 {
                    &self.items[self.sub.get().unwrap()].children
                } else {
                    &self.items
                };
                let ids: Vec<_> = rows
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.enabled && !i.separator)
                    .map(|(i, _)| base + i)
                    .collect();
                if ids.is_empty() {
                    return;
                }
                let index = ids
                    .iter()
                    .position(|i| Some(*i) == self.hot.get())
                    .unwrap_or(0);
                let next = match key {
                    VK_HOME => 0,
                    VK_END => ids.len() - 1,
                    VK_UP => (index + ids.len() - 1) % ids.len(),
                    _ => (index + 1) % ids.len(),
                };
                self.select(Some(ids[next]));
            }
            _ => (),
        }
    }
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let p = self.layout.borrow();
        if let Some(s) = &p.sub {
            if let Some(i) = s.rows.iter().position(|r| contains(*r, x, y)) {
                return Some(1000 + i);
            }
        }
        p.root
            .rows
            .iter()
            .position(|r| contains(*r, x, y))
            .map(|i| 100 + i)
    }
    unsafe fn draw(&self, d: &DRAWITEMSTRUCT) {
        let Some(item) = self.item(d.CtlID as usize) else {
            return;
        };
        let dc = d.hDC;
        let r = d.rcItem;
        g::fill(dc, r, g::PANEL);
        if (self.hot.get() == Some(d.CtlID as usize)
            || self.sub.get().is_some_and(|i| 100 + i == d.CtlID as usize))
            && item.enabled
        {
            g::rounded(
                dc,
                g::rect(
                    r.left + px(2, self.dpi),
                    r.top + px(1, self.dpi),
                    r.right - r.left - px(4, self.dpi),
                    r.bottom - r.top - px(2, self.dpi),
                ),
                g::SELECT,
                g::SELECT,
                px(5, self.dpi),
            );
        }
        let pad = px(10, self.dpi);
        let suffix = if !item.children.is_empty() {
            " ›"
        } else if item.checked {
            " ✓"
        } else {
            ""
        };
        let value = format!("{}{suffix}", item.value);
        let mut measured: RECT = zeroed();
        let old = SelectObject(dc, self.theme.normal);
        DrawTextW(
            dc,
            wide(&value).as_ptr(),
            -1,
            &mut measured,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        let space = if value.is_empty() {
            0
        } else {
            measured.right + px(24, self.dpi)
        };
        g::label(
            dc,
            self.theme.normal,
            &item.label,
            g::rect(
                r.left + pad,
                r.top,
                r.right - r.left - pad * 2 - space,
                r.bottom - r.top,
            ),
            if item.enabled {
                g::TEXT
            } else {
                g::rgb(0x686B75)
            },
            DT_LEFT | DT_VCENTER | DT_WORDBREAK,
        );
        g::label(
            dc,
            self.theme.normal,
            &value,
            g::rect(
                r.right - pad - measured.right,
                r.top,
                measured.right,
                r.bottom - r.top,
            ),
            if item.enabled {
                g::MUTED
            } else {
                g::rgb(0x686B75)
            },
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }
}
unsafe extern "system" fn button_proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_GETDLGCODE => return DLGC_WANTALLKEYS as isize,
        WM_KEYDOWN => {
            SendMessageW(GetParent(h), m, w, l);
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(button_proc), 1);
        }
        _ => (),
    }
    DefSubclassProc(h, m, w, l)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            (*(l as *const CREATESTRUCTW)).lpCreateParams as isize,
        );
    }
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Data;
    if p.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let d = &*p;
    match m {
        WM_CLOSE => {
            d.done.set(true);
            return 0;
        }
        WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => d.done.set(true),
        WM_CAPTURECHANGED if l as HWND != h => d.done.set(true),
        WM_KEYDOWN => {
            d.key(w as u16);
            return 0;
        }
        WM_COMMAND => {
            d.execute(w & 0xffff);
            return 0;
        }
        WM_MOUSEMOVE => {
            let x = l as u16 as i16 as i32;
            let y = (l >> 16) as u16 as i16 as i32;
            let id = d
                .hit(x, y)
                .filter(|id| d.item(*id).is_some_and(|i| i.enabled && !i.separator));
            if id.is_some() && id != d.hot.get() {
                if let Some(id) = id {
                    if id < 1000 && d.sub.get().is_some_and(|s| 100 + s != id) {
                        d.sub.set(None);
                        d.arrange();
                    }
                }
                d.select(id);
                if let Some(id) = id {
                    if id < 1000 && d.item(id).is_some_and(|i| !i.children.is_empty()) {
                        d.open_sub(id);
                    }
                }
            }
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let id = d.hit(l as u16 as i16 as i32, (l >> 16) as u16 as i16 as i32);
            d.pressed.set(id);
            if id.is_none() {
                d.done.set(true);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let id = d.hit(l as u16 as i16 as i32, (l >> 16) as u16 as i16 as i32);
            if id.is_some() && id == d.pressed.get() {
                d.execute(id.unwrap());
            } else if id.is_none() {
                d.done.set(true);
            }
            return 0;
        }
        WM_DRAWITEM => {
            d.draw(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_ERASEBKGND => return 1,
        WM_DPICHANGED => {
            d.done.set(true);
            return 0;
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let target = BeginPaint(h, &mut ps);
            let p = d.layout.borrow().clone();
            if let Some(f) = Frame::new(
                target,
                p.bounds.right - p.bounds.left,
                p.bounds.bottom - p.bounds.top,
            ) {
                g::fill(
                    f.dc,
                    g::rect(
                        0,
                        0,
                        p.bounds.right - p.bounds.left,
                        p.bounds.bottom - p.bounds.top,
                    ),
                    g::PANEL,
                );
                for panel in std::iter::once(&p.root).chain(p.sub.iter()) {
                    g::rounded(f.dc, panel.rect, g::PANEL, g::BORDER, px(7, d.dpi));
                    for r in &panel.rows {
                        if r.bottom - r.top == px(9, d.dpi) {
                            g::fill(
                                f.dc,
                                g::rect(
                                    r.left + px(6, d.dpi),
                                    (r.top + r.bottom) / 2,
                                    r.right - r.left - px(12, d.dpi),
                                    px(1, d.dpi),
                                ),
                                g::BORDER,
                            );
                        }
                    }
                }
            }
            EndPaint(h, &ps);
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(h, m, w, l)
}
pub unsafe fn show(owner: HWND, anchor: RECT, items: Vec<Item>, dpi: u32) -> u32 {
    if ACTIVE.with(|h| !h.get().is_null()) {
        dismiss();
        return 0;
    }
    let mut monitor: MONITORINFO = zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(
        MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST),
        &mut monitor,
    );
    let d = Box::new(Data {
        items,
        theme: Theme::new(dpi),
        dpi,
        anchor,
        work: monitor.rcWork,
        hwnd: Cell::new(null_mut()),
        hot: Cell::new(None),
        sub: Cell::new(None),
        done: Cell::new(false),
        choice: Cell::new(0),
        layout: RefCell::new(Placement::default()),
        buttons: RefCell::new(vec![]),
        pressed: Cell::new(None),
    });
    let class = wide("PortaDarkMenu");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = GetModuleHandleW(null());
    wc.lpszClassName = class.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.as_ptr(),
        wide(crate::i18n::tr(crate::i18n::Text::MenuTitle)).as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        0,
        0,
        1,
        1,
        owner,
        null_mut(),
        wc.hInstance,
        (&*d as *const Data).cast(),
    );
    if h.is_null() {
        return 0;
    }
    d.hwnd.set(h);
    d.arrange();
    ACTIVE.with(|v| v.set(h));
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetCapture(h);
    d.select(
        d.items
            .iter()
            .position(|i| i.enabled && !i.separator)
            .map(|i| 100 + i),
    );
    #[cfg(test)]
    tests::exercise_on_open(&d);
    let mut msg: MSG = zeroed();
    while !d.done.get() {
        let r = GetMessageW(&mut msg, null_mut(), 0, 0);
        if r <= 0 {
            if r == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    ACTIVE.with(|v| v.set(null_mut()));
    if GetCapture() == h {
        ReleaseCapture();
    }
    DestroyWindow(h);
    if IsWindowVisible(owner) != 0 {
        SetFocus(owner);
    }
    d.choice.get()
}
#[cfg(test)]
mod tests {
    use super::*;
    thread_local! {static EXERCISE:Cell<bool>=const{Cell::new(false)};pub(super) static SUB_OPENS:Cell<u32>=const{Cell::new(0)};}
    pub(super) unsafe fn exercise_on_open(d: &Data) {
        if !EXERCISE.with(|v| v.get()) {
            return;
        }
        // Deterministic native dispatch: do not depend on desktop foreground policy
        // or user mouse movement between timer ticks. Production has no hook.
        let send = |key| SendMessageW(d.hwnd.get(), WM_KEYDOWN, key as usize, 0);
        send(VK_HOME);
        send(VK_DOWN);
        assert_eq!(d.hot.get(), Some(102));
        send(VK_RIGHT);
        assert_eq!(d.sub.get(), Some(2));
        assert_eq!(d.hot.get(), Some(1000));
        send(VK_DOWN);
        assert_eq!(d.hot.get(), Some(1001));
        send(VK_LEFT);
        assert_eq!(d.sub.get(), None);
        send(VK_RIGHT);
        assert_eq!(d.sub.get(), Some(2));
        RedrawWindow(
            d.hwnd.get(),
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
        send(VK_ESCAPE);
        assert_eq!(d.sub.get(), None);
        send(VK_ESCAPE);
        assert!(d.done.get());
    }
    #[test]
    #[ignore = "Native popup exercise and 100-cycle resource check; run separately"]
    fn popup_keyboard_and_lifetime() {
        unsafe {
            let owner = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide("Menu validation owner").as_ptr(),
                WS_OVERLAPPEDWINDOW,
                20,
                20,
                320,
                240,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!owner.is_null());
            let items = vec![
                Item::action(42, "Launch at Windows sign-in"),
                Item::separator(),
                Item::sub(
                    "Language",
                    "English",
                    vec![
                        Item::action(152, "日本語"),
                        Item::action(153, "English").checked(true),
                    ],
                ),
                Item::action(107, "Launcher shortcut").value("Shift + Space"),
                Item::action(0, "Disabled information").disabled(),
            ];
            let run = |dpi| {
                EXERCISE.with(|v| v.set(true));
                SUB_OPENS.with(|s| s.set(0));
                let result = show(owner, g::rect(300, 100, 0, 0), items.clone(), dpi);
                EXERCISE.with(|v| v.set(false));
                assert_eq!(result, 0);
                assert!(SUB_OPENS.with(|s| s.get()) >= 2);
                assert!(ACTIVE.with(|h| h.get().is_null()));
            };
            for _ in 0..5 {
                run(96);
            }
            for dpi in [120, 144, 192] {
                run(dpi);
            }
            let before = crate::metrics::current("menus_before");
            for _ in 0..100 {
                run(96);
            }
            let after = crate::metrics::current("menus_after");
            // Windows may release a cached object during the exercise.
            // Reject growth, while allowing legitimate cleanup.
            assert!(after.gdi_objects <= before.gdi_objects);
            assert!(after.user_objects <= before.user_objects);
            assert!(GetCapture().is_null());
            std::fs::create_dir_all(".verification/final").unwrap();
            std::fs::write(
                ".verification/final/menu-stress.json",
                serde_json::to_vec_pretty(&vec![before, after]).unwrap(),
            )
            .unwrap();
            DestroyWindow(owner);
        }
    }
    #[test]
    fn edges_and_dpi() {
        for dpi in [96, 120, 144, 192] {
            for work in [
                g::rect(0, 0, 1920, 1080),
                g::rect(-1600, -100, 1600, 900),
                g::rect(0, 0, 320, 480),
            ] {
                for (x, y) in [(work.left, work.top), (work.right, work.bottom)] {
                    let p = placement(
                        g::rect(x, y, 0, 0),
                        work,
                        (px(320, dpi), px(140, dpi)),
                        Some((px(150, dpi), px(85, dpi), px(70, dpi))),
                        px(4, dpi),
                    );
                    assert!(
                        p.bounds.left >= work.left
                            && p.bounds.top >= work.top
                            && p.bounds.right <= work.right
                            && p.bounds.bottom <= work.bottom
                    );
                }
            }
        }
    }
}
