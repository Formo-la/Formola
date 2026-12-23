import AppKit
import ApplicationServices
import XCTest

/// One thing in a window as VoiceOver gets it: through the system's accessibility API, which
/// is what makes SwiftUI describe its views at all.
struct Control {
    let role: String
    /// The description, or the title where there is none, or the text that is its title.
    let name: String
    let value: String
    let isEnabled: Bool
    let canBePressed: Bool
    /// On the screen, measured from its top left.
    let frame: CGRect
    fileprivate let element: AXUIElement

    fileprivate init(_ element: AXUIElement) {
        func read(_ attribute: String) -> Any? { Self.read(element, attribute) }
        var actions: CFArray?
        AXUIElementCopyActionNames(element, &actions)
        let named = [kAXDescriptionAttribute, kAXTitleAttribute].lazy.compactMap { read($0) as? String }.first { !$0.isEmpty }
        self.element = element
        role = read(kAXRoleAttribute) as? String ?? ""
        name = named ?? read(kAXTitleUIElementAttribute).flatMap { Self.read($0 as! AXUIElement, kAXValueAttribute) as? String } ?? ""
        value = read(kAXValueAttribute).map { "\($0)" } ?? ""
        isEnabled = read(kAXEnabledAttribute) as? Bool ?? true
        canBePressed = (actions as? [String])?.contains(kAXPressAction) == true
        var place = CGPoint.zero, size = CGSize.zero
        if let value = read(kAXPositionAttribute) { AXValueGetValue(value as! AXValue, .cgPoint, &place) }
        if let value = read(kAXSizeAttribute) { AXValueGetValue(value as! AXValue, .cgSize, &size) }
        frame = CGRect(origin: place, size: size)
    }

    fileprivate static func read(_ element: AXUIElement, _ attribute: String) -> Any? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, attribute as CFString, &value) == .success ? value : nil
    }

    fileprivate static func all(_ element: AXUIElement, _ attribute: String) -> [AXUIElement] {
        read(element, attribute) as? [AXUIElement] ?? []
    }
}

@MainActor private final class Answer<T> { var value: T? }

extension HostedTests {
    /// A process may ask the system about itself without permission. It's answered on the
    /// thread that asks, inside whatever runs there. So ask on the main thread, in a turn of
    /// its own: inside a Swift task, SwiftUI's answer once crashed on macOS 26.
    private func ask<T>(_ question: @escaping @MainActor () -> T) async -> T {
        let answer = Answer<T>()
        await withCheckedContinuation { done in
            DispatchQueue.main.async {
                answer.value = question()
                done.resume()
            }
        }
        return answer.value!
    }

    /// Everything assistive technology finds in a window and its sheet, in order.
    func controls(_ window: NSWindow) async -> [Control] {
        let mark = window.accessibilityIdentifier()
        // Close, minimize and zoom belong to the system, and so do the parts of a scroll bar.
        let system = [kAXCloseButtonSubrole, kAXMinimizeButtonSubrole, kAXZoomButtonSubrole, kAXFullScreenButtonSubrole]
        return await ask {
            let app = AXUIElementCreateApplication(getpid())
            var found: [Control] = []
            func visit(_ element: AXUIElement) {
                guard found.count < 2000 else { return }
                let control = Control(element)
                found.append(control)
                guard control.role != kAXScrollBarRole else { return }
                for child in Control.all(element, kAXChildrenAttribute) { visit(child) }
            }
            for root in Control.all(app, kAXWindowsAttribute) where Control.read(root, kAXIdentifierAttribute) as? String == mark {
                for child in Control.all(root, kAXChildrenAttribute)
                where !system.contains(Control.read(child, kAXSubroleAttribute) as? String ?? "") { visit(child) }
            }
            return found
        }
    }

    /// Looks at a window again until it holds what's wanted, or the time is over.
    @nonobjc private func look(_ window: NSWindow, _ seconds: Double, until fits: ([Control]) -> Bool) async -> [Control] {
        let end = Date().addingTimeInterval(seconds)
        var found = await controls(window)
        while !fits(found), Date() < end {
            await settle(0.05)
            found = await controls(window)
        }
        return found
    }

    @nonobjc private func find(_ window: NSWindow, _ name: String, _ fits: (Control) -> Bool,
                               file: StaticString, line: UInt) async throws -> Control {
        window.makeKeyAndOrderFront(nil)
        func wanted(_ control: Control) -> Bool { control.name == name && control.isEnabled && fits(control) }
        let found = await look(window, 6) { $0.contains(where: wanted) }
        if !found.contains(where: wanted) { try write(found, "missing-\(name.filter(\.isLetter).prefix(24))") }
        return try XCTUnwrap(found.first(where: wanted), "Nothing usable is called \(name)", file: file, line: line)
    }

    private func write(_ found: [Control], _ name: String) throws {
        let lines = found.map { [$0.role, $0.name, $0.value, $0.isEnabled ? "" : "off"].joined(separator: " | ") }
        try Data(lines.joined(separator: "\n").utf8).write(to: evidence.appendingPathComponent("\(name).txt"))
    }

    /// What VoiceOver finds, as text beside the window's picture. Everything someone can use
    /// there has a name, and nothing is of a kind VoiceOver would call unknown.
    func describe(_ window: NSWindow, _ name: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        var count = 0
        let found = await look(window, 3) { controls in
            defer { count = controls.count }
            return controls.count > 1 && controls.count == count
        }
        try write(found, name)
        XCTAssertGreaterThan(found.count, 1, "VoiceOver finds nothing in \(name)", file: file, line: line)
        let usable = [kAXButtonRole, kAXCheckBoxRole, kAXRadioButtonRole, kAXPopUpButtonRole, kAXMenuButtonRole, kAXTextFieldRole, kAXTextAreaRole]
        for control in found where usable.contains(control.role) && control.name.isEmpty {
            XCTFail("\(control.role) in \(name) has no name. Its value is \(control.value)", file: file, line: line)
        }
        for control in found where control.role == kAXUnknownRole {
            XCTFail("VoiceOver has no word for what \(control.name) in \(name) is", file: file, line: line)
        }
    }

    /// Waits until the window says something.
    func says(_ window: NSWindow, _ text: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        func said(_ control: Control) -> Bool { control.name.contains(text) || control.value.contains(text) }
        let found = await look(window, 12) { $0.contains(where: said) }
        if !found.contains(where: said) { try write(found, "unsaid-\(text.filter(\.isLetter).prefix(24))") }
        XCTAssertTrue(found.contains(where: said), "Nothing says \(text)", file: file, line: line)
    }

    /// Waits until someone who only hears the screen was told exactly this.
    func hears(_ text: String, file: StaticString = #filePath, line: UInt = #line) async {
        let told = await wait { heard.contains(text) }
        XCTAssertTrue(told, "Nobody heard \(text). Last: \(heard.suffix(4))", file: file, line: line)
    }

    /// Waits until the window no longer says something.
    func hides(_ window: NSWindow, _ text: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        func said(_ control: Control) -> Bool { control.name.contains(text) || control.value.contains(text) }
        let found = await look(window, 6) { !$0.contains(where: said) }
        XCTAssertFalse(found.contains(where: said), "It still says \(text)", file: file, line: line)
    }

    /// Whether a control is in view, not scrolled out of the window. Waits for it a moment.
    func isInSight(_ window: NSWindow, _ name: String) async -> Bool {
        let top = (NSScreen.screens.first?.frame.maxY ?? 0) - window.frame.maxY
        let room = CGRect(origin: CGPoint(x: window.frame.minX, y: top), size: window.frame.size)
        func seen(_ controls: [Control]) -> Bool { controls.contains { $0.name == name && room.contains($0.frame) } }
        return seen(await look(window, 1.5, until: seen))
    }

    /// Presses a control by its name.
    func activate(_ window: NSWindow, _ name: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        let control = try await find(window, name, \.canBePressed, file: file, line: line)
        let pressed = await ask { AXUIElementPerformAction(control.element, kAXPressAction as CFString) }
        XCTAssertEqual(pressed, .success, name, file: file, line: line)
        await settle(0.3)
    }

    /// Replaces what a field holds, found by its name.
    func fill(_ window: NSWindow, _ name: String, _ text: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        let field = try await find(window, name, { [kAXTextFieldRole, kAXTextAreaRole].contains($0.role) }, file: file, line: line)
        let focused = await ask { AXUIElementSetAttributeValue(field.element, kAXFocusedAttribute as CFString, true as CFTypeRef) }
        XCTAssertEqual(focused, .success, name, file: file, line: line)
        await settle(0.1)
        (window.firstResponder as? NSTextView)?.selectAll(nil)
        await type(window, text, file: file, line: line)
    }

    /// Types into whatever has the keyboard.
    func type(_ window: NSWindow, _ text: String, file: StaticString = #filePath, line: UInt = #line) async {
        window.makeKeyAndOrderFront(nil)
        let ready = await wait(2) { window.firstResponder is NSTextView }
        XCTAssertTrue(ready, "A field has the keyboard", file: file, line: line)
        (window.firstResponder as? NSTextView)?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        await settle(0.2)
    }

    /// Return, for the main button of the page in front.
    func proceed(_ window: NSWindow) async { await key(window, "\r", 36) }
    /// Escape, for the way out of whatever is in front.
    func escape(_ window: NSWindow) async { await key(window, "\u{1b}", 53) }
    /// Tab, for the next field.
    func tab(_ window: NSWindow) async { await key(window, "\t", 48) }

    private func key(_ window: NSWindow, _ text: String, _ code: UInt16) async {
        let front = window.attachedSheet ?? window
        front.makeKeyAndOrderFront(nil)
        await settle(0.1)
        await press(front, text, code: code)
    }
}
