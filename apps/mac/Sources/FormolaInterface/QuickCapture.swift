import AppKit
import Carbon.HIToolbox
import FormolaModel
import FormolaProcess
import SwiftUI

/// A chosen shortcut, Option-Space by default, opens a small capture window over the
/// current app. It is a registered hot key, not a keystroke monitor, and exists only while
/// Quick capture is on and Formola runs. Another app's binding is never taken over.
@MainActor @Observable
final class QuickCapture {
    enum State: Equatable { case off, on, taken }

    static let shared = QuickCapture()
    private(set) var state: State = .off
    /// The shortcut asked for, registered or refused.
    private(set) var shortcut = Shortcut.standard
    @ObservationIgnored private var hotKey: EventHotKeyRef?
    @ObservationIgnored private var handler: EventHandlerRef?
    @ObservationIgnored private var panel: NSPanel?
    @ObservationIgnored private weak var app: AppModel?

    /// Registers the stored shortcut while Quick capture is on; a changed one replaces the
    /// old registration, which is released first.
    func update(_ app: AppModel) {
        self.app = app
        let wanted = Shortcut(app.shortcuts.values)
        if wanted != shortcut, hotKey != nil { unregister() }
        shortcut = wanted
        if app.general.quickCapture { register() } else { unregister() }
    }

    private func register() {
        guard hotKey == nil else { return }
        if handler == nil {
            var kind = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
            InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
                Task { @MainActor in QuickCapture.shared.show() }
                return noErr
            }, 1, &kind, nil, &handler)
        }
        var reference: EventHotKeyRef?
        let id = EventHotKeyID(signature: OSType(0x464F524D), id: 1)
        let status = RegisterEventHotKey(shortcut.keyCode, shortcut.carbonModifiers, id, GetApplicationEventTarget(), 0, &reference)
        if status == noErr, let reference {
            hotKey = reference
            state = .on
        } else {
            state = .taken
        }
    }

    func unregister() {
        if let hotKey { UnregisterEventHotKey(hotKey) }
        hotKey = nil
        state = .off
        panel?.orderOut(nil)
    }

    /// A floating panel that takes typing without activating Formola, so the previous
    /// app keeps focus when it closes.
    func show() {
        guard let app else { return }
        if panel == nil {
            let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 520, height: 96),
                                styleMask: [.nonactivatingPanel, .titled, .fullSizeContentView], backing: .buffered, defer: false)
            panel.isFloatingPanel = true
            panel.level = .floating
            panel.titleVisibility = .hidden
            panel.titlebarAppearsTransparent = true
            panel.hidesOnDeactivate = false
            panel.isReleasedWhenClosed = false
            panel.backgroundColor = NSColor(Palette.floor)
            panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
            panel.contentView = NSHostingView(rootView: Themed(app: app) {
                QuickCaptureView(app: app, close: { QuickCapture.shared.dismiss() })
            })
            self.panel = panel
        }
        panel?.center()
        panel?.makeKeyAndOrderFront(nil)
    }

    func dismiss() { panel?.orderOut(nil) }

    var panelWindow: NSPanel? { panel }
}

struct QuickCaptureView: View {
    let app: AppModel
    let close: () -> Void
    @Environment(\.look) private var look
    @State private var title = ""
    @State private var note: String?
    /// A second Return must not make a second issue.
    @State private var creating = false
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            HStack(spacing: Gap.panel) {
                FMark(size: 18)
                TextField("", text: $title, prompt: Text(app.workspace.map { "New issue in \($0.name)" }
                    ?? "Open a workspace in Formola first").foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(look.ui(16))
                    .focused($focused)
                    .onSubmit(create)
                    .onExitCommand(perform: close)
                    .disabled(app.workspace?.canWrite != true)
                    .accessibilityLabel("New issue title")
            }
            Text(note ?? "Enter to create · Escape to close")
                .font(look.ui(TypeSize.metadata))
                .foregroundStyle(note == nil ? Palette.ink3 : Palette.signal)
        }
        .padding(16)
        .frame(width: 520, alignment: .leading)
        .background(Palette.panel)
        .onAppear { focused = true }
    }

    private func create() {
        guard let workspace = app.workspace, !creating else { return }
        creating = true
        let submitted = title
        Task {
            defer { creating = false }
            switch await workspace.create(title: submitted) {
            case .visible, .outside:
                guard title == submitted else { return }
                title = ""
                note = nil
                close()
            case .uncertain:
                if title == submitted { title = "" }
                note = Words.lostReply
            case .failed(let message):
                note = message
            }
        }
    }
}

/// A key with its modifiers, as stored in the shortcuts record and shown as keys.
struct Shortcut: Equatable {
    typealias Modifier = ShortcutPreferences.Modifier
    let keyCode: UInt32
    let modifiers: [Modifier]

    static let standard = Shortcut(keyCode: UInt32(kVK_Space), modifiers: [.option])

    init(keyCode: UInt32, modifiers: [Modifier]) {
        self.keyCode = keyCode
        // Stored and shown in the order macOS writes them: ⌃ ⌥ ⇧ ⌘.
        self.modifiers = Modifier.allCases.filter(modifiers.contains)
    }

    init(_ values: ShortcutPreferences) {
        guard let key = values.quickCaptureKey, let modifiers = values.quickCaptureModifiers,
              let code = UInt32(exactly: key) else { self = .standard; return }
        self.init(keyCode: code, modifiers: modifiers)
    }

    /// From a key press while recording. Nil unless Command, Option or Control is held, so a
    /// shortcut can't take over ordinary typing in other apps.
    init?(event: NSEvent) {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        var held: [Modifier] = []
        if flags.contains(.control) { held.append(.control) }
        if flags.contains(.option) { held.append(.option) }
        if flags.contains(.shift) { held.append(.shift) }
        if flags.contains(.command) { held.append(.command) }
        guard held.contains(where: { $0 != .shift }) else { return nil }
        self.init(keyCode: UInt32(event.keyCode), modifiers: held)
    }

    var carbonModifiers: UInt32 {
        modifiers.reduce(0) { mask, modifier in
            switch modifier {
            case .control: mask | UInt32(controlKey)
            case .option: mask | UInt32(optionKey)
            case .shift: mask | UInt32(shiftKey)
            case .command: mask | UInt32(cmdKey)
            }
        }
    }

    /// "⌥ Space", "⌃⌥ N".
    var title: String {
        let marks = modifiers.map { modifier -> String in
            switch modifier {
            case .control: "⌃"
            case .option: "⌥"
            case .shift: "⇧"
            case .command: "⌘"
            }
        }.joined()
        return marks + " " + Self.keyName(keyCode)
    }

    /// Words VoiceOver reads: "Option Space".
    var spoken: String {
        (modifiers.map { $0.rawValue.capitalized } + [Self.keyName(keyCode)]).joined(separator: " ")
    }

    /// The key's name on the current keyboard layout.
    static func keyName(_ code: UInt32) -> String {
        switch Int(code) {
        case kVK_Space: return "Space"
        case kVK_Return: return "Return"
        case kVK_Tab: return "Tab"
        case kVK_Escape: return "Escape"
        case kVK_Delete: return "Delete"
        case kVK_LeftArrow: return "←"
        case kVK_RightArrow: return "→"
        case kVK_UpArrow: return "↑"
        case kVK_DownArrow: return "↓"
        default: break
        }
        guard let source = TISCopyCurrentKeyboardLayoutInputSource()?.takeRetainedValue(),
              let pointer = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return "Key \(code)" }
        let layout = Unmanaged<CFData>.fromOpaque(pointer).takeUnretainedValue() as Data
        var dead: UInt32 = 0
        var length = 0
        var characters = [UniChar](repeating: 0, count: 4)
        let status = layout.withUnsafeBytes { raw -> OSStatus in
            guard let base = raw.bindMemory(to: UCKeyboardLayout.self).baseAddress else { return -1 }
            return UCKeyTranslate(base, UInt16(code), UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()),
                                  OptionBits(kUCKeyTranslateNoDeadKeysBit), &dead, 4, &length, &characters)
        }
        guard status == noErr, length > 0 else { return "Key \(code)" }
        return String(utf16CodeUnits: characters, count: length).uppercased()
    }
}

/// Click, then press the new shortcut. Escape cancels; Delete restores Option-Space. It
/// listens only inside Formola's own window while recording, never system-wide.
struct ShortcutRecorder: View {
    let app: AppModel
    @Environment(\.look) private var look
    @State private var recording = false
    @State private var monitor: Any?
    @State private var note: String?

    private var shortcut: Shortcut { Shortcut(app.shortcuts.values) }

    var body: some View {
        VStack(alignment: .trailing, spacing: Gap.tight) {
            HStack(spacing: Gap.control) {
                Button { recording ? stop() : start() } label: {
                    Text(recording ? "Type a shortcut…" : shortcut.title)
                        .font(look.mono(TypeSize.label)).foregroundStyle(recording ? Palette.ink2 : Palette.ink)
                        .padding(.horizontal, 8).frame(minWidth: 96, minHeight: 24)
                        .background(RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .strokeBorder(recording ? Color(nsColor: .keyboardFocusIndicatorColor) : Palette.line3,
                                          lineWidth: recording ? 2 : 1))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(recording ? "Recording a shortcut" : "Quick capture shortcut, \(shortcut.spoken)")
                .accessibilityHint("Press, then type the new shortcut. Escape cancels.")
                if shortcut != .standard, !recording {
                    Button("Reset") { save(nil) }.buttonStyle(.plain).foregroundStyle(Palette.ink2)
                }
            }
            if let note { Text(note).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3) }
        }
        .onDisappear { stop() }
    }

    private func start() {
        note = nil
        recording = true
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            // Local monitors run on the main thread.
            MainActor.assumeIsolated { record(event) }
            return nil
        }
    }

    private func record(_ event: NSEvent) {
        switch Int(event.keyCode) {
        case kVK_Escape:
            stop()
        case kVK_Delete where event.modifierFlags.intersection([.command, .option, .control]).isEmpty:
            save(nil)
        default:
            if let shortcut = Shortcut(event: event) { save(shortcut) }
            else { note = "Hold Command, Option or Control with the key." }
        }
    }

    private func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        recording = false
    }

    /// Stores the shortcut on this Mac, or the default for nil, and registers it at once.
    private func save(_ shortcut: Shortcut?) {
        stop()
        app.shortcuts.update { values in
            values.quickCaptureKey = shortcut.map { Int($0.keyCode) }
            values.quickCaptureModifiers = shortcut?.modifiers
        }
        QuickCapture.shared.update(app)
        if QuickCapture.shared.state == .taken {
            note = "Another app uses \(QuickCapture.shared.shortcut.title). Choose another."
        }
    }
}
