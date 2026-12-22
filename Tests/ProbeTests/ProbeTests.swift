import AppKit
import ApplicationServices
import SwiftUI
import XCTest

func say(_ text: String) { print("PROBE \(text)"); fflush(stdout) }

struct Sample: View {
    @State private var on = false
    @State private var saved = false
    @State private var text = ""
    @State private var sheet = false
    @FocusState private var focused: Bool
    var body: some View {
        VStack {
            Text("Hello there")
            Button("Press me") { on.toggle() }
            Toggle("I saved it", isOn: $saved).toggleStyle(.checkbox)
            TextField("Name", text: $text, axis: .vertical).focused($focused).accessibilityLabel("Your name")
            Button { sheet = true } label: { Image(systemName: "trash") }.buttonStyle(.plain).accessibilityLabel("Remove it")
            Menu { Button("One") {} } label: { Image(systemName: "ellipsis") }.accessibilityLabel("More")
            Text(on ? "It is on" : "It is off")
            Text(saved ? "It is saved with \(text)" : "It is not saved")
            Button("Continue") { on.toggle() }.keyboardShortcut(.defaultAction)
        }
        .padding()
        .onAppear { focused = true }
        .sheet(isPresented: $sheet) {
            VStack { Text("In the sheet"); Button("Close it") { sheet = false }.keyboardShortcut(.defaultAction) }.padding(40)
        }
    }
}

@MainActor
struct Control {
    private let element: AXUIElement
    private init(_ element: AXUIElement) { self.element = element }
    static let app = Control(AXUIElementCreateApplication(getpid()))

    func ask(_ attribute: String) -> (AXError, CFTypeRef?) {
        var value: CFTypeRef?
        return (AXUIElementCopyAttributeValue(element, attribute as CFString, &value), value)
    }
    private func read(_ attribute: String) -> CFTypeRef? {
        let (error, value) = ask(attribute)
        return error == .success ? value : nil
    }
    private func list(_ attribute: String) -> [Control] { (read(attribute) as? [AXUIElement] ?? []).map { Control($0) } }
    var role: String { read(kAXRoleAttribute) as? String ?? "" }
    var identifier: String? { read(kAXIdentifierAttribute) as? String }
    var name: String {
        if let described = read(kAXDescriptionAttribute) as? String, !described.isEmpty { return described }
        return read(kAXTitleAttribute) as? String ?? ""
    }
    var value: String { read(kAXValueAttribute).map { "\($0)" } ?? "" }
    var isEnabled: Bool { read(kAXEnabledAttribute) as? Bool ?? true }
    var isWindowButton: Bool {
        let kind = read(kAXSubroleAttribute) as? String ?? ""
        return [kAXCloseButtonSubrole, kAXMinimizeButtonSubrole, kAXZoomButtonSubrole, kAXFullScreenButtonSubrole].contains(kind)
    }
    var canBePressed: Bool {
        var names: CFArray?
        guard AXUIElementCopyActionNames(element, &names) == .success else { return false }
        return (names as? [String])?.contains(kAXPressAction) == true
    }
    var children: [Control] { list(kAXChildrenAttribute) }
    var windows: [Control] { list(kAXWindowsAttribute) }
    func press() -> AXError { AXUIElementPerformAction(element, kAXPressAction as CFString) }
    func focus() -> AXError { AXUIElementSetAttributeValue(element, kAXFocusedAttribute as CFString, true as CFTypeRef) }
}

@MainActor final class Answer<T> { var value: T? }

/// Runs a question as an ordinary turn of the main queue, outside any task.
@MainActor func outside<T>(_ question: @escaping @MainActor () -> T) async -> T {
    let answer = Answer<T>()
    await withCheckedContinuation { done in
        DispatchQueue.main.async {
            answer.value = question()
            done.resume()
        }
    }
    return answer.value!
}

@MainActor
final class ProbeTests: XCTestCase {
    private static let launched: Void = { _ = NSApplication.shared; NSApp.setActivationPolicy(.regular); NSApp.finishLaunching() }()

    private func open(_ name: String = "probe-window", launch: Bool = true) -> NSWindow {
        if launch { Self.launched } else { _ = NSApplication.shared; NSApp.setActivationPolicy(.regular) }
        let window = NSWindow(contentRect: CGRect(x: 80, y: 80, width: 400, height: 380),
                              styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: Sample())
        window.setAccessibilityIdentifier(name)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        return window
    }

    private func controls(_ window: NSWindow) -> [Control] {
        let mark = window.accessibilityIdentifier()
        guard let root = Control.app.windows.first(where: { $0.identifier == mark }) else { return [] }
        var found: [Control] = []
        func visit(_ control: Control) {
            guard found.count < 2000 else { return }
            found.append(control)
            for child in control.children { visit(child) }
        }
        for child in root.children where !child.isWindowButton { visit(child) }
        return found
    }

    private func settle(_ seconds: Double) async { try? await Task.sleep(for: .milliseconds(Int(seconds * 1000))) }

    private func tell(_ window: NSWindow, _ when: String) {
        say("\(when): windows \(Control.app.ask(kAXWindowsAttribute).0.rawValue) \(Control.app.windows.map { $0.identifier ?? "-" }) key \(window.isKeyWindow) active \(NSApp.isActive)")
        for control in controls(window) { say("  \(control.role) | \(control.name) | \(control.value) | \(control.isEnabled) | \(control.canBePressed)") }
    }

    private func named(_ window: NSWindow, _ name: String) -> Control? { controls(window).first { $0.name == name } }

    private func send(_ window: NSWindow, _ characters: String, _ code: UInt16) {
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                               windowNumber: window.windowNumber, context: nil, characters: characters,
                                               charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code) else { continue }
            NSApp.sendEvent(event)
        }
    }

    /// Everything the real tests do, each question asked outside a task.
    func testOutside() async {
        let window = open("first")
        let second = open("second")
        await settle(0.6)
        await outside { self.tell(window, "first look") }
        await settle(0.4)
        await outside { self.tell(window, "second look") }
        say("press \(await outside { self.named(window, "Press me")?.press().rawValue ?? 1 })")
        await settle(0.3)
        say("check \(await outside { self.named(window, "I saved it")?.press().rawValue ?? 1 })")
        await settle(0.3)
        say("focus \(await outside { self.named(window, "Your name")?.focus().rawValue ?? 1 })")
        await settle(0.2)
        say("responder \(String(describing: window.firstResponder.map { Swift.type(of: $0) }))")
        (window.firstResponder as? NSTextView)?.insertText("Ada", replacementRange: NSRange(location: NSNotFound, length: 0))
        await settle(0.3)
        await outside { self.tell(window, "after pressing, checking and typing") }
        window.makeKeyAndOrderFront(nil)
        await settle(0.1)
        send(window, "\r", 36)
        await settle(0.4)
        await outside { self.tell(window, "after Return in the field") }
        say("remove \(await outside { self.named(window, "Remove it")?.press().rawValue ?? 1 })")
        await settle(1)
        await outside { self.tell(window, "with a sheet \(window.attachedSheet != nil)") }
        if let sheet = window.attachedSheet { sheet.makeKeyAndOrderFront(nil); await settle(0.1); send(sheet, "\r", 36) }
        await settle(1)
        await outside { self.tell(window, "after Return in the sheet \(window.attachedSheet != nil)") }
        await outside { self.tell(second, "second") }
        say("done")
    }

    func testReads() async {
        let window = open()
        for step in 0..<4 { await settle(0.4); tell(window, "after \(step)") }
    }

    /// Asks without ever giving the run loop a turn.
    func testReadsInOneBreath() async {
        let window = open()
        tell(window, "at once")
        tell(window, "again")
    }

    func testWorksTheWindow() async {
        let window = open()
        await settle(0.6)
        _ = controls(window)
        await settle(0.4)
        say("press \(named(window, "Press me")?.press().rawValue ?? 1)")
        say("check \(named(window, "I saved it")?.press().rawValue ?? 1)")
        await settle(0.3)
        say("focus \(named(window, "Your name")?.focus().rawValue ?? 1)")
        await settle(0.2)
        say("responder \(String(describing: window.firstResponder.map { type(of: $0) }))")
        (window.firstResponder as? NSTextView)?.insertText("Ada", replacementRange: NSRange(location: NSNotFound, length: 0))
        await settle(0.3)
        tell(window, "after pressing, checking and typing")
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                               windowNumber: window.windowNumber, context: nil, characters: "\r",
                                               charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36) else { continue }
            NSApp.sendEvent(event)
        }
        await settle(0.3)
        tell(window, "after Return in the field")
    }

    func testSheetAndSecondWindow() async {
        let first = open("first")
        let second = open("second")
        await settle(0.6)
        _ = controls(first)
        await settle(0.4)
        say("remove \(named(first, "Remove it")?.press().rawValue ?? 1)")
        await settle(1)
        tell(first, "first with a sheet \(first.attachedSheet != nil)")
        say("close \(named(first, "Close it")?.press().rawValue ?? 1)")
        await settle(1)
        tell(first, "first after closing \(first.attachedSheet != nil)")
        tell(second, "second")
    }

    func testAsBefore() async {
        let window = open(launch: false)
        for step in 0..<2 { await settle(0.4); tell(window, "after \(step)") }
    }
}
