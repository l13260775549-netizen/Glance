//! AppKit window and status item. Bracket Objective-C lifetimes with autorelease
//! pools on the owning thread. No global event taps or accessibility permissions.
#![allow(unexpected_cfgs)]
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
use objc::{
    class,
    declare::ClassDecl,
    msg_send,
    runtime::{Class, Object, Sel, BOOL, NO, YES},
    sel, sel_impl,
};
use std::{
    cell::RefCell,
    ffi::{c_char, c_void, CStr},
    io,
    path::PathBuf,
    ptr,
};
use tiny_skia::Pixmap;
mod events;
mod fullscreen;
mod host;
mod login;
use events::{content_class, menu, panel_class, queue, QUEUE};
pub use host::Host;
pub use login::migrate_login;
use login::write_login_item;
type Id = *mut Object;
const NIL: Id = ptr::null_mut();
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NP {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NS {
    w: f64,
    h: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NR {
    p: NP,
    s: NS,
}
fn bounds(w: f32, h: f32) -> NR {
    NR {
        p: NP::default(),
        s: NS {
            w: w as f64,
            h: h as f64,
        },
    }
}
fn nsrect(b: Rect) -> NR {
    NR {
        p: NP {
            x: b.x as f64,
            y: -b.bottom() as f64,
        },
        ..bounds(b.w, b.h)
    }
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {
    static NSDefaultRunLoopMode: Id;
}
#[link(name = "Foundation", kind = "framework")]
extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDataCreate(alloc: Id, bytes: *const u8, size: isize) -> Id;
    fn CFRelease(obj: Id);
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> Id;
    fn CGColorSpaceRelease(obj: Id);
    fn CGDataProviderCreateWithCFData(data: Id) -> Id;
    fn CGDataProviderRelease(data: Id);
    fn CGImageCreate(
        w: usize,
        h: usize,
        bits: usize,
        bpp: usize,
        row: usize,
        color: Id,
        info: u32,
        data: Id,
        decode: *const f64,
        interpolate: bool,
        intent: i32,
    ) -> Id;
    fn CGImageRelease(img: Id);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: Id,
        info: u32,
    ) -> Id;
    fn CGContextScaleCTM(ctx: Id, sx: f64, sy: f64);
    fn CGContextRelease(ctx: Id);
}
unsafe fn ns(s: &str) -> Id {
    let raw: Id = msg_send![class!(NSString), alloc];
    let result: Id = msg_send![raw,initWithBytes:s.as_ptr() length:s.len() encoding:4usize];
    msg_send![result, autorelease]
}
unsafe fn string(s: Id) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let p: *const c_char = msg_send![s, UTF8String];
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
}
unsafe fn array(strings: &[&str]) -> Id {
    let a: Id = msg_send![class!(NSMutableArray), array];
    for s in strings {
        let _: () = msg_send![a,addObject:ns(s)];
    }
    a
}
unsafe fn file_url(url: Id) -> Option<PathBuf> {
    if url.is_null() {
        return None;
    }
    let file: BOOL = msg_send![url, isFileURL];
    if file == NO {
        return None;
    }
    let p: Id = msg_send![url, path];
    string(p).map(PathBuf::from)
}
unsafe fn file_from_paste(pb: Id) -> Option<PathBuf> {
    let s: Id = msg_send![pb,stringForType:ns("public.file-url")];
    if s.is_null() {
        return None;
    }
    file_url(msg_send![class!(NSURL),URLWithString:s])
}
pub fn system_language() -> Language {
    unsafe {
        let pool: Id = msg_send![class!(NSAutoreleasePool), new];
        let names: Id = msg_send![class!(NSLocale), preferredLanguages];
        let count: usize = msg_send![names, count];
        let selected = Language::preferred((0..count).filter_map(|i| {
            let name: Id = msg_send![names,objectAtIndex:i];
            string(name)
        }));
        let _: () = msg_send![pool, drain];
        selected
    }
}
unsafe fn mouse() -> Point {
    let p: NP = msg_send![class!(NSEvent), mouseLocation];
    Point::new(p.x as f32, -p.y as f32)
}
unsafe fn cg(p: &Pixmap, space: Id) -> Id {
    let data = CFDataCreate(NIL, p.data().as_ptr(), p.data().len() as isize);
    let provider = CGDataProviderCreateWithCFData(data);
    let img = CGImageCreate(
        p.width() as usize,
        p.height() as usize,
        8,
        32,
        p.width() as usize * 4,
        space,
        0x4001,
        provider,
        ptr::null(),
        true,
        0,
    );
    CGDataProviderRelease(provider);
    CFRelease(data);
    img
}
