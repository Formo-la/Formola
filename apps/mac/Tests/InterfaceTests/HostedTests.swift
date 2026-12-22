import AppKit
import SwiftUI
import XCTest
@testable import FormolaInterface

/// Puts real views in real windows, drives them by keyboard and mouse, and saves pictures
/// for visual review. Pictures go to TEST_EVIDENCE.
@MainActor
class HostedTests: XCTestCase {
    private var windows: [NSWindow] = []

    override func setUp() async throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        Typeface.register()
    }

    override func tearDown() async throws {
        for window in windows { window.orderOut(nil) }
        windows = []
    }

    var evidence: URL {
        let path = ProcessInfo.processInfo.environment["TEST_EVIDENCE"]
            ?? URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../../.local/evidence/mac-ui").path
        let url = URL(fileURLWithPath: path).standardizedFileURL
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    /// Puts a view in a real window, lets it settle, then saves a picture of it.
    @discardableResult
    func show<V: View>(_ view: V, _ size: CGSize, _ name: String, scheme: ColorScheme = .dark) async throws -> NSWindow {
        let content = view.environment(\.look, Look()).preferredColorScheme(scheme)
        let host = NSHostingView(rootView: content)
        let window = NSWindow(contentRect: CGRect(origin: CGPoint(x: 80, y: 80), size: size),
                              styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.backgroundColor = NSColor(Palette.floor)
        window.appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)
        window.contentView = host
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        windows.append(window)
        await settle(0.6)
        try snapshot(window, name)
        return window
    }

    func snapshot(_ window: NSWindow, _ name: String) throws {
        guard let view = window.contentView else { return }
        view.layoutSubtreeIfNeeded()
        let bounds = view.bounds
        let rep = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: bounds))
        // Draw system controls in the window's effective appearance, as on screen.
        window.effectiveAppearance.performAsCurrentDrawingAppearance { view.cacheDisplay(in: bounds, to: rep) }
        let data = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        try data.write(to: evidence.appendingPathComponent("\(name).png"))
    }

    /// Suspends so the app's own tasks and SwiftUI updates run on the main actor.
    func settle(_ seconds: Double) async {
        try? await Task.sleep(for: .milliseconds(Int(seconds * 1000)))
    }

    // XCTest offers its subclasses' methods to Objective-C, which can't take this closure.
    @nonobjc func wait(_ timeout: Double = 6, until condition: () -> Bool) async -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if condition() { return true }
            await settle(0.05)
        }
        return condition()
    }

    func press(_ window: NSWindow, _ characters: String, code: UInt16, modifiers: NSEvent.ModifierFlags = []) async {
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: modifiers,
                                               timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                               context: nil, characters: characters, charactersIgnoringModifiers: characters,
                                               isARepeat: false, keyCode: code) else { continue }
            NSApp.sendEvent(event)
        }
        await settle(0.25)
    }

    static let down = String(Character(UnicodeScalar(NSDownArrowFunctionKey)!))

    /// The window as drawn, for reading pixels.
    func picture(_ window: NSWindow) throws -> NSBitmapImageRep {
        let view = try XCTUnwrap(window.contentView)
        view.layoutSubtreeIfNeeded()
        let rep = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        window.effectiveAppearance.performAsCurrentDrawingAppearance { view.cacheDisplay(in: view.bounds, to: rep) }
        return rep
    }

    /// The color at a point measured in points from the window's top left.
    func color(_ rep: NSBitmapImageRep, _ x: CGFloat, _ y: CGFloat, width: CGFloat) -> (r: Int, g: Int, b: Int) {
        let scale = CGFloat(rep.pixelsWide) / width
        guard let color = rep.colorAt(x: Int(x * scale), y: Int(y * scale))?.usingColorSpace(.sRGB) else { return (0, 0, 0) }
        return (Int(color.redComponent * 255), Int(color.greenComponent * 255), Int(color.blueComponent * 255))
    }

    /// The scroll view behind a SwiftUI one.
    func scroll(_ view: NSView?) -> NSScrollView? {
        if let found = view as? NSScrollView { return found }
        for child in view?.subviews ?? [] { if let found = scroll(child) { return found } }
        return nil
    }

    /// Where a panel that starts at the top of an otherwise empty window ends, as drawn.
    func bottom(_ window: NSWindow) throws -> CGFloat {
        let rep = try picture(window)
        let bytes = try XCTUnwrap(rep.bitmapData)
        let middle = rep.pixelsWide / 2 * (rep.bitsPerPixel / 8) + 1
        let last = (0..<rep.pixelsHigh).last { bytes[$0 * rep.bytesPerRow + middle] > 4 } ?? 0
        return CGFloat(last + 1) * (window.contentView?.bounds.height ?? 0) / CGFloat(rep.pixelsHigh)
    }

    /// A left click at a point measured from the window's top left. The mouse-up is queued
    /// first so a control that tracks the mouse finds it, and is sent if nothing took it.
    func click(_ window: NSWindow, x: CGFloat, y: CGFloat, count: Int = 1) {
        guard let view = window.contentView else { return }
        let point = view.convert(NSPoint(x: x, y: view.isFlipped ? y : view.bounds.height - y), to: nil)
        func event(_ type: NSEvent.EventType) -> NSEvent? {
            NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                               windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: count,
                               pressure: type == .leftMouseDown ? 1 : 0)
        }
        guard let down = event(.leftMouseDown), let up = event(.leftMouseUp) else { return }
        NSApp.postEvent(up, atStart: false)
        NSApp.sendEvent(down)
        if let queued = NSApp.nextEvent(matching: .leftMouseUp, until: Date(), inMode: .default, dequeue: true) {
            NSApp.sendEvent(queued)
        }
    }

    func doubleClick(_ window: NSWindow, x: CGFloat, y: CGFloat) {
        click(window, x: x, y: y)
        click(window, x: x, y: y, count: 2)
    }
}

// MARK: By name, as assistive technology finds things

extension HostedTests {
    /// Everything assistive technology finds in a window, in order.
    func elements(_ window: NSWindow) -> [any NSAccessibilityProtocol] {
        var found: [any NSAccessibilityProtocol] = []
        func visit(_ item: Any) {
            guard found.count < 2000, let element = item as? any NSAccessibilityProtocol else { return }
            found.append(element)
            for child in element.accessibilityChildren() ?? [] { visit(child) }
        }
        for child in window.contentView?.accessibilityChildren() ?? [] { visit(child) }
        return found
    }

    /// The same, as text beside the pictures.
    func describe(_ window: NSWindow, _ name: String) throws {
        let lines = elements(window).map { element in
            [element.accessibilityRole()?.rawValue ?? "?", element.accessibilityLabel() ?? "", element.accessibilityTitle() ?? "",
             (element.accessibilityValue() as? String) ?? "", element.isAccessibilityEnabled() ? "" : "disabled"].joined(separator: " | ")
        }
        try Data(lines.joined(separator: "\n").utf8).write(to: evidence.appendingPathComponent("\(name).txt"))
    }

    /// Presses a control by its name.
    func activate(_ window: NSWindow, _ name: String, file: StaticString = #filePath, line: UInt = #line) async {
        window.makeKeyAndOrderFront(nil)
        guard let control = elements(window).first(where: {
            [$0.accessibilityLabel(), $0.accessibilityTitle()].contains(name) && $0.isAccessibilityEnabled()
        }) else {
            try? describe(window, "missing-\(name.prefix(20))")
            return XCTFail("Nothing to press is called \(name)", file: file, line: line)
        }
        XCTAssertTrue(control.accessibilityPerformPress(), "\(name) can be pressed", file: file, line: line)
        await settle(0.3)
    }

    /// Types into whatever has the keyboard.
    func type(_ window: NSWindow, _ text: String, file: StaticString = #filePath, line: UInt = #line) async {
        window.makeKeyAndOrderFront(nil)
        let ready = await wait(2) { window.firstResponder is NSTextView }
        XCTAssertTrue(ready, "A field has the keyboard", file: file, line: line)
        (window.firstResponder as? NSTextView)?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        await settle(0.2)
    }

    /// Return, for the page's main button.
    func proceed(_ window: NSWindow) async {
        window.makeKeyAndOrderFront(nil)
        await settle(0.1)
        await press(window, "\r", code: 36)
    }
}
