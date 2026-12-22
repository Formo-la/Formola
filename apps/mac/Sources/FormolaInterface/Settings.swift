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
            PrivacyPane(app: app).tabItem { Label("Privacy", systemImage: "hand.raised") }
            AccountPane(app: app).tabItem { Label("Account", systemImage: "person.crop.circle") }
        }
        .frame(width: 520)
        .padding(.vertical, 8)
    }
}

struct Unavailable: View {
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
            PaneSection("Appearance") {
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
            PaneSection("Sound") {
                Toggle("Play a sound when an issue is done", isOn: $doneSound)
                Text(Feedback.systemInterfaceSounds
                     ? "One short sound, only for Done. Nothing else in Formola makes a sound."
                     : "Off while macOS interface sound effects are off, in Sound settings.")
                    .foregroundStyle(Palette.ink3)
            }
            PaneSection("This build") {
                Text(build.label)
                if build.isDevelopment {
                    Text("Unsigned and not notarized. Development builds keep their data in their own folder, separate from a release.")
                        .foregroundStyle(Palette.ink3)
                }
            }
            PaneSection("Quick capture") {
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
                PaneSection("Workspace") {
                    LabeledContent("Name") {
                        TextField("", text: $name).textFieldStyle(.roundedBorder).frame(width: 200)
                            .onSubmit { Task { await workspace.rename(name) } }
                            .accessibilityLabel("Workspace name")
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
                PaneSection("Labels") {
                    if workspace.labels.isEmpty {
                        Text("Labels you add to issues show here.").foregroundStyle(Palette.ink3)
                    }
                    ForEach(workspace.labels, id: \.self) { label in
                        LabeledContent {
                            Picker("Color of \(label)", selection: Binding(
                                get: { workspace.tone(of: label) },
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
                PaneSection("Your data") {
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
            PaneSection("Powers", footer: "Powers are optional. Turning one off never changes your issues.") {
                Unavailable(title: "GitHub", reason: "Link pull requests to issues. Connecting GitHub isn't available in this build yet.")
                Unavailable(title: "Agents", reason: "Send an agent to an issue. Agents aren't available in this build yet.")
            }
        }
    }
}
