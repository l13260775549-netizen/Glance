//! Native host lifetime, event dispatch and frame submission.
use super::*;
pub struct Host {
    lang: Language,
    pool: Id,
    app: Id,
    window: Id,
    glass: Id,
    content: Id,
    layer: Id,
    space: Id,
    bar: Id,
    menu: Id,
    modern: bool,
    show: bool,
    passive: bool,
    game_mode: Option<bool>,
    open: bool,
    frame: Rect,
    prior: Point,
    level: isize,
    last_buttons: usize,
    locked: Option<bool>,
}
impl Host {
    pub fn new(lang: Language) -> Self {
        unsafe {
            let pool: Id = msg_send![class!(NSAutoreleasePool), new];
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: BOOL = msg_send![app,setActivationPolicy:1isize];
            let _: () = msg_send![app, finishLaunching];
            let b = bounds(162., 40.);
            let raw: Id = msg_send![panel_class(), alloc];
            let window: Id =
                msg_send![raw,initWithContentRect:b styleMask:128usize backing:2usize defer:NO];
            let clear: Id = msg_send![class!(NSColor), clearColor];
            let _: () = msg_send![window,setTitle:ns(lang.text(Msg::App))];
            let _: () = msg_send![window,setOpaque:NO];
            let _: () = msg_send![window,setBackgroundColor:clear];
            let _: () = msg_send![window,setHasShadow:YES];
            let _: () = msg_send![window,setHidesOnDeactivate:NO];
            let _: () = msg_send![window,setBecomesKeyOnlyIfNeeded:YES];
            let _: () = msg_send![window,setMovable:NO];
            let _: () = msg_send![window,setAcceptsMouseMovedEvents:YES];
            let _: () = msg_send![window,setReleasedWhenClosed:NO];
            let _: () = msg_send![window,setAnimationBehavior:2isize];
            let _: () = msg_send![window,setCollectionBehavior:337usize];
            let modern = Class::get("NSGlassEffectView").is_some();
            let effect =
                Class::get("NSGlassEffectView").unwrap_or_else(|| class!(NSVisualEffectView));
            let raw: Id = msg_send![effect, alloc];
            let glass: Id = msg_send![raw,initWithFrame:b];
            let _: () = msg_send![glass,setWantsLayer:YES];
            let _: () = msg_send![window,setContentView:glass];
            let raw: Id = msg_send![content_class(), alloc];
            let content: Id = msg_send![raw,initWithFrame:b];
            let _: () = msg_send![content,setWantsLayer:YES];
            let _: () = msg_send![content,registerForDraggedTypes:array(&["public.file-url"])];
            let area: Id = msg_send![class!(NSTrackingArea), alloc];
            let area: Id =
                msg_send![area,initWithRect:b options:0x283usize owner:content userInfo:NIL];
            let _: () = msg_send![content,addTrackingArea:area];
            let _: () = msg_send![area, release];
            if modern {
                // Untinted regular glass keeps labels readable as windows move behind us.
                let _: () = msg_send![glass,setStyle:0isize];
                let _: () = msg_send![glass,setContentView:content];
            } else {
                let _: () = msg_send![glass,setBlendingMode:0isize];
                let _: () = msg_send![glass,setState:1isize];
                let _: () = msg_send![glass,setMaterial:6isize]; // NSVisualEffectMaterialPopover
                let lay: Id = msg_send![glass, layer];
                let _: () = msg_send![lay,setMasksToBounds:YES];
                let _: () = msg_send![glass,addSubview:content];
            }
            let base: Id = msg_send![content, layer];
            let layer: Id = msg_send![class!(CALayer), new];
            let _: () = msg_send![base,addSublayer:layer];
            let (bar, menu) = menu(content, lang);
            let space = CGColorSpaceCreateDeviceRGB();
            Self {
                lang,
                pool,
                app,
                window,
                glass,
                content,
                layer,
                space,
                bar,
                menu,
                modern,
                open: false,
                show: false,
                passive: false,
                game_mode: None,
                frame: Rect::default(),
                prior: Point::default(),
                level: -1,
                last_buttons: 0,
                locked: None,
            }
        }
    }
    unsafe fn process(&mut self, e: Id) {
        let kind: usize = msg_send![e, type];
        if kind == 15 {
            let code: i16 = msg_send![e, subtype];
            if code == 1890 {
                return;
            }
        }
        let target: Id = msg_send![e, window];
        if target == self.window {
            if self.passive {
                return;
            }
            let pos = mouse();
            match kind {
                1 => {
                    let mods: usize = msg_send![e, modifierFlags];
                    if mods & (1 << 18) != 0 {
                        queue(Event::Menu)
                    } else {
                        queue(Event::Down(pos))
                    }
                    return;
                }
                2 => {
                    queue(Event::Up(pos));
                    return;
                }
                3 => {
                    queue(Event::Menu);
                    return;
                }
                4 => return,
                5..=9 => {
                    self.prior = pos;
                    queue(Event::Move(pos));
                    return;
                }
                10 => {
                    let key: u16 = msg_send![e, keyCode];
                    let mods: usize = msg_send![e, modifierFlags];
                    if key == 53 {
                        queue(Event::Escape);
                        return;
                    }
                    if mods & (1 << 20) != 0 {
                        match key {
                            9 => queue(Event::Paste),
                            12 => queue(Event::End),
                            43 => queue(Event::Exec(Action::Settings)),
                            _ => {}
                        }
                        return;
                    }
                }
                22 => {
                    let mods: usize = msg_send![e, modifierFlags];
                    let delta: f64 = msg_send![e, scrollingDeltaY];
                    let precise: BOOL = msg_send![e, hasPreciseScrollingDeltas];
                    let d = if precise != NO {
                        delta as f32 * 0.21
                    } else {
                        delta as f32
                    };
                    if d.abs() > 0.08 {
                        queue(Event::Wheel(
                            d.signum() * d.abs().max(1.),
                            mods & (1 << 19) != 0,
                        ))
                    }
                    return;
                }
                _ => {}
            }
        }
        if kind == 13 {
            queue(Event::Display)
        }
        let _: () = msg_send![self.app,sendEvent:e];
    }
}

impl Native for Host {
    fn set_language(&mut self, lang: Language) {
        self.lang = lang;
        unsafe {
            let app = ns(lang.text(Msg::App));
            let _: () = msg_send![self.window,setTitle:app];
            let _: () = msg_send![self.menu,setTitle:app];
            let button: Id = msg_send![self.bar, button];
            let _: () = msg_send![button,setToolTip:ns(lang.text(Msg::Tray))];
            let _: () = msg_send![button,setAccessibilityLabel:app];
            for (tag, label) in MENU {
                if let Some(key) = label {
                    let item: Id = msg_send![self.menu,itemWithTag:tag as isize];
                    let _: () = msg_send![item,setTitle:ns(lang.text(key))];
                }
            }
        }
    }

    fn screens(&self) -> Vec<Screen> {
        unsafe {
            let all: Id = msg_send![class!(NSScreen), screens];
            let n: usize = msg_send![all, count];
            let mut result = vec![];
            for i in 0..n {
                let screen: Id = msg_send![all,objectAtIndex:i];
                let b: NR = msg_send![screen, visibleFrame];
                let map: Id = msg_send![screen, deviceDescription];
                let val: Id = msg_send![map,objectForKey:ns("NSScreenNumber")];
                let id: i64 = msg_send![val, longLongValue];
                let density: f64 = msg_send![screen, backingScaleFactor];
                result.push(Screen {
                    id,
                    area: rect(
                        b.p.x as f32,
                        -(b.p.y + b.s.h) as f32,
                        b.s.w as f32,
                        b.s.h as f32,
                    ),
                    pixels: density as f32,
                    unit: 1.,
                });
            }
            result
        }
    }
    fn accessibility(&self) -> (bool, bool) {
        unsafe {
            let ws: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let m: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
            let t: BOOL = msg_send![ws, accessibilityDisplayShouldReduceTransparency];
            let contrast: BOOL = msg_send![ws, accessibilityDisplayShouldIncreaseContrast];
            (m != NO, t != NO || contrast != NO)
        }
    }
    fn appearance(&mut self) -> Appearance {
        unsafe {
            let current: Id = msg_send![self.content, effectiveAppearance];
            let dark = "NSAppearanceNameDarkAqua";
            let best: Id = msg_send![current,bestMatchFromAppearancesWithNames:array(&["NSAppearanceNameAqua",dark])];
            if string(best).as_deref() == Some(dark) {
                Appearance::Dark
            } else {
                Appearance::Light
            }
        }
    }
    fn native_blur(&self) -> bool {
        true
    }
    fn wake(&self) -> Box<dyn Fn() + Send> {
        let address = self.app as usize;
        Box::new(move || unsafe {
            let pool: Id = msg_send![class!(NSAutoreleasePool), new];
            let app = address as Id;
            let event: Id = msg_send![class!(NSEvent),otherEventWithType:15usize location:NP::default() modifierFlags:0usize timestamp:0f64 windowNumber:0isize context:NIL subtype:1890i16 data1:0isize data2:0isize];
            if !event.is_null() {
                let _: () = msg_send![app,postEvent:event atStart:NO];
            }
            let _: () = msg_send![pool, drain];
        })
    }
    fn running(&self) -> bool {
        unsafe {
            for key in [
                "com.openai.codex",
                "com.openai.codex.beta",
                "com.openai.codex.cli",
                "com.openai.chat",
            ] {
                let apps: Id = msg_send![class!(NSRunningApplication),runningApplicationsWithBundleIdentifier:ns(key)];
                let count: usize = msg_send![apps, count];
                if count > 0 {
                    return true;
                }
            }
            false
        }
    }
    fn fullscreen(&self, _test_window: Option<usize>) -> bool {
        fullscreen::active()
    }
    fn set_passive(&mut self, passive: bool) {
        unsafe {
            if passive {
                let _: () = msg_send![self.window, resignKeyWindow];
            }
            let ignores = if passive { YES } else { NO };
            let _: () = msg_send![self.window, setIgnoresMouseEvents:ignores];
            self.passive = passive;
            self.level = -1;
        }
    }
    fn overlay_state(&self) -> (bool, bool) {
        unsafe {
            let visible: BOOL = msg_send![self.window, isVisible];
            let ignores: BOOL = msg_send![self.window, ignoresMouseEvents];
            (visible != NO, ignores != NO)
        }
    }
    fn set_visible(&mut self, show: bool) {
        unsafe {
            if show != self.show {
                if show {
                    let _: () = msg_send![self.window, orderFrontRegardless];
                } else {
                    let _: () = msg_send![self.window,orderOut:NIL];
                }
                self.show = show;
            }
        }
    }
    fn present(&mut self, frame: Rect, radius: f32, screen: Screen, pin: bool, pixels: &Pixmap) {
        unsafe {
            let level = if pin || self.passive { 3isize } else { 0isize };
            if level != self.level {
                let _: () = msg_send![self.window,setLevel:level];
                let item: Id = msg_send![self.menu,itemWithTag:3isize];
                if !self.passive {
                    let _: () = msg_send![item,setState:pin as isize];
                }
                self.level = level;
            }
            let b = bounds(frame.w, frame.h);
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
            if self.frame != frame {
                let _: () = msg_send![self.window,setFrame:nsrect(frame) display:NO];
                let _: () = msg_send![self.content,setFrame:b];
                let _: () = msg_send![self.layer,setFrame:b];
                self.frame = frame;
            }
            let radius = radius.min(frame.h / 2.).min(frame.w / 2.) as f64;
            if self.modern {
                let _: () = msg_send![self.glass,setCornerRadius:radius];
            } else {
                let layer: Id = msg_send![self.glass, layer];
                let _: () = msg_send![layer,setCornerRadius:radius];
            }
            let _: () = msg_send![self.layer,setContentsScale:screen.pixels as f64];
            let img = cg(pixels, self.space);
            if !img.is_null() {
                let _: () = msg_send![self.layer,setContents:img];
                CGImageRelease(img)
            }
            let _: () = msg_send![class!(CATransaction), commit];
            let _: () = msg_send![self.window, displayIfNeeded];
        }
    }
    fn events(&mut self, ms: u32, panel_open: bool, track: bool) -> Vec<Event> {
        unsafe {
            if self.open != panel_open {
                if panel_open {
                    let _: () = msg_send![self.window, makeKeyWindow];
                    let _: () = msg_send![self.window, orderFrontRegardless];
                } else {
                    let _: () = msg_send![self.window, resignKeyWindow];
                }
                self.open = panel_open;
                queue(Event::Focus(panel_open))
            }
            let _: () = msg_send![self.pool, drain];
            self.pool = msg_send![class!(NSAutoreleasePool), new];
            let deadline: Id =
                msg_send![class!(NSDate),dateWithTimeIntervalSinceNow:ms as f64/1000.];
            let past: Id = msg_send![class!(NSDate), distantPast];
            for i in 0..48 {
                let until = if i == 0 { deadline } else { past };
                let event: Id = msg_send![self.app,nextEventMatchingMask:usize::MAX untilDate:until inMode:NSDefaultRunLoopMode dequeue:YES];
                if event.is_null() {
                    break;
                }
                self.process(event);
            }
            let _: () = msg_send![self.app, updateWindows];
            if self.passive {
                return QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
            }
            let p = mouse();
            if !self.frame.contains(p) && panel_open {
                let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
                if buttons & 1 != 0 && self.last_buttons & 1 == 0 {
                    queue(Event::Outside)
                }
                self.last_buttons = buttons;
            } else {
                self.last_buttons = 0
            }
            if p != self.prior && (self.frame.contains(p) || track) {
                self.prior = p;
                queue(Event::Move(p))
            }
            QUEUE.with(|v| std::mem::take(&mut *v.borrow_mut()))
        }
    }
    fn pick(&mut self) -> Option<PathBuf> {
        unsafe {
            let dialog: Id = msg_send![class!(NSOpenPanel), openPanel];
            let _: () = msg_send![dialog,setTitle:ns(self.lang.text(Msg::PickerTitle))];
            let _: () = msg_send![dialog,setCanChooseDirectories:NO];
            let _: () = msg_send![dialog,setAllowsMultipleSelection:NO];
            let _: () = msg_send![dialog,setAllowedFileTypes:array(&["jpg","jpeg","png","webp"])];
            let _: () = msg_send![dialog,setLevel:8isize];
            let response: isize = msg_send![dialog, runModal];
            if response == 1 {
                file_url(msg_send![dialog, URL])
            } else {
                None
            }
        }
    }
    fn paste(&mut self) -> Result<RgbaImage, Msg> {
        unsafe {
            let pb: Id = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return Err(Msg::ClipboardBusy);
            }
            if let Some(path) = file_from_paste(pb) {
                return config::read_avatar(&path);
            }
            for format in [
                "public.png",
                "public.jpeg",
                "org.webmproject.webp",
                "public.tiff",
            ] {
                let mut data: Id = msg_send![pb,dataForType:ns(format)];
                if data.is_null() {
                    continue;
                }
                let n: usize = msg_send![data, length];
                if n > 128 * 1024 * 1024 {
                    return Err(Msg::ImageLimit);
                }
                if format == "public.tiff" {
                    let rep: Id = msg_send![class!(NSBitmapImageRep),imageRepWithData:data];
                    if rep.is_null() {
                        return Err(Msg::ClipboardFormat);
                    }
                    let opts: Id = msg_send![class!(NSDictionary), dictionary];
                    data = msg_send![rep,representationUsingType:4usize properties:opts];
                    if data.is_null() {
                        continue;
                    }
                }
                let p: *const u8 = msg_send![data, bytes];
                let n: usize = msg_send![data, length];
                if !p.is_null() && n > 0 {
                    return config::decode_avatar(std::slice::from_raw_parts(p, n));
                }
            }
            Err(Msg::ClipboardEmpty)
        }
    }
    fn copy(&mut self, s: &str) -> bool {
        unsafe {
            let pb: Id = msg_send![class!(NSPasteboard), generalPasteboard];
            let _: isize = msg_send![pb, clearContents];
            let ok: BOOL = msg_send![pb,setString:ns(s) forType:ns("public.utf8-plain-text")];
            ok != NO
        }
    }
    fn follow_link(&mut self, s: &str) -> bool {
        unsafe {
            let ws: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let url: Id = msg_send![class!(NSURL),URLWithString:ns(s)];
            let target: Id = msg_send![ws,URLForApplicationToOpenURL:url];
            if target.is_null() {
                return false;
            }
            let ok: BOOL = msg_send![ws,openURL:url];
            ok != NO
        }
    }
    fn startup(&mut self, mode: Launch) -> io::Result<()> {
        write_login_item(&config::user_dir(), &std::env::current_exe()?, mode)
    }
    fn checks(&mut self, _pin: bool, locked: bool, game_mode: bool) {
        unsafe {
            if self.game_mode != Some(game_mode) {
                self.game_mode = Some(game_mode);
                let item: Id = msg_send![self.menu,itemWithTag:8isize];
                let _: () = msg_send![item,setState:game_mode as isize];
            }
            if self.locked != Some(locked) {
                self.locked = Some(locked);
                let item: Id = msg_send![self.menu,itemWithTag:4isize];
                let _: () = msg_send![item,setState:locked as isize];
            }
        }
    }
    fn material(&self) -> &'static str {
        if self.modern {
            "NSGlassEffectView"
        } else {
            "NSVisualEffectView"
        }
    }
    fn association(&self) -> bool {
        unsafe {
            let ws: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let u: Id = msg_send![class!(NSURL),URLWithString:ns("codex://threads/11111111-1111-4111-8111-111111111111")];
            let target: Id = msg_send![ws,URLForApplicationToOpenURL:u];
            !target.is_null()
        }
    }
    fn holds_input_focus(&self) -> bool {
        unsafe {
            let key: BOOL = msg_send![self.window, isKeyWindow];
            key != NO
        }
    }
    fn verify(&mut self, index: usize) -> bool {
        unsafe {
            if index > 0 {
                let title = Some(self.lang.text(Msg::App));
                let button: Id = msg_send![self.bar, button];
                let icon: Id = msg_send![button, image];
                if icon.is_null() {
                    return false;
                }
                let valid: BOOL = msg_send![icon, isValid];
                if valid == NO {
                    return false;
                }
                if string(msg_send![self.window, title]).as_deref() != title
                    || string(msg_send![self.menu, title]).as_deref() != title
                    || string(msg_send![button, toolTip]).as_deref()
                        != Some(self.lang.text(Msg::Tray))
                {
                    return false;
                }
                for (tag, key) in MENU {
                    if let Some(key) = key {
                        let item: Id = msg_send![self.menu,itemWithTag:tag as isize];
                        if item.is_null()
                            || string(msg_send![item, title]).as_deref()
                                != Some(self.lang.text(key))
                        {
                            return false;
                        }
                    }
                }
            }
            if let Some(folder) = std::env::var_os("ISLAND_SMOKE_DIR") {
                // Capture only our own Core Animation layer tree. Never request screen recording.
                let folder = PathBuf::from(folder);
                let _ = std::fs::create_dir_all(&folder);
                let w = (self.frame.w * 2.) as u32;
                let h = (self.frame.h * 2.) as u32;
                let mut dest = Pixmap::new(w, h).unwrap();
                let ctx = CGBitmapContextCreate(
                    dest.data_mut().as_mut_ptr().cast(),
                    w as usize,
                    h as usize,
                    8,
                    w as usize * 4,
                    self.space,
                    0x4001,
                );
                if ctx.is_null() {
                    return false;
                }
                CGContextScaleCTM(ctx, 2., 2.);
                let layer: Id = msg_send![self.content, layer];
                let content_window: Id = msg_send![self.content, window];
                let superlayer: Id = msg_send![self.layer, superlayer];
                let hidden: BOOL = msg_send![self.content, isHiddenOrHasHiddenAncestor];
                let b: NR = msg_send![self.content, bounds];
                let f: NR = msg_send![self.layer, frame];
                if content_window != self.window
                    || superlayer != layer
                    || hidden != NO
                    || (b.s.w - f.s.w).abs() > 1.
                    || (b.s.h - f.s.h).abs() > 1.
                {
                    CGContextRelease(ctx);
                    return false;
                }
                let _: () = msg_send![layer,renderInContext:ctx];
                CGContextRelease(ctx);
                if !crate::presentation::draw::valid_surface(&dest) {
                    return false;
                }
                let img = crate::presentation::draw::image_of(&dest);
                if img
                    .save(folder.join(format!("native-{index:02}.png")))
                    .is_err()
                {
                    return false;
                }
            }
            let show: BOOL = msg_send![self.window, isVisible];
            let frame: NR = msg_send![self.window, frame];
            let image: Id = msg_send![self.layer, contents];
            let front: BOOL = msg_send![self.window, isMainWindow];
            show != NO
                && front == NO
                && !image.is_null()
                && (frame.s.w - self.frame.w as f64).abs() < 1.1
                && (frame.s.h - self.frame.h as f64).abs() < 1.1
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            let system: Id = msg_send![class!(NSStatusBar), systemStatusBar];
            let _: () = msg_send![system,removeStatusItem:self.bar];
            let _: () = msg_send![self.window,orderOut:NIL];
            let _: () = msg_send![self.window, close];
            for obj in [
                self.bar,
                self.menu,
                self.layer,
                self.content,
                self.glass,
                self.window,
            ] {
                let _: () = msg_send![obj, release];
            }
            CGColorSpaceRelease(self.space);
            let _: () = msg_send![self.pool, drain];
        }
    }
}
