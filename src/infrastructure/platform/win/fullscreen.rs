//! Full-screen detection uses the foreground client area, never its contents.
use super::*;
use crate::features::game_mode::covers_display;

pub(super) fn active(test_window: Option<usize>) -> bool {
    unsafe {
        // Local integration checks can size a transparent fixture without taking focus.
        let hwnd = test_window.map_or_else(|| GetForegroundWindow(), |h| h as HWND);
        if hwnd.is_null()
            || hwnd == GetShellWindow()
            || hwnd == GetDesktopWindow()
            || IsIconic(hwnd) != 0
            || IsWindowVisible(hwnd) == 0
        {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if matches!(
            String::from_utf16_lossy(&class[..n as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        let mut state = 0;
        if test_window.is_none()
            && SHQueryUserNotificationState(&mut state) == 0
            && state == QUNS_RUNNING_D3D_FULL_SCREEN
        {
            return true;
        }
        covers_monitor(hwnd)
    }
}

pub(super) unsafe fn covers_monitor(hwnd: HWND) -> bool {
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    let mut client: RECT = zeroed();
    let mut origin: POINT = zeroed();
    if monitor.is_null()
        || GetMonitorInfoW(monitor, &mut info) == 0
        || GetClientRect(hwnd, &mut client) == 0
        || ClientToScreen(hwnd, &mut origin) == 0
    {
        return false;
    }
    let m = info.rcMonitor;
    covers_display(
        rect(
            origin.x as f32,
            origin.y as f32,
            client.right as f32,
            client.bottom as f32,
        ),
        rect(
            m.left as f32,
            m.top as f32,
            (m.right - m.left) as f32,
            (m.bottom - m.top) as f32,
        ),
    )
}
