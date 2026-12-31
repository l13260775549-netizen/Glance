//! Window procedure, monitor enumeration and notification area events.
use super::*;
// The tray callback runs synchronously on the window's owning thread.
thread_local! {pub(super) static MENU_LANG:Cell<Language>=const{Cell::new(Language::En)};}
thread_local! {pub(super) static QUEUE:RefCell<Vec<Event>>=const{RefCell::new(Vec::new())};}
thread_local! {pub(super) static GAME_MODE:Cell<bool>=const{Cell::new(true)};}
pub(super) fn push(e: Event) {
    QUEUE.with(|v| v.borrow_mut().push(e))
}
pub(super) unsafe fn create_tray_menu() -> HMENU {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return menu;
    }
    let lang = MENU_LANG.get();
    for (id, msg) in MENU {
        let s = msg.map_or("", |key| lang.text(key));
        if AppendMenuW(
            menu,
            if id == 0 {
                MF_SEPARATOR
            } else if id == 8 && GAME_MODE.get() {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            },
            id as usize,
            wide(s).as_ptr(),
        ) == 0
        {
            DestroyMenu(menu);
            return null_mut();
        }
    }
    menu
}
unsafe fn context(hwnd: HWND) {
    let menu = create_tray_menu();
    if menu.is_null() {
        return;
    }
    let p = mouse();
    SetForegroundWindow(hwnd);
    let tag = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
        p.x as i32,
        p.y as i32,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    if let Some(action) = Action::from_menu(tag as isize) {
        push(Event::Exec(action))
    }
    PostMessageW(hwnd, WM_NULL, 0, 0);
}
pub(super) unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 => {
            return HTTRANSPARENT as isize
        }
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            push(Event::Down(mouse()))
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            push(Event::Up(mouse()))
        }
        WM_MOUSEMOVE => push(Event::Move(mouse())),
        WM_RBUTTONUP => push(Event::Menu),
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) as u16 as i16) as f32 / 120.;
            push(Event::Wheel(delta, GetKeyState(VK_MENU as i32) < 0));
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => push(Event::Display),
        WM_SETFOCUS | WM_KILLFOCUS => push(Event::Focus(msg == WM_SETFOCUS)),
        WM_CLOSE | WM_ENDSESSION => push(Event::End),
        WM_DROPFILES => {
            let h = w as HDROP;
            if let Some(p) = dropped(h) {
                push(Event::Drop(p))
            }
            DragFinish(h)
        }
        WM_KEYDOWN => {
            if w == VK_ESCAPE as usize {
                push(Event::Escape)
            } else if w == 0x56usize && GetKeyState(VK_CONTROL as i32) < 0 {
                push(Event::Paste)
            }
        }
        TRAY => match l as u32 {
            WM_LBUTTONUP => push(Event::Exec(Action::Settings)),
            WM_RBUTTONUP => context(hwnd),
            _ => {}
        },
        REFRESH => {}
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}
pub(super) unsafe extern "system" fn enumerate(
    m: HMONITOR,
    _: HDC,
    _: *mut RECT,
    out: LPARAM,
) -> BOOL {
    let mut info: MONITORINFOEXW = zeroed();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
        let rects = &mut *(out as *mut Vec<Screen>);
        let a = info.monitorInfo.rcWork;
        let (mut x, mut y) = (96u32, 96u32);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let dpi = (x as f32 / 96.).max(1.);
        let id = info
            .szDevice
            .iter()
            .fold(0i64, |h, t| h.wrapping_mul(31).wrapping_add(*t as i64));
        let screen = Screen {
            id,
            area: rect(
                a.left as f32,
                a.top as f32,
                (a.right - a.left) as f32,
                (a.bottom - a.top) as f32,
            ),
            unit: dpi,
            pixels: dpi,
        };
        if info.monitorInfo.dwFlags & 1 != 0 {
            rects.insert(0, screen)
        } else {
            rects.push(screen)
        }
    }
    1
}
pub(super) unsafe fn tray(hwnd: HWND, icon: HICON, mode: u32) -> bool {
    let mut data: NOTIFYICONDATAW = zeroed();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.hIcon = icon;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = TRAY;
    let text = wide(MENU_LANG.get().text(Msg::Tray));
    data.szTip[..text.len()].copy_from_slice(&text);
    Shell_NotifyIconW(mode, &data) != 0
}
