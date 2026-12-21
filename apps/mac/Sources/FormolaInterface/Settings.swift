import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI
import UniformTypeIdentifiers

/// Settings offers only what works on this Mac in this build. Powers stay visible and
/// off, with the reason, so they remain discoverable.
struct SettingsView: View {
    let app: AppModel

    var body: some View {
        TabView {
            AppearancePane(app: app).tabItem { Label("General", systemImage: "gearshape") }
            WorkspacePane(app: app).tabItem { Label("Workspace", systemImage: "square.stack") }
            PowersPane(app: app).tabItem { Label("Powers", systemImage: "bolt") }
            AccountPane(app: app).tabItem { Label("Account", systemImage: "person.crop.circle") }
        }
        .frame(width: 480)
        .padding(.vertical, 8)
    }
}

/// A settings page in the canvas style: quiet headings over flat panels.
private struct Pane<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) { content() }
                .padding(20)
        }
        .frame(minHeight: 320)
        .background(Palette.floor)
    }
}

private struct Section<Content: View>: View {
    @Environment(\.look) private var look
    let title: String
    var footer: String?
    @ViewBuilder let content: () -> Content

    init(_ title: String, footer: String? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.title = title
        self.footer = footer
        self.content = content
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            Text(title.uppercased()).font(look.ui(TypeSize.caption, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
                .accessibilityAddTraits(.isHeader)
            VStack(alignment: .leading, spacing: Gap.section) { content() }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .slab(Palette.panel, radius: 12)
            if let footer { Text(footer).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3) }
        }
        .font(look.ui(TypeSize.control))
        .foregroundStyle(Palette.ink)
    }
}

private struct Unavailable: View {
    @Environment(\.look) private var look
    let title: String
    let reason: String
    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
                Text(reason).font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
            }
            Spacer()
            Text("Off").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
        }
        .accessibilityElement(children: .combine)
    }
}

struct AppearancePane: View {
    let app: AppModel
    @Environment(\.build) private var build
    @AppStorage(Feedback.soundKey) private var doneSound = true
    private var appearance: AppearanceModel { app.appearance }

    var body: some View {
        Pane {
            Section("Appearance") {
                Picker("Density", selection: Binding(get: { appearance.values.density ?? .standard },
                                                     set: { value in appearance.update { $0.density = value } })) {
                    Text("Default").tag(Appearance.Density.standard)
                    Text("Compact").tag(Appearance.Density.compact)
                }
                Toggle("Reduce motion", isOn: Binding(get: { appearance.values.motion == .reduce },
                                                      set: { on in appearance.update { $0.motion = on ? .reduce : .system } }))
                Picker("Typeface", selection: Binding(get: { appearance.values.face ?? .standard },
                                                      set: { value in appearance.update { $0.face = value } })) {
                    Text("Formola").tag(Appearance.Face.standard)
                    Text("System").tag(Appearance.Face.system)
                }
                Picker("Colors", selection: Binding(get: { appearance.values.scheme ?? .system },
                                                    set: { value in appearance.update { $0.scheme = value } })) {
                    Text("Follow macOS").tag(Appearance.Scheme.system)
                    Text("Always dark").tag(Appearance.Scheme.dark)
                }
                if let problem = appearance.problem { Text(problem).foregroundStyle(Palette.progress) }
                Button("Reset appearance") { appearance.reset() }.buttonStyle(Secondary())
            }
            Section("Sound") {
                Toggle("Play a sound when an issue is done", isOn: $doneSound)
                Text(Feedback.systemInterfaceSounds
                     ? "One short sound, only for Done. Nothing else in Formola makes a sound."
                     : "Off while macOS interface sound effects are off, in Sound settings.")
                    .foregroundStyle(Palette.ink3)
            }
            Section("This build") {
                Text(build.label)
                if build.isDevelopment {
                    Text("Unsigned and not notarized. Development builds keep their data in their own folder, separate from a release.")
                        .foregroundStyle(Palette.ink3)
                }
            }
            Section("Quick capture") {
                Toggle("Open capture from any app", isOn: Binding(
                    get: { app.general.quickCapture },
                    set: { on in
                        app.general.update { $0.quickCapture = on }
                        QuickCapture.shared.update(app)
                    }))
                LabeledContent("Shortcut") { ShortcutRecorder(app: app) }
                if let problem = app.shortcuts.problem { Text(problem).foregroundStyle(Palette.progress) }
                switch QuickCapture.shared.state {
                case .taken:
                    Text("\(QuickCapture.shared.shortcut.title) is used by another app, so Quick capture is off. That app's shortcut was left as it is. Choose another above.")
                        .foregroundStyle(Palette.progress)
                case .on:
                    Text("Works while Formola is open, even with no windows. New issues go to the open workspace.")
                        .foregroundStyle(Palette.ink3)
                case .off:
                    Text("Off. Formola registers nothing until you turn this on.").foregroundStyle(Palette.ink3)
                }
                if let problem = app.general.problem { Text(problem).foregroundStyle(Palette.progress) }
            }
        }
    }
}

struct WorkspacePane: View {
    let app: AppModel
    @State private var name = ""
    @State private var message: String?

    var body: some View {
        Pane {
            if let workspace = app.workspace {
                Section("Workspace") {
                    LabeledContent("Name") {
                        TextField("", text: $name).textFieldStyle(.roundedBorder).frame(width: 200)
                            .onSubmit { Task { await workspace.rename(name) } }
                    }
                        .disabled(workspace.settings?.owner != true)
                    LabeledContent("Issue keys") { Text("\(workspace.prefix)-1, \(workspace.prefix)-2, …") }
                    LabeledContent("Saved") { Text(Words.savedHere) }
                    Toggle("Cycles", isOn: Binding(get: { workspace.settings?.cycles.enabled == true },
                                                   set: { on in Task { await workspace.setCycles(on) } }))
                        .disabled(workspace.settings?.owner != true)
                    if let cycles = workspace.settings?.cycles, cycles.enabled {
                        DatePicker("First cycle starts", selection: Binding(
                            get: { cycles.anchor.flatMap(Words.civil) ?? Date() },
                            set: { date in Task { await workspace.setCycles(true, anchor: Words.iso(date)) } }),
                                   displayedComponents: .date)
                            .disabled(workspace.settings?.owner != true)
                        Picker("Each cycle", selection: Binding(
                            get: { cycles.length },
                            set: { length in Task { await workspace.setCycles(true, length: length) } })) {
                            ForEach([7, 14, 21, 28], id: \.self) { days in Text("\(days / 7) week\(days == 7 ? "" : "s")").tag(days) }
                            if ![7, 14, 21, 28].contains(cycles.length) { Text("\(cycles.length) days").tag(cycles.length) }
                        }
                        .disabled(workspace.settings?.owner != true)
                        if let current = workspace.currentCycle {
                            Text("Now: " + Words.cycle(current)).foregroundStyle(Palette.ink3)
                        }
                    } else {
                        Text("Plan in recurring cycles. The list shows the current one.").foregroundStyle(Palette.ink3)
                    }
                }
                Section("Labels") {
                    if workspace.labels.isEmpty {
                        Text("Labels you add to issues show here.").foregroundStyle(Palette.ink3)
                    }
                    ForEach(workspace.labels, id: \.self) { label in
                        LabeledContent {
                            Picker("", selection: Binding(get: { workspace.tone(of: label) },
                                                          set: { tone in Task { await workspace.setTone(tone, for: label) } })) {
                                ForEach(Words.tones, id: \.self) { tone in
                                    Label { Text(Words.tone(tone)) } icon: { Image(nsImage: LabelSwatch.image(tone)) }.tag(tone)
                                }
                            }
                            .labelsHidden().fixedSize()
                        } label: {
                            HStack(spacing: Gap.control) {
                                LabelDot(tone: workspace.tone(of: label))
                                Text(label)
                            }
                        }
                        .disabled(workspace.settings?.owner != true)
                    }
                    if workspace.settings?.owner != true, !workspace.labels.isEmpty {
                        Text(Words.labelColorOwnerOnly).foregroundStyle(Palette.ink3)
                    }
                }
                Section("Your data") {
                    Button("Export a copy…") { export() }.buttonStyle(Secondary())
                    Text("The copy is plain text. Anyone with the file can read your issues.").foregroundStyle(Palette.ink2)
                    if let message { Text(message).foregroundStyle(Palette.ink2) }
                }
                .onAppear { name = workspace.settings?.name ?? workspace.name }
            } else {
                Text("Open a workspace to see its settings.").foregroundStyle(Palette.ink3)
            }
        }
    }

    private func export() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "\(app.workspace?.name ?? "Workspace").formola"
        panel.canCreateDirectories = true
        guard panel.runModal() == .OK, let url = panel.url else { return }
        Task { message = await app.export(to: url) }
    }
}

struct PowersPane: View {
    let app: AppModel

    var body: some View {
        Pane {
            Section("Powers", footer: "Powers are optional. Turning one off never changes your issues.") {
                Unavailable(title: "GitHub", reason: "Link pull requests to issues. Connecting GitHub isn't available in this build yet.")
                Unavailable(title: "Agents", reason: "Send an agent to an issue. Agents aren't available in this build yet.")
            }
        }
    }
}

struct AccountPane: View {
    let app: AppModel

    var body: some View {
        Pane {
            if let workspace = app.workspace {
                Section("People in \(workspace.name)") {
                    ForEach(workspace.people) { person in
                        HStack(spacing: Gap.panel) {
                            Avatar(person: person, size: 22)
                            Text(person.name)
                            if person.me { Text("You").foregroundStyle(Palette.ink3) }
                        }
                    }
                    Unavailable(title: "Add a person", reason: "Inviting people needs sync, which isn't available in this build yet.")
                }
                Section("Sync") {
                    Unavailable(title: "Sync", reason: "Issues are saved on this Mac. Sync between devices isn't available in this build yet.")
                }
            }
        }
    }
}

/// Deleted issues, restorable until they are purged.
struct TrashWindow: View {
    let app: AppModel
    @Environment(\.look) private var look
    @State private var rows: [IssueRow] = []
    @State private var problem: String?
    @State private var loading = true

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Trash").font(look.ui(TypeSize.body, .semibold)).foregroundStyle(Palette.ink)
                .padding(.horizontal, 18).padding(.vertical, 14)
                .accessibilityAddTraits(.isHeader)
            if let problem { Text(problem).foregroundStyle(Palette.signal).padding(.horizontal, 18) }
            if !loading, rows.isEmpty, problem == nil {
                Quiet(text: "Trash is empty.")
            } else {
                ScrollView {
                    VStack(spacing: 1) {
                        ForEach(rows) { row in
                            HStack(spacing: Gap.row) {
                                StatusMark(status: row.state)
                                VStack(alignment: .leading, spacing: 2) {
                                    HStack(spacing: 7) {
                                        Text(row.key).font(look.mono(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                                        Text(row.title).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink).lineLimit(1)
                                    }
                                    Text(Self.recovery(row.recovery)).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                                }
                                Spacer()
                                Button("Restore") { Task { await restore(row) } }.buttonStyle(Secondary())
                                    .disabled(app.workspace?.canWrite != true || row.recovery?.restorable == false)
                            }
                            .padding(.horizontal, 10)
                            .frame(minHeight: 44)
                            .accessibilityElement(children: .combine)
                        }
                    }
                    .padding(.horizontal, 8)
                }
            }
            if app.workspace?.trashPartial == true {
                Text("Showing the most recent 1,000 deleted issues.").font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 14)
            }
            Text("Restoring brings back the issue with its sub-issues and discussion. Issues in Trash can be removed for good after the date shown.")
                .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3).padding(14)
        }
        .workspaceFrame(WindowSize.trash, minimumHeight: 360)
        .background(Palette.floor)
        .task(id: app.workspace?.viewSequence) { await load() }
    }

    /// The earliest purge time is a lower bound, so it is never stated as a deadline.
    static func recovery(_ recovery: Recovery?) -> String {
        guard let recovery else { return "" }
        var parts: [String] = []
        if let deleted = recovery.deleted { parts.append("Deleted \(deleted.formatted(.dateTime.month(.abbreviated).day()))") }
        if !recovery.restorable { parts.append("Needs review before it can be restored") }
        else if recovery.retentionPending || recovery.eligible == nil { parts.append("How long it's kept is not known yet") }
        else if let eligible = recovery.eligible {
            parts.append("Kept at least until \(eligible.formatted(.dateTime.month(.abbreviated).day()))")
        }
        return parts.joined(separator: ". ")
    }

    private func load() async {
        guard let workspace = app.workspace else { return }
        do {
            rows = try await workspace.trash()
            problem = nil
        } catch {
            problem = Words.failure(error)
        }
        loading = false
    }

    private func restore(_ row: IssueRow) async {
        guard let workspace = app.workspace else { return }
        if await workspace.restore(row) { await load() }
    }
}
