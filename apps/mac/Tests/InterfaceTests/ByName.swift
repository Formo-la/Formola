import AppKit
import ApplicationServices
import XCTest

/// One thing in a window as VoiceOver gets it: through the system's accessibility API.
/// SwiftUI describes its views only once something asked that way. A process may ask itself
/// without permission and is answered on the asking thread, so only the main one may ask.
@MainActor
struct Control {
    private let element: AXUIElement

    private init(_ element: AXUIElement) { self.element = element }

    /// This process, which lists its windows.
    static let app = Control(AXUIElementCreateApplication(getpid()))

    private func read(_ attribute: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute as CFString, &value) == .success else { return nil }
        return value
    }

    private func list(_ attribute: String) -> [Control] {
        (read(attribute) as? [AXUIElement] ?? []).map { Control($0) }
    }

    var role: String { read(kAXRoleAttribute) as? String ?? "" }
    var identifier: String? { read(kAXIdentifierAttribute) as? String }
    /// The description, or the title where there is none.
    var name: String {
        if let described = read(kAXDescriptionAttribute) as? String, !described.isEmpty { return described }
        return read(kAXTitleAttribute) as? String ?? ""
    }
    var value: String { read(kAXValueAttribute).map { "\($0)" } ?? "" }
    var isEnabled: Bool { read(kAXEnabledAttribute) as? Bool ?? true }
    /// Close, minimize and zoom belong to the system.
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

extension HostedTests {
    /// Everything assistive technology finds in a window and its sheet, in order.
    func controls(_ window: NSWindow) -> [Control] {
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

    private func find(_ window: NSWindow, _ name: String, _ fits: (Control) -> Bool,
                      file: StaticString, line: UInt) async throws -> Control {
        window.makeKeyAndOrderFront(nil)
        var found: Control?
        _ = await wait(6) {
            found = controls(window).first { $0.name == name && $0.isEnabled && fits($0) }
            return found != nil
        }
        if found == nil { try write(window, "missing-\(name.filter(\.isLetter).prefix(24))") }
        return try XCTUnwrap(found, "Nothing usable is called \(name)", file: file, line: line)
    }

    private func write(_ window: NSWindow, _ name: String) throws {
        let lines = controls(window).map { [$0.role, $0.name, $0.value, $0.isEnabled ? "" : "off"].joined(separator: " | ") }
        try Data(lines.joined(separator: "\n").utf8).write(to: evidence.appendingPathComponent("\(name).txt"))
    }

    /// What VoiceOver finds, as text beside the window's picture. Everything someone can use
    /// there has a name.
    func describe(_ window: NSWindow, _ name: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        var found: [Control] = []
        _ = await wait(3) {
            let before = found.count
            found = controls(window)
            return found.count > 1 && found.count == before
        }
        try write(window, name)
        XCTAssertGreaterThan(found.count, 1, "VoiceOver finds nothing in \(name)", file: file, line: line)
        let usable = [kAXButtonRole, kAXCheckBoxRole, kAXRadioButtonRole, kAXPopUpButtonRole, kAXMenuButtonRole, kAXTextFieldRole, kAXTextAreaRole]
        for control in found where usable.contains(control.role) && control.name.isEmpty {
            XCTFail("\(control.role) in \(name) has no name. Its value is \(control.value)", file: file, line: line)
        }
    }

    /// Waits until the window says something.
    func says(_ window: NSWindow, _ text: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        let said = await wait(12) { controls(window).contains { $0.name.contains(text) || $0.value.contains(text) } }
        if !said { try write(window, "unsaid-\(text.filter(\.isLetter).prefix(24))") }
        XCTAssertTrue(said, "Nothing says \(text)", file: file, line: line)
    }

    /// Presses a control by its name.
    func activate(_ window: NSWindow, _ name: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        let control = try await find(window, name, { $0.canBePressed }, file: file, line: line)
        XCTAssertEqual(control.press(), .success, name, file: file, line: line)
        await settle(0.3)
    }

    /// Replaces what a field holds, found by its name.
    func fill(_ window: NSWindow, _ name: String, _ text: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        let field = try await find(window, name, { [kAXTextFieldRole, kAXTextAreaRole].contains($0.role) }, file: file, line: line)
        XCTAssertEqual(field.focus(), .success, name, file: file, line: line)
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
    func proceed(_ window: NSWindow) async {
        let front = window.attachedSheet ?? window
        front.makeKeyAndOrderFront(nil)
        await settle(0.1)
        await press(front, "\r", code: 36)
    }
}
