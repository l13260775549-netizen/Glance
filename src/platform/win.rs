//! Win32 non-activating layered window, notification area icon and optional
//! system acrylic. The backdrop is a separate, input-transparent owned surface.
use crate::{
    config::{self, Launch},
    desktop::{Event, Native},
    draw::Appearance,
    geometry::*,
    i18n::{Language, Msg, MENU},
    layout::Action,
};
use image::RgbaImage;
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, OsStr, OsString},
    io,
    mem::{size_of, zeroed},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::{null, null_mut},
};
use tiny_skia::Pixmap;
use windows_sys::Win32::{
    Foundation::*,
    Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
    Graphics::{Dwm::*, Gdi::*},
    System::{
        DataExchange::*, Diagnostics::ToolHelp::*, LibraryLoader::GetModuleHandleW, Memory::*,
        Registry::*,
    },
    UI::{
        Accessibility::HIGHCONTRASTW,
        Controls::{Dialogs::*, MARGINS},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::*,
    },
};

const TRAY: u32 = WM_APP + 21;
const REFRESH: u32 = WM_APP + 22;
const STARTKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP: &str = "Glance";
const LEGACY_APP: &str = "CodexIsland";
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn personalized(key: &str) -> bool {
    let mut value = 1u32;
    let mut size = 4u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide(key).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut _ as _,
            &mut size,
        )
    };
    result != ERROR_SUCCESS || value != 0
}
fn path(buf: &[u16]) -> PathBuf {
    OsString::from_wide(&buf[..buf.iter().position(|&s| s == 0).unwrap_or(buf.len())]).into()
}
unsafe fn mouse() -> Point {
    let mut p = zeroed();
    GetCursorPos(&mut p);
    Point::new(p.x as f32, p.y as f32)
}
unsafe fn dropped(h: HDROP) -> Option<PathBuf> {
    let len = DragQueryFileW(h, 0, null_mut(), 0);
    if len == 0 || len > 32767 {
        return None;
    }
    let mut file = vec![0u16; len as usize + 1];
    DragQueryFileW(h, 0, file.as_mut_ptr(), len + 1);
    Some(path(&file))
}
pub fn system_language() -> Language {
    unsafe {
        let mut count = 0;
        let mut size = 0;
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, null_mut(), &mut size) == 0
            || size == 0
        {
            return Language::default();
        }
        let mut data = vec![0u16; size as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, data.as_mut_ptr(), &mut size)
            == 0
        {
            return Language::default();
        }
        Language::preferred(
            data.split(|n| *n == 0)
                .take(count as usize)
                .map(String::from_utf16_lossy),
        )
    }
}
// The tray callback runs synchronously on the window's owning thread.
thread_local! {static MENU_LANG:Cell<Language>=const{Cell::new(Language::En)};}
thread_local! {static QUEUE:RefCell<Vec<Event>>=const{RefCell::new(Vec::new())};}
fn push(e: Event) {
    QUEUE.with(|v| v.borrow_mut().push(e))
}
unsafe fn create_tray_menu() -> HMENU {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return menu;
    }
    let lang = MENU_LANG.get();
    for (id, msg) in MENU {
        let s = msg.map_or("", |key| lang.text(key));
        if AppendMenuW(
            menu,
            if id == 0 { MF_SEPARATOR } else { MF_STRING },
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
unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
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
unsafe extern "system" fn enumerate(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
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
unsafe fn tray(hwnd: HWND, icon: HICON, mode: u32) -> bool {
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
unsafe fn backdrop(instance: HINSTANCE) -> HWND {
    let name = wide("GlanceBackdropWindow");
    let mut cls: WNDCLASSW = zeroed();
    cls.hInstance = instance;
    cls.lpfnWndProc = Some(DefWindowProcW);
    cls.lpszClassName = name.as_ptr();
    RegisterClassW(&cls);
    let b = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        name.as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if b.is_null() {
        return b;
    }
    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    let value = DWMSBT_TRANSIENTWINDOW;
    if DwmExtendFrameIntoClientArea(b, &margins) != 0
        || DwmSetWindowAttribute(
            b,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &value as *const _ as _,
            4,
        ) != 0
    {
        DestroyWindow(b);
        return null_mut();
    }
    b
}
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    data: *mut u8,
    w: i32,
    h: i32,
}
impl Surface {
    unsafe fn create(w: i32, h: i32) -> Option<Self> {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut bytes: *mut c_void = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bytes, null_mut(), 0);
        if bmp.is_null() || bytes.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp);
        Some(Self {
            dc,
            bmp,
            old,
            data: bytes.cast(),
            w,
            h,
        })
    }
    unsafe fn blit(&mut self, window: HWND, pixels: &Pixmap, target: Rect) -> bool {
        let buf = std::slice::from_raw_parts_mut(self.data, pixels.data().len());
        for (to, &[r, g, b, a]) in buf
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(pixels.data().as_chunks::<4>().0)
        {
            *to = [b, g, r, a]
        }
        let src = POINT { x: 0, y: 0 };
        let dst = POINT {
            x: target.x as i32,
            y: target.y as i32,
        };
        let size = SIZE {
            cx: self.w,
            cy: self.h,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            window,
            null_mut(),
            &dst,
            &size,
            self.dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
pub struct Host {
    hwnd: HWND,
    back: HWND,
    theme: Option<Appearance>,
    icon: HICON,
    owns_icon: bool,
    show: bool,
    front: Option<bool>,
    frame: Rect,
    diameter: i32,
    prior: Point,
    layer: Option<Surface>,
    ok: bool,
    open: bool,
    outside: bool,
    escape: bool,
    taskbar: u32,
    registered: bool,
}
impl Host {
    pub fn new(lang: Language) -> Self {
        MENU_LANG.set(lang);
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(null());
            let name = wide("GlanceProgressWindow");
            let mut icon = LoadIconW(instance, 101usize as _);
            if icon.is_null() {
                icon = LoadIconW(null_mut(), IDI_APPLICATION)
            }
            let mut cls: WNDCLASSW = zeroed();
            cls.hInstance = instance;
            cls.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            cls.lpszClassName = name.as_ptr();
            cls.lpfnWndProc = Some(wnd);
            cls.hIcon = icon;
            RegisterClassW(&cls);
            let back = backdrop(instance);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_ACCEPTFILES,
                name.as_ptr(),
                wide(lang.text(Msg::App)).as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                back,
                null_mut(),
                instance,
                null(),
            );
            assert!(!hwnd.is_null(), "could not create desktop window");
            DragAcceptFiles(hwnd, 1);
            // Pick the exact small-icon representation at the taskbar DPI,
            // independently of the 32 px class icon. LoadImage returns an
            // owned handle unless LR_SHARED is requested.
            let size = GetSystemMetrics(SM_CXSMICON);
            let small = LoadImageW(
                instance,
                101usize as _,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            ) as HICON;
            let owns_icon = !small.is_null();
            if owns_icon {
                icon = small;
            }
            let registered = tray(hwnd, icon, NIM_ADD);
            Self {
                hwnd,
                back,
                theme: None,
                icon,
                owns_icon,
                registered,
                show: false,
                front: None,
                frame: Rect::default(),
                diameter: 0,
                prior: Point::default(),
                layer: None,
                ok: false,
                open: false,
                escape: false,
                outside: false,
                taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            }
        }
    }
}

impl Native for Host {
    fn set_language(&mut self, lang: Language) {
        MENU_LANG.set(lang);
        unsafe {
            SetWindowTextW(self.hwnd, wide(lang.text(Msg::App)).as_ptr());
            if !self.registered || !tray(self.hwnd, self.icon, NIM_MODIFY) {
                self.registered = tray(self.hwnd, self.icon, NIM_ADD);
            }
        }
    }

    fn screens(&self) -> Vec<Screen> {
        unsafe {
            let mut v: Vec<Screen> = vec![];
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(enumerate),
                &mut v as *mut _ as isize,
            );
            v
        }
    }
    fn native_blur(&self) -> bool {
        !self.back.is_null()
    }
    fn appearance(&mut self) -> Appearance {
        let current = if personalized("AppsUseLightTheme") {
            Appearance::Light
        } else {
            Appearance::Dark
        };
        if self.theme != Some(current) && self.native_blur() {
            let dark = i32::from(current == Appearance::Dark);
            unsafe {
                DwmSetWindowAttribute(
                    self.back,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    &dark as *const _ as _,
                    4,
                );
            }
        }
        self.theme = Some(current);
        current
    }
    fn accessibility(&self) -> (bool, bool) {
        unsafe {
            let mut animate = 1i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut animate as *mut _ as _,
                0,
            );
            let mut contrast: HIGHCONTRASTW = zeroed();
            contrast.cbSize = size_of::<HIGHCONTRASTW>() as u32;
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                &mut contrast as *mut _ as _,
                0,
            );
            (
                animate == 0,
                !personalized("EnableTransparency") || contrast.dwFlags & 1 != 0,
            )
        }
    }
    fn wake(&self) -> Box<dyn Fn() + Send> {
        let h = self.hwnd as usize;
        Box::new(move || unsafe {
            PostMessageW(h as HWND, REFRESH, 0, 0);
        })
    }
    fn running(&self) -> bool {
        unsafe {
            let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if h == INVALID_HANDLE_VALUE {
                return true;
            }
            let mut p: PROCESSENTRY32W = zeroed();
            p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            if Process32FirstW(h, &mut p) != 0 {
                loop {
                    let name = path(&p.szExeFile).to_string_lossy().to_lowercase();
                    if matches!(
                        name.as_str(),
                        "codex.exe" | "chatgpt.exe" | "codex-desktop.exe"
                    ) {
                        found = true;
                        break;
                    }
                    if Process32NextW(h, &mut p) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(h);
            found
        }
    }
    fn set_visible(&mut self, show: bool) {
        unsafe {
            if self.show == show {
                return;
            }
            let flag = if show { SW_SHOWNOACTIVATE } else { SW_HIDE };
            if !self.back.is_null() {
                ShowWindow(self.back, flag);
            }
            ShowWindow(self.hwnd, flag);
            self.show = show;
        }
    }
    fn present(&mut self, frame: Rect, r: f32, _: Screen, pin: bool, pixels: &Pixmap) {
        unsafe {
            let top = if pin { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let (w, h) = (pixels.width() as i32, pixels.height() as i32);
            let resize = self.layer.as_ref().is_none_or(|s| (s.w, s.h) != (w, h));
            let pin_changed = self.front != Some(pin);
            if pin_changed {
                if !self.back.is_null() {
                    SetWindowPos(
                        self.back,
                        top,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
                    );
                }
                SetWindowPos(
                    self.hwnd,
                    top,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
                );
                self.front = Some(pin);
            }
            if resize {
                self.layer = Surface::create(w, h)
            }
            if !self.back.is_null() {
                let d = (2. * r).round().min(w.min(h) as f32) as i32;
                if resize || d != self.diameter {
                    let region = CreateRoundRectRgn(1, 1, w, h, d, d);
                    if !region.is_null() {
                        if SetWindowRgn(self.back, region, 0) == 0 {
                            DeleteObject(region);
                        } else {
                            self.diameter = d;
                        }
                    }
                }
                // Numeric updates alone need only the foreground bitmap.
                if resize || pin_changed || self.frame != frame {
                    SetWindowPos(
                        self.back,
                        self.hwnd,
                        frame.x as i32,
                        frame.y as i32,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                }
            }
            self.ok = self
                .layer
                .as_mut()
                .is_some_and(|s| s.blit(self.hwnd, pixels, frame));
            self.frame = frame;
        }
    }
    fn events(&mut self, ms: u32, panel_open: bool, track: bool) -> Vec<Event> {
        unsafe {
            if self.open != panel_open {
                if panel_open {
                    let level = if self.front == Some(true) {
                        HWND_TOPMOST
                    } else {
                        HWND_TOP
                    };
                    SetWindowPos(
                        self.hwnd,
                        level,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
                    );
                }
                self.open = panel_open
            }
            MsgWaitForMultipleObjectsEx(0, null(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m: MSG = zeroed();
            for _ in 0..64 {
                if PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if m.message == WM_QUIT {
                    push(Event::End);
                    break;
                }
                if m.message == self.taskbar {
                    self.registered = tray(self.hwnd, self.icon, NIM_ADD)
                }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let p = mouse();
            if p != self.prior && (track || self.frame.contains(p)) {
                self.prior = p;
                push(Event::Move(p))
            }
            if panel_open {
                let down = GetAsyncKeyState(VK_LBUTTON as i32) < 0;
                if down && !self.outside && !self.frame.contains(p) {
                    push(Event::Outside)
                }
                self.outside = down;
                let esc = GetAsyncKeyState(VK_ESCAPE as i32) < 0;
                if esc && !self.escape {
                    push(Event::Escape)
                }
                self.escape = esc;
            }
            QUEUE.with(|v| std::mem::take(&mut *v.borrow_mut()))
        }
    }
    fn pick(&mut self) -> Option<PathBuf> {
        unsafe {
            let mut info: OPENFILENAMEW = zeroed();
            let lang = MENU_LANG.get();
            let filter = wide(format!(
                "{} (*.jpg, *.png, *.webp)\0*.jpg;*.jpeg;*.png;*.webp\0",
                lang.text(Msg::Avatar)
            ));
            let title = wide(lang.text(Msg::PickerTitle));
            let mut buf = vec![0u16; 32768];
            info.lStructSize = size_of::<OPENFILENAMEW>() as u32;
            info.hwndOwner = self.hwnd;
            info.lpstrFilter = filter.as_ptr();
            info.lpstrTitle = title.as_ptr();
            info.lpstrFile = buf.as_mut_ptr();
            info.nMaxFile = buf.len() as u32;
            info.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
            if GetOpenFileNameW(&mut info) == 0 {
                None
            } else {
                Some(path(&buf))
            }
        }
    }
    fn paste(&mut self) -> Result<RgbaImage, Msg> {
        unsafe {
            if OpenClipboard(self.hwnd) == 0 {
                return Err(Msg::ClipboardBusy);
            }
            let result = paste();
            CloseClipboard();
            result
        }
    }
    fn copy(&mut self, s: &str) -> bool {
        unsafe {
            let data = wide(s);
            if OpenClipboard(self.hwnd) == 0 {
                return false;
            }
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
            let mut ok = false;
            if !h.is_null() {
                let dst = GlobalLock(h) as *mut u16;
                if !dst.is_null() {
                    std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
                    GlobalUnlock(h);
                    if EmptyClipboard() != 0 {
                        ok = !SetClipboardData(13, h).is_null()
                    }
                }
                if !ok {
                    GlobalFree(h);
                }
            }
            CloseClipboard();
            ok
        }
    }
    fn follow_link(&mut self, s: &str) -> bool {
        unsafe {
            let mut info: SHELLEXECUTEINFOW = zeroed();
            let url = wide(s);
            let verb = wide("open");
            info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_FLAG_NO_UI;
            info.hwnd = self.hwnd;
            info.lpFile = url.as_ptr();
            info.lpVerb = verb.as_ptr();
            info.nShow = SW_SHOWNORMAL;
            ShellExecuteExW(&mut info) != 0 && info.hInstApp as usize > 32
        }
    }
    fn startup(&mut self, mode: Launch) -> io::Result<()> {
        set_login_value(STARTKEY, &std::env::current_exe()?, mode)
    }
    fn material(&self) -> &'static str {
        if self.native_blur() {
            "DWM acrylic"
        } else {
            "layered"
        }
    }
    fn association(&self) -> bool {
        unsafe {
            let mut key = null_mut();
            let ok = RegOpenKeyExW(
                HKEY_CLASSES_ROOT,
                wide("codex").as_ptr(),
                0,
                KEY_READ,
                &mut key,
            ) == ERROR_SUCCESS;
            if ok {
                RegCloseKey(key);
            }
            ok
        }
    }
    fn holds_input_focus(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd || GetFocus() == self.hwnd }
    }
    fn verify(&mut self, index: usize) -> bool {
        unsafe {
            if index > 0 {
                if !self.owns_icon || self.icon.is_null() {
                    return false;
                }
                let mut name = [0u16; 64];
                let len = GetWindowTextW(self.hwnd, name.as_mut_ptr(), name.len() as i32);
                if String::from_utf16_lossy(&name[..len as usize]) != MENU_LANG.get().text(Msg::App)
                {
                    return false;
                }
                let menu = create_tray_menu();
                if menu.is_null() {
                    return false;
                }
                let matches = MENU.iter().all(|(id, key)| {
                    let Some(key) = key else { return true };
                    let mut buf = [0u16; 128];
                    let len = GetMenuStringW(
                        menu,
                        *id as u32,
                        buf.as_mut_ptr(),
                        buf.len() as i32,
                        MF_BYCOMMAND,
                    );
                    len > 0
                        && String::from_utf16_lossy(&buf[..len as usize])
                            == MENU_LANG.get().text(*key)
                });
                DestroyMenu(menu);
                if !matches {
                    return false;
                }
            }
            if let Some(folder) = std::env::var_os("ISLAND_SMOKE_DIR") {
                // Only read our private DIB, never any screen or another window.
                let path = PathBuf::from(folder);
                let Some(dib) = self.layer.as_ref() else {
                    return false;
                };
                if std::fs::create_dir_all(&path).is_err() {
                    return false;
                }
                let (w, h) = (dib.w as u32, dib.h as u32);
                let bgra = std::slice::from_raw_parts(dib.data, (w * h * 4) as usize);
                let mut frame = Pixmap::new(w, h).unwrap();
                for (dst, &[b, g, r, a]) in frame
                    .data_mut()
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(bgra.as_chunks::<4>().0)
                {
                    *dst = [r, g, b, a];
                }
                if !crate::draw::valid_surface(&frame)
                    || crate::draw::image_of(&frame)
                        .save(path.join(format!("native-{index:02}.png")))
                        .is_err()
                {
                    return false;
                }
            }
            let mut b: RECT = zeroed();
            GetWindowRect(self.hwnd, &mut b);
            self.ok
                && IsWindowVisible(self.hwnd) != 0
                && ((b.right - b.left) as f32 - self.frame.w).abs() < 1.1
                && ((b.bottom - b.top) as f32 - self.frame.h).abs() < 1.1
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if self.registered {
                tray(self.hwnd, self.icon, NIM_DELETE);
            }
            if self.owns_icon {
                DestroyIcon(self.icon);
            }
            DestroyWindow(self.hwnd);
            if !self.back.is_null() {
                DestroyWindow(self.back);
            }
        }
    }
}
unsafe fn paste() -> Result<RgbaImage, Msg> {
    let files = GetClipboardData(15);
    if !files.is_null() {
        if let Some(p) = dropped(files) {
            return config::read_avatar(&p);
        }
    }
    let png = RegisterClipboardFormatW(wide("PNG").as_ptr());
    for fmt in [png, 17, 8] {
        let h = GetClipboardData(fmt);
        if h.is_null() {
            continue;
        }
        let n = GlobalSize(h);
        if !(12..=128 * 1024 * 1024).contains(&n) {
            continue;
        }
        let ptr = GlobalLock(h) as *const u8;
        if ptr.is_null() {
            continue;
        }
        let data = std::slice::from_raw_parts(ptr, n).to_vec();
        GlobalUnlock(h);
        let result = if fmt == png {
            config::decode_avatar(&data)
        } else {
            crate::clipboard::dib(&data)
        };
        if result.is_ok() {
            return result;
        }
    }
    Err(Msg::ClipboardEmpty)
}

fn login_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --login", exe.display())
}

fn read_login_value(subkey: &str, name: &str) -> io::Result<Option<String>> {
    let mut data = vec![0u16; 32768];
    let mut n = (data.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut n,
        )
    };
    match rc {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => {
            let text = &data[..n as usize / 2];
            Ok(Some(String::from_utf16_lossy(
                text.strip_suffix(&[0]).unwrap_or(text),
            )))
        }
        _ => Err(io::Error::from_raw_os_error(rc as i32)),
    }
}

fn legacy_login_matches(subkey: &str, exe: &std::path::Path) -> io::Result<bool> {
    let Some(old) = read_login_value(subkey, LEGACY_APP)? else {
        return Ok(false);
    };
    if old.eq_ignore_ascii_case(&login_command(&exe.with_file_name("CodexIsland.exe"))) {
        return Ok(true);
    }
    // The ZIP's top-level folder was renamed as well as its executable.
    Ok(exe.ends_with(r"Glance\Glance.exe")
        && exe.ancestors().nth(2).is_some_and(|base| {
            old.eq_ignore_ascii_case(&login_command(&base.join(r"Codex Island\CodexIsland.exe")))
        }))
}

pub fn migrate_login(mode: Launch) -> io::Result<()> {
    migrate_login_at(STARTKEY, &std::env::current_exe()?, mode)
}
fn migrate_login_at(subkey: &str, exe: &std::path::Path, mode: Launch) -> io::Result<()> {
    if mode == Launch::Manual || !exe.ends_with("Glance.exe") || !legacy_login_matches(subkey, exe)?
    {
        return Ok(());
    }
    let new = login_command(exe);
    match read_login_value(subkey, APP)? {
        Some(value) if !value.eq_ignore_ascii_case(&new) => return Ok(()),
        None => write_login_value(subkey, APP, Some(&new))?,
        _ => {}
    }
    write_login_value(subkey, LEGACY_APP, None)
}
fn set_login_value(subkey: &str, exe: &std::path::Path, mode: Launch) -> io::Result<()> {
    let new = login_command(exe);
    if let Some(existing) = read_login_value(subkey, APP)? {
        if !existing.eq_ignore_ascii_case(&new)
            && !existing
                .to_ascii_lowercase()
                .ends_with("\\glance.exe\" --login")
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Glance login name in use",
            ));
        }
    }
    write_login_value(
        subkey,
        APP,
        (mode != Launch::Manual).then_some(new.as_str()),
    )?;
    if legacy_login_matches(subkey, exe)? {
        write_login_value(subkey, LEGACY_APP, None)?;
    }
    Ok(())
}
fn write_login_value(subkey: &str, name: &str, command: Option<&str>) -> io::Result<()> {
    unsafe {
        let mut key = null_mut();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        );
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let res = if let Some(command) = command {
            let val = wide(command);
            RegSetValueExW(
                key,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                val.as_ptr() as _,
                (val.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, wide(name).as_ptr())
        };
        RegCloseKey(key);
        if res == ERROR_SUCCESS || command.is_none() && res == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(res as i32))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_only_our_existing_windows_login_command() {
        let key = format!(
            r"Software\Glance-Rename-Test-{}-{}",
            std::process::id(),
            crate::model::now()
        );
        assert_ne!(key, STARTKEY);
        let exe = std::path::Path::new(r"C:\Apps\Glance\Glance.exe");
        let old = r#""C:\Apps\Codex Island\CodexIsland.exe" --login"#;
        let different = r#""C:\Other\Different.exe" --start"#;
        let get = |name| read_login_value(&key, name).unwrap();
        migrate_login_at(&key, exe, Launch::Login).unwrap();
        assert_eq!(get(APP), None);
        write_login_value(&key, LEGACY_APP, Some(old)).unwrap();
        migrate_login_at(&key, exe, Launch::Manual).unwrap();
        assert_eq!(get(APP), None);
        write_login_value(&key, APP, Some(different)).unwrap();
        migrate_login_at(&key, exe, Launch::Follow).unwrap();
        assert_eq!(get(APP).as_deref(), Some(different));
        assert_eq!(get(LEGACY_APP).as_deref(), Some(old));
        assert!(set_login_value(&key, exe, Launch::Manual).is_err());
        write_login_value(&key, APP, None).unwrap();
        for legacy in [old, r#""C:\Apps\Glance\CodexIsland.exe" --login"#] {
            write_login_value(&key, LEGACY_APP, Some(legacy)).unwrap();
            migrate_login_at(&key, exe, Launch::Follow).unwrap();
            migrate_login_at(&key, exe, Launch::Login).unwrap();
            assert_eq!(get(APP), Some(login_command(exe)));
            assert_eq!(get(LEGACY_APP), None);
            set_login_value(&key, exe, Launch::Manual).unwrap();
        }
        write_login_value(&key, LEGACY_APP, Some(different)).unwrap();
        migrate_login_at(&key, exe, Launch::Follow).unwrap();
        assert_eq!(get(APP), None);
        assert_eq!(get(LEGACY_APP).as_deref(), Some(different));
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&key).as_ptr()) },
            ERROR_SUCCESS
        );
    }
    // Exercise the same writer as the tray, using a private test key that has
    // no startup behavior. Never touch the user's real Run key during tests.
    #[test]
    fn login_values_are_quoted_unicode_and_reversible() {
        let key = format!(
            r"Software\Glance-Test-{}-{}",
            std::process::id(),
            crate::model::now()
        );
        let exe = std::path::Path::new(r"C:\程序 文件\Glance\Glance.exe");
        let query = || {
            let mut buff = [0u16; 512];
            let mut n = std::mem::size_of_val(&buff) as u32;
            let rc = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    wide(&key).as_ptr(),
                    wide(APP).as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    buff.as_mut_ptr().cast(),
                    &mut n,
                )
            };
            match rc {
                ERROR_FILE_NOT_FOUND => None,
                ERROR_SUCCESS => Some(String::from_utf16(&buff[..n as usize / 2 - 1]).unwrap()),
                _ => panic!("registry error {rc}"),
            }
        };
        assert_ne!(key, STARTKEY);
        assert_eq!(query(), None);
        for mode in [Launch::Login, Launch::Follow] {
            set_login_value(&key, exe, mode).unwrap();
            assert_eq!(query(), Some(format!("\"{}\" --login", exe.display())));
        }
        set_login_value(&key, exe, Launch::Manual).unwrap();
        set_login_value(&key, exe, Launch::Manual).unwrap();
        assert_eq!(query(), None);
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(key).as_ptr()) },
            ERROR_SUCCESS
        );
    }
}
