//! One non-activating layered window and a notification area icon. Keep the
//! glass and content in the same alpha surface. Windows 11 can composite a
//! separate DWM backdrop as a rectangle even with a rounded window region.
use crate::{
    infrastructure::storage as config,
    presentation::draw::Appearance,
    presentation::layout::Action,
    presentation::{Event, Native},
    shared::geometry::*,
    shared::i18n::{Language, Msg, MENU},
    shared::settings::Launch,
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
    Graphics::Gdi::*,
    System::{
        DataExchange::*, Diagnostics::ToolHelp::*, LibraryLoader::GetModuleHandleW, Memory::*,
        Registry::*,
    },
    UI::{
        Accessibility::HIGHCONTRASTW, Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*,
        Shell::*, WindowsAndMessaging::*,
    },
};

mod events;
mod fullscreen;
mod login;
mod surface;
use events::{create_tray_menu, enumerate, push, tray, wnd, MENU_LANG, QUEUE};
pub use login::migrate_login;
use login::{set_login_value, STARTKEY};
use surface::Surface;
const TRAY: u32 = WM_APP + 21;
const REFRESH: u32 = WM_APP + 22;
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
pub struct Host {
    hwnd: HWND,
    icon: HICON,
    owns_icon: bool,
    show: bool,
    passive: bool,
    front: Option<bool>,
    frame: Rect,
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
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_ACCEPTFILES,
                name.as_ptr(),
                wide(lang.text(Msg::App)).as_ptr(),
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
                icon,
                owns_icon,
                registered,
                show: false,
                passive: false,
                front: None,
                frame: Rect::default(),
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
        false
    }
    fn appearance(&mut self) -> Appearance {
        if personalized("AppsUseLightTheme") {
            Appearance::Light
        } else {
            Appearance::Dark
        }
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
    fn fullscreen(&self, test_window: Option<usize>) -> bool {
        fullscreen::active(test_window)
    }
    fn checks(&mut self, _pin: bool, _locked: bool, game_mode: bool) {
        events::GAME_MODE.set(game_mode);
    }
    fn set_passive(&mut self, passive: bool) {
        unsafe {
            if passive && GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            // A layered, transparent window lets the underlying application
            // receive mouse input, including when it belongs to another process.
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let style = if passive {
                (style | WS_EX_TRANSPARENT) & !WS_EX_ACCEPTFILES
            } else {
                (style & !WS_EX_TRANSPARENT) | WS_EX_ACCEPTFILES
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, (style | WS_EX_NOACTIVATE) as isize);
            self.passive = passive;
            self.front = None;
        }
    }
    fn overlay_state(&self) -> (bool, bool) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let required = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED;
            (
                IsWindowVisible(self.hwnd) != 0,
                style & required == required,
            )
        }
    }
    fn set_visible(&mut self, show: bool) {
        unsafe {
            if self.show == show {
                return;
            }
            let flag = if show { SW_SHOWNOACTIVATE } else { SW_HIDE };
            ShowWindow(self.hwnd, flag);
            self.show = show;
        }
    }
    fn present(&mut self, frame: Rect, _: f32, _: Screen, pin: bool, pixels: &Pixmap) {
        unsafe {
            let top = if pin { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let (w, h) = (pixels.width() as i32, pixels.height() as i32);
            let resize = self.layer.as_ref().is_none_or(|s| (s.w, s.h) != (w, h));
            if self.front != Some(pin) {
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
            if self.passive {
                return QUEUE.with(|v| std::mem::take(&mut *v.borrow_mut()));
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
        "layered"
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
                if !crate::presentation::draw::valid_surface(&frame)
                    || crate::presentation::draw::image_of(&frame)
                        .save(path.join(format!("native-{index:02}.png")))
                        .is_err()
                {
                    return false;
                }
            }
            let mut b: RECT = zeroed();
            GetWindowRect(self.hwnd, &mut b);
            // A transparent foreground bitmap alone cannot detect a rectangular
            // owner showing through its corners.
            self.ok
                && GetWindow(self.hwnd, GW_OWNER).is_null()
                && GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0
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
            crate::infrastructure::clipboard::dib(&data)
        };
        if result.is_ok() {
            return result;
        }
    }
    Err(Msg::ClipboardEmpty)
}
