import FormolaModel
import FormolaProcess
import SwiftUI

/// Who would see what, before anyone chooses a server.
struct BeforeSyncPage: View {
    let app: AppModel
    let name: String
    let next: () -> Void
    let hosted: () -> Void
    @Environment(\.dismissWindow) private var dismissWindow

    private var available: Bool {
        app.account.server != nil && !app.account.ownsItsShare && app.account.facts?.available != false
    }

    var body: some View {
        FlowPage(title: "Use \(name) on more than one device",
                 detail: "Sync is optional. Formola works fully on this Mac without it. When it's on, issues are encrypted on this Mac before they leave.") {
            if available {
                Note(text: "Formola Sync uses your GitHub sign-in. Other members will see this Mac as \(app.deviceName). Signing in alone won’t share your work.")
            } else {
                Note(text: app.account.server == nil ? "Hosted sync isn’t available in this build. You can connect your own server." : "There’s no room for another hosted workspace right now.")
            }
            Note(text: "The server sees your network address, which devices connect and manage access, and the sizes and times of transfers.")
            DisclosureGroup("What the service can see") {
                HStack(alignment: .top, spacing: Gap.panel) {
                    Facts(title: "THE SERVER SEES", icon: "eye", facts:
                        ["That a workspace exists"] + (available ? ["Your GitHub account on Formola Sync"] : [])
                        + ["Your network address", "Sizes and times of changes", "Which devices connect, join and leave",
                           "Which one adds and removes them"])
                    Facts(title: "ENCRYPTED ON THIS MAC", icon: "lock", facts:
                        ["Titles and descriptions", "Comments and labels", "Names, people, branches"])
                }
                if available {
                    Note(text: "The service links your GitHub account to workspace and device numbers while connected, keeps sign-ins up to 30 days and holds encrypted data until replaced or removed.")
                }
            }.foregroundStyle(Palette.ink)
            Note(text: "Every device you add gets a full copy, including Trash. Offline edits sync when you reconnect.")
            PreviewNote()
        } actions: {
            Button("Not now") { dismissWindow(id: WindowID.sync) }.buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            if available {
                Button("Other options…", action: next).buttonStyle(Secondary())
                Button(app.account.signedIn == nil ? "Sign in and sync…" : "Turn on sync…", action: hosted)
                    .buttonStyle(Primary()).keyboardShortcut(.defaultAction)
            } else {
                Button("Use your own server…", action: next).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
            }
        }
        .task { if app.account.server != nil { await app.account.refresh() } }
    }
}

private struct Facts: View {
    let title: String
    let icon: String
    let facts: [String]
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(title).font(look.ui(TypeSize.key, .medium)).tracking(0.5).foregroundStyle(Palette.ink3)
                .accessibilityAddTraits(.isHeader)
            ForEach(facts, id: \.self) { fact in
                HStack(alignment: .firstTextBaseline, spacing: 7) {
                    Image(systemName: icon).font(.system(size: 9.5)).foregroundStyle(Palette.ink3).accessibilityHidden(true)
                    Text(fact).font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(13)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .slab(Palette.panel, radius: 10)
    }
}

/// Said wherever encryption is, until someone independent has looked at it.
struct PreviewNote: View {
    var body: some View {
        Note(text: "Sync preview · Use test workspaces only until the independent security review is complete.",
             color: Palette.progress)
    }
}

/// Where the encrypted copy is kept, confirmed before anything is sent there.
struct ServerPage: View {
    let app: AppModel
    let name: String
    let back: () -> Void
    let choose: (SyncServer) -> Void
    @State private var usesOwn = true
    @State private var device = ""
    @State private var server = ServerDraft()
    @Environment(\.look) private var look

    /// Why Formola's service takes no new workspace now, when it said so.
    private var full: String? {
        if app.account.ownsItsShare {
            return "Your account already has the two workspaces it can have there. Turn sync off in one, use your own server, or go on working on this Mac."
        }
        return app.account.facts?.available == false
            ? "It has no room for more workspaces right now. Use your own server, or go on working on this Mac." : nil
    }

    var body: some View {
        FlowPage(title: "Choose where encrypted sync data is kept",
                 detail: "Moving \(name) to another server later means turning sync on again there.") {
            VStack(spacing: Gap.inset) {
                ChoiceRow(title: "Formola's server",
                          detail: app.account.server == nil ? "Unavailable in this build."
                            : full ?? "Sign in with GitHub to connect your devices.",
                          on: !usesOwn, enabled: app.account.server != nil && full == nil) { usesOwn = false }
                ChoiceRow(title: "Your own server", detail: "A computer that runs formola-self-host. No account needed.",
                          on: usesOwn) { usesOwn = true }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Server")
            if usesOwn {
                ServerField(app: app, draft: server, first: app.introduction.values.server == nil, submit: go)
            } else {
                Note(text: "Signing in links your GitHub account number to workspace and device numbers. The service keeps that link while you're connected, sign-ins for up to 30 days, and the encrypted workspace until you replace or remove it.",
                     color: Palette.ink3)
            }
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Name of this Mac").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                Field(label: "Name of this Mac", text: $device, prompt: app.deviceName, submit: go)
                Note(text: "Other people and devices in \(name) see it. The server doesn't.", color: Palette.ink3)
            }
        } actions: {
            Button("Back", action: back).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button(isUnchecked ? "Check address" : "Continue", action: go).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                .disabled(isUnchecked && !server.canCheck)
        }
        .onAppear {
            device = app.deviceName
            if server.address.isEmpty { server.address = app.introduction.values.server ?? "" }
        }
        // Whether there is room at all comes before anyone signs in for it.
        .task { await app.account.refresh() }
    }

    private var isUnchecked: Bool { usesOwn && server.origin == nil }

    private func go() {
        if isUnchecked {
            Task { await server.check(app) }
            return
        }
        app.setDeviceName(device)
        if usesOwn { if let origin = server.origin { choose(app.account.server(at: origin)) } }
        else if let service = app.account.server { choose(service) }
    }
}

/// An address someone typed, and what this Mac found there.
@MainActor @Observable
final class ServerDraft {
    var address = "" { didSet { if address != oldValue { origin = nil; problem = nil } } }
    private(set) var origin: String?
    private(set) var problem: SyncFailure?
    private(set) var checking = false

    var news: String? { problem.map(SyncWords.failure) }
    var canCheck: Bool { !checking && !address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    /// Sends nothing about anyone. The address it settles on is the one that is used.
    func check(_ app: AppModel) async {
        guard canCheck else { return }
        checking = true
        problem = nil
        let asked = address
        let answer = await app.check(server: asked.trimmingCharacters(in: .whitespacesAndNewlines))
        checking = false
        guard address == asked else { return }
        switch answer {
        case .success(let found):
            address = found.origin
            origin = found.origin
            if !app.account.server(at: found.origin).isHosted { app.introduction.update { $0.server = found.origin } }
        case .failure(let failure): problem = failure
        }
    }
}

struct ServerField: View {
    let app: AppModel
    @Bindable var draft: ServerDraft
    var first = false
    /// What Return does. It is the same as the page's main button.
    let submit: () -> Void
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.inset) {
            Text("The server's address").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
            Field(label: "The server's address", text: $draft.address, prompt: "https://sync.example.com", mono: true,
                  first: first, submit: submit)
            if draft.checking { Working(text: "Checking the address") }
            if draft.origin != nil {
                HStack(spacing: Gap.inset) {
                    StatusMark(status: .done, size: 13)
                    Note(text: Self.found)
                }
                .accessibilityElement(children: .combine)
            }
            if let news = draft.news { Note(text: news, color: Palette.signal) }
        }
        .onChange(of: draft.origin) { if draft.origin != nil { announce(Self.found) } }
        .onChange(of: draft.news) { if let news = draft.news { announce(news) } }
    }

    private static let found = "Formola's sync runs here. This is the exact address this Mac will use."
}
