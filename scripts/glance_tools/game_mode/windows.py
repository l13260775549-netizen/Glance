"""A borderless Win32 fixture. Local checks never take the user's focus."""
from contextlib import contextmanager
import ctypes as c
from ctypes import wintypes as w
import os


def _api(library, name, result, *args):
    function = getattr(library, name)
    function.restype = result
    function.argtypes = args
    return function


@contextmanager
def window(_root):
    user = c.WinDLL("user32", use_last_error=True)
    def native(name, result, *args):
        return _api(user, name, result, *args)

    native("SetProcessDpiAwarenessContext", w.BOOL, w.HANDLE)(-4)
    create = native("CreateWindowExW", w.HWND, w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD,
                    c.c_int, c.c_int, c.c_int, c.c_int, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID)
    resize = native("SetWindowPos", w.BOOL, w.HWND, w.HWND, c.c_int, c.c_int,
                    c.c_int, c.c_int, w.UINT)
    destroy = native("DestroyWindow", w.BOOL, w.HWND)
    foreground = native("GetForegroundWindow", w.HWND)
    activate = native("SetForegroundWindow", w.BOOL, w.HWND)
    bounds = native("GetWindowRect", w.BOOL, w.HWND, c.POINTER(w.RECT))
    style = native("GetWindowLongW", c.c_long, w.HWND, c.c_int)
    hit = native("WindowFromPoint", w.HWND, w.POINT)
    find = native("FindWindowExW", w.HWND, w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR)
    owner = native("GetWindowThreadProcessId", w.DWORD, w.HWND, c.POINTER(w.DWORD))
    peek = native("PeekMessageW", w.BOOL, c.POINTER(w.MSG), w.HWND, w.UINT, w.UINT, w.UINT)
    dispatch = native("DispatchMessageW", c.c_ssize_t, c.POINTER(w.MSG))

    # CI owns a disposable desktop. On personal desktops use an invisible,
    # non-activating fixture as the geometry candidate, leaving other apps alone.
    hosted = os.getenv("GITHUB_ACTIONS") == "true" and os.getenv("RUNNER_ENVIRONMENT") == "github-hosted"
    flags = 0x80 if hosted else 0x080800A0  # TOOLWINDOW, NOACTIVATE, LAYERED, TRANSPARENT
    handle = create(flags, "STATIC", "Glance full-screen test", 0x80000000,
                    0, 0, 320, 180, None, None, None, None)
    if not handle:
        raise c.WinError(c.get_last_error())
    try:
        if not hosted:
            alpha = native("SetLayeredWindowAttributes", w.BOOL, w.HWND, w.DWORD, w.BYTE, w.DWORD)
            assert alpha(handle, 0, 0, 2)
        width, height = user.GetSystemMetrics(0), user.GetSystemMetrics(1)

        def change(full):
            assert resize(handle, None, 0, 0, width, height if full else height - 65,
                          0x40 if hosted else 0x54)
            if hosted:
                activate(handle)
                assert foreground() == handle, "Full-screen fixture needs the CI desktop"

        def check(pid, passive, visible):
            message = w.MSG()
            while peek(c.byref(message), None, 0, 0, 1):
                dispatch(c.byref(message))
            hwnd = None
            while True:
                hwnd = find(None, hwnd, "GlanceProgressWindow", None)
                assert hwnd, "Missing native overlay"
                proc = w.DWORD()
                owner(hwnd, c.byref(proc))
                if proc.value == pid:
                    break
            ex = style(hwnd, -20)
            assert ex & 0x08000000 and bool(ex & 0x20) == passive
            assert foreground() != hwnd
            if hosted:
                assert foreground() == handle, "Foreground application lost focus"
            if visible and passive:
                box = w.RECT()
                assert bounds(hwnd, c.byref(box))
                target = hit(w.POINT((box.left + box.right) // 2, (box.top + box.bottom) // 2))
                assert target != hwnd, "The result capsule intercepted a pointer hit"

        change(False)
        yield ({} if hosted else {"GLANCE_TEST_WINDOW": str(handle)}), change, check
    finally:
        destroy(handle)
