import AppKit
import ApplicationServices
import SwiftUI
import XCTest

struct Sample: View {
    @State private var on = false
    @State private var text = ""
    var body: some View {
        VStack {
            Text("Hello there")
            Button("Press me") { on.toggle() }
            Toggle("I saved it", isOn: $on).toggleStyle(.checkbox)
            TextField("Name", text: $text)
            Button { on.toggle() } label: { Image(systemName: "trash") }.accessibilityLabel("Remove it")
            Text(on ? "It is on" : "It is off")
        }
        .padding()
    }
}

@MainActor
final class ProbeTests: XCTestCase {
    private func say(_ text: String) { print("PROBE \(text)") }

    private func open() -> NSWindow {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        let window = NSWindow(contentRect: CGRect(x: 80, y: 80, width: 400, height: 300),
                              styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: Sample())
        window.setAccessibilityIdentifier("probe-window")
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        return window
    }

    private func copy(_ element: AXUIElement, _ name: String) -> (AXError, CFTypeRef?) {
        var value: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(element, name as CFString, &value)
        return (error, value)
    }

    private func walk(_ element: AXUIElement, _ out: inout [String], depth: Int = 0) {
        guard out.count < 200 else { return }
        let role = copy(element, kAXRoleAttribute).1 as? String ?? "?"
        let title = copy(element, kAXTitleAttribute).1 as? String ?? ""
        let described = copy(element, kAXDescriptionAttribute).1 as? String ?? ""
        let value = copy(element, kAXValueAttribute).1.map { "\($0)" } ?? ""
        out.append(String(repeating: " ", count: depth) + "\(role)|\(title)|\(described)|\(value)")
        for child in copy(element, kAXChildrenAttribute).1 as? [AXUIElement] ?? [] { walk(child, &out, depth: depth + 1) }
    }

    /// The same through the methods AppKit's own objects answer.
    private func walk(_ object: AnyObject, _ out: inout [String], depth: Int = 0) {
        guard out.count < 200 else { return }
        let role = object.accessibilityRole?()?.rawValue ?? "?"
        let title = object.accessibilityTitle?() ?? ""
        let label = object.accessibilityLabel?() ?? ""
        let value = (object.accessibilityValue?() ?? nil).map { "\($0)" } ?? ""
        out.append(String(repeating: " ", count: depth) + "\(role)|\(title)|\(label)|\(value)")
        for child in (object.accessibilityChildren?() ?? nil) ?? [] { walk(child as AnyObject, &out, depth: depth + 1) }
    }

    private func report(_ window: NSWindow, seconds: Double = 3) async {
        say("trusted \(AXIsProcessTrusted()) running \(NSApp.isRunning) active \(NSApp.isActive) visible \(window.isVisible) key \(window.isKeyWindow) screen \(String(describing: NSScreen.main?.frame))")
        if let session = CGSessionCopyCurrentDictionary() as? [String: Any] {
            say("locked \(session["CGSSessionScreenIsLocked"] ?? "no") console \(session[kCGSessionOnConsoleKey as String] ?? "?")")
        }
        let app = AXUIElementCreateApplication(getpid())
        let end = Date().addingTimeInterval(seconds)
        var last = ""
        while Date() < end {
            let (error, value) = copy(app, kAXWindowsAttribute)
            let windows = value as? [AXUIElement] ?? []
            var lines: [String] = []
            for item in windows { walk(item, &lines) }
            var own: [String] = []
            walk(window, &own)
            let now = "windows \(error.rawValue) \(windows.count) ids \(windows.map { copy($0, kAXIdentifierAttribute).1 as? String ?? "-" }) system tree \(lines.count) own tree \(own.count)"
            if now != last { say(now); last = now }
            try? await Task.sleep(for: .milliseconds(100))
        }
        say("role \(copy(app, kAXRoleAttribute).0.rawValue) \(copy(app, kAXRoleAttribute).1 as? String ?? "-") children \(copy(app, kAXChildrenAttribute).0.rawValue) \((copy(app, kAXChildrenAttribute).1 as? [AXUIElement])?.count ?? -1) focused \(copy(app, kAXFocusedWindowAttribute).0.rawValue) main \(copy(app, kAXMainWindowAttribute).0.rawValue)")
        var lines: [String] = []
        if let first = (copy(app, kAXWindowsAttribute).1 as? [AXUIElement])?.first { walk(first, &lines) }
        for line in lines { say("system \(line)") }
        var own: [String] = []
        walk(window, &own)
        for line in own { say("own \(line)") }
    }

    /// As the failing tests do it.
    func testPlain() async {
        let window = open()
        await report(window)
    }

    func testFinishLaunching() async {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        NSApp.finishLaunching()
        let window = open()
        await report(window)
    }

    /// Runs the app's own loop once and stops it, then goes on as before.
    func testRunOnce() async {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        DispatchQueue.main.async {
            NSApp.stop(nil)
            if let event = NSEvent.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0,
                                              windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0) {
                NSApp.postEvent(event, atStart: true)
            }
        }
        NSApp.run()
        let window = open()
        await report(window)
    }

    /// Longer, to see whether the list only comes late.
    func testLongRun() async {
        let window = open()
        await report(window, seconds: 12)
    }

    /// Asks before the window exists.
    func testAskFirst() async {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        NSApp.finishLaunching()
        let app = AXUIElementCreateApplication(getpid())
        say("before \(copy(app, kAXWindowsAttribute).0.rawValue)")
        try? await Task.sleep(for: .milliseconds(200))
        let window = open()
        await report(window)
    }
}
