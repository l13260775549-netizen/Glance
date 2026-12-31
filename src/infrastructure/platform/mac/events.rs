//! AppKit callback registration, drag and drop and status menu.
use super::*;
thread_local! {pub(super) static QUEUE:RefCell<Vec<Event>>=const{RefCell::new(Vec::new())};}
pub(super) fn queue(event: Event) {
    QUEUE.with(|v| v.borrow_mut().push(event))
}
extern "C" fn menu_action(_this: &Object, _cmd: Sel, item: Id) {
    let tag: isize = unsafe { msg_send![item, tag] };
    if let Some(action) = Action::from_menu(tag) {
        queue(Event::Exec(action))
    }
}
extern "C" fn accept(_this: &Object, _cmd: Sel, _event: Id) -> BOOL {
    YES
}
extern "C" fn can_key(this: &Object, _cmd: Sel) -> BOOL {
    let ignores: BOOL = unsafe { msg_send![this, ignoresMouseEvents] };
    if ignores == NO {
        YES
    } else {
        NO
    }
}
extern "C" fn enter(_this: &Object, _cmd: Sel, _drag: Id) -> usize {
    1
}
extern "C" fn dropped(_this: &Object, _cmd: Sel, drag: Id) -> BOOL {
    unsafe {
        let pb: Id = msg_send![drag, draggingPasteboard];
        if let Some(p) = file_from_paste(pb) {
            queue(Event::Drop(p));
            YES
        } else {
            NO
        }
    }
}
pub(super) unsafe fn content_class() -> &'static Class {
    let mut d = ClassDecl::new("GlanceProgressView", class!(NSView)).unwrap();
    d.add_method(
        sel!(acceptsFirstMouse:),
        accept as extern "C" fn(&Object, Sel, Id) -> BOOL,
    );
    d.add_method(
        sel!(draggingEntered:),
        enter as extern "C" fn(&Object, Sel, Id) -> usize,
    );
    d.add_method(
        sel!(performDragOperation:),
        dropped as extern "C" fn(&Object, Sel, Id) -> BOOL,
    );
    d.add_method(
        sel!(menuAction:),
        menu_action as extern "C" fn(&Object, Sel, Id),
    );
    d.register()
}
pub(super) unsafe fn panel_class() -> &'static Class {
    let mut d = ClassDecl::new("GlanceProgressPanel", class!(NSPanel)).unwrap();
    d.add_method(
        sel!(canBecomeKeyWindow),
        can_key as extern "C" fn(&Object, Sel) -> BOOL,
    );
    d.register()
}
pub(super) unsafe fn menu(view: Id, lang: Language) -> (Id, Id) {
    let bar: Id = msg_send![class!(NSStatusBar), systemStatusBar];
    let item: Id = msg_send![bar,statusItemWithLength:-1.0f64];
    let _: Id = msg_send![item, retain];
    let button: Id = msg_send![item, button];
    let badge = crate::presentation::draw::BADGE;
    let data: Id = msg_send![class!(NSData),dataWithBytes:badge.as_ptr() length:badge.len()];
    let alloc: Id = msg_send![class!(NSImage), alloc];
    let symbol: Id = msg_send![alloc,initWithData:data];
    if !symbol.is_null() {
        let size = NS { w: 18., h: 18. };
        let _: () = msg_send![symbol,setSize:size];
        let _: () = msg_send![symbol,setTemplate:NO];
        let _: () = msg_send![button,setImage:symbol];
        let _: () = msg_send![symbol, release];
    }
    let _: () = msg_send![button,setAccessibilityLabel:ns(lang.text(Msg::App))];
    let _: () = msg_send![button,setToolTip:ns(lang.text(Msg::Tray))];
    let raw: Id = msg_send![class!(NSMenu), alloc];
    let menu: Id = msg_send![raw,initWithTitle:ns(lang.text(Msg::App))];
    for (n, message) in MENU {
        let Some(message) = message else {
            let sep: Id = msg_send![class!(NSMenuItem), separatorItem];
            let _: () = msg_send![menu,addItem:sep];
            continue;
        };
        let label = lang.text(message);
        let key = match n {
            2 => ",",
            7 => "q",
            _ => "",
        };
        let i: Id = msg_send![menu,addItemWithTitle:ns(label) action:sel!(menuAction:) keyEquivalent:ns(key)];
        let _: () = msg_send![i,setTag:n as isize];
        let _: () = msg_send![i,setTarget:view];
    }
    let _: () = msg_send![item,setMenu:menu];
    (item, menu)
}
