import AppKit
import Carbon.HIToolbox
import FormolaModel
import FormolaProcess
import SwiftUI

/// Option-Space opens a small capture window over the current app. It is a registered
/// hot key, not a keystroke monitor, and exists only while Quick capture is on and
/// Formola runs. Another app's binding is never taken over.
@MainActor @Observable
final class QuickCapture {
    enum State: Equatable { case off, on, taken }

    static let shared = QuickCapture()
    private(set) var state: State = .off
    @ObservationIgnored private var hotKey: EventHotKeyRef?
    @ObservationIgnored private var handler: EventHandlerRef?
    @ObservationIgnored private var panel: NSPanel?
    @ObservationIgnored private weak var app: AppModel?

    func update(_ app: AppModel) {
        self.app = app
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
        let status = RegisterEventHotKey(UInt32(kVK_Space), UInt32(optionKey), id, GetApplicationEventTarget(), 0, &reference)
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
        guard let workspace = app.workspace else { return }
        Task {
            switch await workspace.create(title: title) {
            case .visible, .outside:
                title = ""
                note = nil
                close()
            case .failed(let message):
                note = message
            }
        }
    }
}
