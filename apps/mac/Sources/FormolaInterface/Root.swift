import AppKit
import FormolaModel
import FormolaProcess
import Network
import SwiftUI

/// Compact defaults. Keep the controls usable at the minimum width.
enum WindowSize {
    static let list = CGSize(width: 380, height: 680)
    static let issue = CGSize(width: 720, height: 640)
    static let single = CGSize(width: 640, height: 600)
    static let trash = CGSize(width: 460, height: 520)
    static let sync = CGSize(width: 480, height: 620)
    static let join = CGSize(width: 460, height: 560)
}

extension View {
    func workspaceFrame(_ size: CGSize, minimumHeight: CGFloat) -> some View {
        frame(minWidth: size.width, idealWidth: size.width, maxWidth: .infinity,
              minHeight: minimumHeight, idealHeight: size.height, maxHeight: .infinity)
    }
}

enum WindowID {
    static let list = "list"
    static let issue = "issue"
    static let single = "issue-window"
    static let trash = "trash"
    static let sync = "sync"
    static let join = "join"
}

/// Interface state the menu bar and the list window share.
@MainActor @Observable
final class ListUI {
    var sheet: ToolSheet?
    /// Opening a different menu forgets the row it was anchored to.
    var menu: ToolMenu? { didSet { if menu != oldValue { menuAnchor = nil } } }
    /// The row whose status mark opened the Status menu, so it opens beside that mark.
    var menuAnchor: String?
    var commands = false
    var capturing = false
    /// Views: a sheet, the Display popover and the formula line's add field.
    var viewSheet: ViewSheet?
    var display = false
    var adding = false
    /// The saved view whose name is being edited in its tab.
    var renaming: ViewRef?
    /// Who a new view is saved for, chosen beside Save View.
    var audience: ViewScope = .personal
    /// A view's name is being typed; window-wide keys stand back.
    var naming = false
    /// Keys for an open menu arrive through the list, which keeps focus.
    var menuCommand: MenuCommand?
}

struct MenuCommand: Equatable {
    enum Kind: Equatable { case move(Int), choose, digit(Int) }
    let kind: Kind
    let id = UUID()
}

/// Which build is running. Development and debug builds say so on screen.
public struct BuildInfo: Sendable {
    public enum Channel: String, Sendable { case production, development, staging, debug }
    public let channel: Channel
    public let version: String
    public let commit: String?

    public init(channel: Channel, version: String, commit: String?) {
        self.channel = channel
        self.version = version
        self.commit = commit
    }

    public var isDevelopment: Bool { channel != .production }

    /// "Development build 0.1.0-dev.12 · 1a2b3c4". Never called a release.
    public var label: String {
        let base = switch channel {
        case .production: "Formola \(version)"
        case .development: "Development build \(version)"
        case .staging: "Staging build \(version)"
        case .debug: "Local debug build"
        }
        return commit.map { "\(base) · \(String($0.prefix(7)))" } ?? base
    }
}

private struct BuildKey: EnvironmentKey {
    static let defaultValue = BuildInfo(channel: .production, version: "", commit: nil)
}

extension EnvironmentValues {
    var build: BuildInfo {
        get { self[BuildKey.self] }
        set { self[BuildKey.self] = newValue }
    }
}

/// Every Formola window. The executable supplies the trusted installation.
public struct FormolaScenes: Scene {
    let app: AppModel
    let build: BuildInfo
    @State private var ui = ListUI()
    @State private var issueUI = ListUI()
    @State private var syncUI = SyncUI()

    @MainActor public init(app: AppModel, delegate: Delegate, build: BuildInfo) {
        self.app = app
        self.build = build
        delegate.app = app
        Typeface.register()
    }

    public var body: some Scene {
        Window("Formola", id: WindowID.list) {
            RootView(app: app, ui: ui).environment(\.build, build).environment(syncUI)
        }
        .windowStyle(.hiddenTitleBar)
        .handlesExternalEvents(matching: ["invite"])
        .defaultSize(width: WindowSize.list.width, height: WindowSize.list.height)
        .windowResizability(.contentMinSize)
        .commands { FormolaCommands(app: app, ui: ui, syncUI: syncUI) }

        Window("Issue", id: WindowID.issue) {
            Themed(app: app) { IssueWindow(app: app, ui: issueUI) }.environment(\.build, build)
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: WindowSize.issue.width, height: WindowSize.issue.height)
        .windowResizability(.contentMinSize)

        WindowGroup("Issue", id: WindowID.single, for: String.self) { $issue in
            Themed(app: app) { SingleIssueWindow(app: app, issue: issue) }.environment(\.build, build)
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: WindowSize.single.width, height: WindowSize.single.height)
        .windowResizability(.contentMinSize)

        Window("Trash", id: WindowID.trash) {
            Themed(app: app) { TrashWindow(app: app) }
        }
        .defaultSize(width: WindowSize.trash.width, height: WindowSize.trash.height)
        .windowResizability(.contentMinSize)

        Window("Sync", id: WindowID.sync) {
            Themed(app: app, titled: true) { SyncWindow(app: app, ui: syncUI) }.environment(\.build, build)
        }
        .defaultSize(width: WindowSize.sync.width, height: WindowSize.sync.height)
        .windowResizability(.contentMinSize)

        Window("Join a workspace", id: WindowID.join) {
            Themed(app: app, titled: true) { JoinWindow(app: app) }.environment(\.build, build).environment(syncUI)
        }
        .defaultSize(width: WindowSize.join.width, height: WindowSize.join.height)
        .windowResizability(.contentMinSize)

        Settings {
            Themed(app: app) { SettingsView(app: app) }.environment(\.build, build).environment(syncUI)
        }
    }
}

/// Applies device appearance and native window chrome to any window's content.
struct Themed<Content: View>: View {
    let app: AppModel
    /// Windows that are about one thing say so in their title bar.
    var titled = false
    @ViewBuilder let content: () -> Content
    @Environment(\.accessibilityReduceMotion) private var systemReduce

    var body: some View {
        content()
            .environment(\.look, Look(compact: app.appearance.compact, systemFace: app.appearance.systemFace,
                                      reduceMotion: systemReduce || app.appearance.reduceMotion))
            .preferredColorScheme(app.appearance.values.scheme == .dark ? .dark : nil)
            .tint(Palette.ink)
            .background(WindowChrome(titled: titled))
    }
}

struct RootView: View {
    let app: AppModel
    let ui: ListUI
    @Environment(SyncUI.self) private var syncUI: SyncUI?
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Themed(app: app) {
            content
                .workspaceFrame(WindowSize.list, minimumHeight: 480)
                .background(Palette.floor)
        }
        .handlesExternalEvents(preferring: ["invite"], allowing: ["invite"])
        .onOpenURL { url in
            guard syncUI?.receive(url) == true, app.phase != .starting else { return }
            openWindow(id: WindowID.join)
        }
        .task {
            if app.phase == .starting { await app.start() }
            QuickCapture.shared.update(app)
            if syncUI?.incoming != nil { openWindow(id: WindowID.join) }
        }
    }

    @ViewBuilder private var content: some View {
        switch app.phase {
        case .starting:
            Quiet(text: "Opening issues")
        case .opening(let name):
            Quiet(text: "Opening \(name)")
        case .firstRun:
            GeometryReader { area in
                ScrollView {
                    FirstRunView(app: app) { openWindow(id: WindowID.join) }
                        .frame(minHeight: area.size.height)
                }
            }
        case .open:
            if let workspace = app.workspace { ListWindow(app: app, workspace: workspace, ui: ui) }
        case .failed(let message):
            VStack(spacing: 14) {
                Text(message).multilineTextAlignment(.center).foregroundStyle(Palette.ink2)
                Button("Try again") { Task { await app.start() } }.buttonStyle(Primary())
            }
            .padding(32)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

struct Quiet: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink3)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityAddTraits(.updatesFrequently)
    }
}

/// Entry points for local work and explicitly selected copies.
struct FirstRunView: View {
    let app: AppModel
    @Environment(\.look) private var look
    @Environment(\.build) private var build
    let openJoin: @MainActor () -> Void
    @State private var name = ""
    @State private var signIn: SyncRun?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            Spacer(minLength: 40)
            FMark(size: 44)
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Start a workspace").font(look.ui(22, .semibold)).foregroundStyle(Palette.ink)
                Text("Your issues stay on this Mac. No account needed.").font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink2)
                if build.channel == .staging {
                    Text("Staging · Use test workspaces only.").font(look.ui(TypeSize.label)).foregroundStyle(Palette.progress)
                }
            }
            VStack(alignment: .leading, spacing: Gap.control) {
                Text("Workspace name").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                TextField("", text: $name, prompt: Text("Core").foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(look.ui(14))
                    .padding(.horizontal, 12)
                    .frame(height: 36)
                    .slab(Palette.floor, radius: 9)
                    .focused($focused)
                    .onSubmit(create)
                    .accessibilityLabel("Workspace name")
                Button(action: create) { Text("New workspace").frame(maxWidth: .infinity) }
                    .buttonStyle(Primary())
                    .disabled(app.busy || name.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if let notice = app.notice {
                Text(notice).font(look.ui(TypeSize.label)).foregroundStyle(Palette.signal).accessibilityAddTraits(.updatesFrequently)
            }
            Divider().overlay(Palette.line2)
            Button { Task { await app.openSample() } } label: {
                VStack(alignment: .leading, spacing: 3) {
                    Text("Start with a sample workspace").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                    Text("8 sample issues to try things on. Delete them any time.").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(app.busy)
            // Same quiet two-line option as the sample; the native menu picks the file kind.
            Menu {
                Button("Formola export…") { chooseCopy(archive: false) }
                Button("Formola archive…") { chooseCopy(archive: true) }
            } label: {
                VStack(alignment: .leading, spacing: 3) {
                    Text("Open a copy").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                    Text("An export or archive becomes a new workspace here. The file stays unchanged.")
                        .font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .accessibilityLabel("Open a copy")
            .accessibilityHint("Choose a Formola export or archive. It opens as a new workspace and the file stays unchanged.")
            .disabled(app.busy)
            if app.busy { ProgressView("Opening workspace").controlSize(.small) }
            if app.canSync {
                if app.account.server != nil, app.account.signedIn == nil || signIn != nil {
                    Button("Sign in to find your workspaces") { signIn = app.account.signIn() }
                        .buttonStyle(Secondary())
                        .sheet(item: $signIn) { run in
                            RunView(run: run, name: "") {
                                app.account.dismiss(run)
                                signIn = nil
                                if run.outcome == .done { openJoin() }
                            }
                            .frame(width: 420, height: 400).background(Palette.panel)
                            .interactiveDismissDisabled()
                        }
                }
                Button { openJoin() } label: {
                    Text(app.account.signedIn == nil ? "Join or recover a workspace" : "Your workspaces and invitations").underline()
                        .font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink2)
                }
                .buttonStyle(.plain)
            }
            ForEach(app.registrations, id: \.workspace) { registration in
                Button("Open \(registration.name)") { Task { await app.open(registration) } }
                    .buttonStyle(.plain).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink2)
            }
            Spacer(minLength: 24)
        }
        .padding(.horizontal, 28)
        .disabled(app.busy)
        .onAppear { focused = true }
    }

    private func chooseCopy(archive: Bool) {
        guard let url = CopyPanel.choose(archive: archive) else { return }
        Task { await app.importCopy(from: url, archive: archive) }
    }

    private func create() {
        guard !name.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        Task { await app.create(name: name) }
    }
}

/// High-contrast primary action. One per window.
struct Primary: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.look) private var look

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(look.ui(TypeSize.control, .medium)).lineLimit(1)
            .foregroundStyle(Palette.floor)
            .padding(.horizontal, 14)
            .frame(height: 32)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Palette.ink.opacity(configuration.isPressed ? 0.85 : 1)))
            .opacity(enabled ? 1 : 0.4)
            .animation(look.fade(FadeMs.focus), value: configuration.isPressed)
    }
}

/// Quiet bordered action.
struct Secondary: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.look) private var look
    var danger = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(look.ui(TypeSize.control, .medium)).lineLimit(1)
            .foregroundStyle(danger ? Palette.signal : Palette.ink)
            .padding(.horizontal, 12)
            .frame(height: 30)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(configuration.isPressed ? Palette.raised : Palette.panel))
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Palette.line3, lineWidth: 1))
            .opacity(enabled ? 1 : 0.4)
            .animation(look.fade(FadeMs.focus), value: configuration.isPressed)
    }
}

/// Borderless title bar with native traffic lights and drag regions.
struct WindowChrome: NSViewRepresentable {
    var titled = false

    func makeNSView(context: Context) -> ChromeView {
        let view = ChromeView()
        view.titled = titled
        return view
    }

    func updateNSView(_ view: ChromeView, context: Context) { view.configure() }
}

final class ChromeView: NSView {
    var titled = false

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        configure()
    }

    func configure() {
        guard let window else { return }
        window.backgroundColor = NSColor(Palette.floor)
        window.titlebarAppearsTransparent = true
        window.titleVisibility = titled ? .visible : .hidden
    }
}

/// Commits drafts before quitting. The executable installs it as the app delegate.
@MainActor
public final class Delegate: NSObject, NSApplicationDelegate {
    public var app: AppModel?
    /// Tests answer in place of a person.
    var ask: @MainActor (NSAlert) -> NSApplication.ModalResponse = { $0.runModal() }
    private let network = NWPathMonitor()
    private var online = true

    public func applicationDidFinishLaunching(_ notification: Notification) {
        network.pathUpdateHandler = { path in
            let online = path.status == .satisfied
            Task { @MainActor [weak self] in self?.connected(online) }
        }
        network.start(queue: DispatchQueue(label: "la.formo.network"))
    }

    /// Edits that waited for a connection go out when it returns. Nothing polls.
    private func connected(_ online: Bool) {
        if online, !self.online { app?.workspace?.sync.reconnected() }
        self.online = online
    }

    public func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let app else { return .terminateNow }
        // Whatever someone is typing ends as if they had left its field.
        for window in sender.windows { window.makeFirstResponder(nil) }
        Task {
            let leaves = await mayQuit(app)
            if leaves { await app.finish() }
            sender.reply(toApplicationShouldTerminate: leaves)
        }
        return .terminateLater
    }

    /// Formola keeps every letter by itself, so quitting asks nothing. Only when it can't keep
    /// some of them does their writer decide.
    func mayQuit(_ app: AppModel) async -> Bool {
        guard let loose = await app.looseEnd() else { return true }
        NSApp.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.alertStyle = .critical
        alert.messageText = "Quit and lose what you typed in \(loose.key)?"
        let why = if case .failed(let words) = loose.saveState { words + " " } else { "" }
        alert.informativeText = why + "Only its window has the text, so copy it somewhere else first."
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Quit Anyway").hasDestructiveAction = true
        return ask(alert) == .alertSecondButtonReturn
    }

    public func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    public func applicationWillTerminate(_ notification: Notification) {
        QuickCapture.shared.unregister()
    }

    public func applicationDidBecomeActive(_ notification: Notification) {
        app?.workspace?.signal()
        app?.workspace?.sync.focused()
        if let account = app?.account { Task { await account.look() } }
    }
}

/// Picks an export or archive to open as a new workspace. The file is only read.
@MainActor
enum CopyPanel {
    static func choose(archive: Bool) -> URL? {
        let panel = NSOpenPanel()
        panel.title = archive ? "Open a copy of a Formola archive" : "Open a copy of a Formola export"
        panel.message = "This creates a separate local workspace. The original file stays unchanged."
        panel.prompt = "Open Copy"
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.resolvesAliases = false
        guard panel.runModal() == .OK else { return nil }
        return panel.url
    }

    /// From an open workspace: closes it (drafts kept) and opens the copy, or comes back.
    static func open(_ app: AppModel, archive: Bool) {
        guard let url = choose(archive: archive) else { return }
        Task { await app.openCopy(from: url, archive: archive) }
    }
}
