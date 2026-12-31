//! Read only frontmost window geometry. No images, window titles or event taps.
use super::*;
use crate::features::game_mode::covers_display;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, relative: u32) -> Id;
    fn CGRectMakeWithDictionaryRepresentation(dict: Id, rect: *mut NR) -> bool;
    fn CGDisplayBounds(display: u32) -> NR;
    static kCGWindowOwnerPID: Id;
    static kCGWindowLayer: Id;
    static kCGWindowBounds: Id;
    static kCGWindowAlpha: Id;
}

fn rect_from_cg(b: NR) -> Rect {
    rect(b.p.x as f32, b.p.y as f32, b.s.w as f32, b.s.h as f32)
}

pub(super) fn active() -> bool {
    unsafe {
        let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: Id = msg_send![workspace, frontmostApplication];
        if app.is_null() {
            return false;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        if pid <= 0 || pid as u32 == std::process::id() {
            return false;
        }
        // On-screen windows only, excluding desktop elements. Both bounds
        // below use Quartz global points, including on scaled Retina displays.
        let windows = CGWindowListCopyWindowInfo(1 | 16, 0);
        if windows.is_null() {
            return false;
        }
        let found = contains_fullscreen(windows, pid);
        CFRelease(windows);
        found
    }
}

unsafe fn contains_fullscreen(windows: Id, pid: i32) -> bool {
    let screens: Id = msg_send![class!(NSScreen), screens];
    let count: usize = msg_send![screens, count];
    let n: usize = msg_send![windows, count];
    for i in 0..n {
        let window: Id = msg_send![windows, objectAtIndex:i];
        let owner: Id = msg_send![window, objectForKey:kCGWindowOwnerPID];
        let value: i32 = msg_send![owner, intValue];
        if value != pid {
            continue;
        }
        let layer: Id = msg_send![window, objectForKey:kCGWindowLayer];
        let alpha: Id = msg_send![window, objectForKey:kCGWindowAlpha];
        let level: i32 = msg_send![layer, intValue];
        let opacity: f64 = msg_send![alpha, doubleValue];
        if level < 0 || opacity <= 0. {
            continue;
        }
        let bounds: Id = msg_send![window, objectForKey:kCGWindowBounds];
        let mut b = NR::default();
        if bounds.is_null() || !CGRectMakeWithDictionaryRepresentation(bounds, &mut b) {
            continue;
        }
        for j in 0..count {
            let screen: Id = msg_send![screens, objectAtIndex:j];
            let map: Id = msg_send![screen, deviceDescription];
            let num: Id = msg_send![map, objectForKey:ns("NSScreenNumber")];
            let display: u32 = msg_send![num, unsignedIntValue];
            if display != 0
                && covers_display(rect_from_cg(b), rect_from_cg(CGDisplayBounds(display)))
            {
                return true;
            }
        }
    }
    false
}
