// Test-only foreground application for the GitHub-hosted macOS desktop.
import AppKit

final class TestWindow: NSWindow {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        return frameRect
    }
}

let root = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
func file(_ name: String) -> URL { root.appendingPathComponent(name) }
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let display = NSScreen.screens[0].frame
let normal = display.insetBy(dx: 0, dy: 48)
let window = TestWindow(contentRect: normal, styleMask: .borderless, backing: .buffered, defer: false)
window.isReleasedWhenClosed = false
window.backgroundColor = .darkGray
window.animationBehavior = .none
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
var ready = false
var full = false
let timer = Timer.scheduledTimer(withTimeInterval: 0.05, repeats: true) { _ in
    let fm = FileManager.default
    if fm.fileExists(atPath: file("quit").path) { app.terminate(nil) }
    let requested = fm.fileExists(atPath: file("full").path)
    if requested != full {
        full = requested
        window.setFrame(full ? display : normal, display: true, animate: false)
    }
    if app.isActive && window.isKeyWindow {
        if !ready {
            fm.createFile(atPath: file("ready").path, contents: nil)
            ready = true
        }
    } else if ready {
        fm.createFile(atPath: file("focus-lost").path, contents: nil)
    }
}
app.run()
