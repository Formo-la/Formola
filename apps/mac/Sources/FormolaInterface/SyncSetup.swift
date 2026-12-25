import FormolaModel
import FormolaProcess
import SwiftUI

/// Asks where the encrypted copy is kept, on Formola's server or one's own, and says who sees
/// what there. No issue leaves this Mac before someone answered and saved the key.
struct SetUpPage: View {
    enum Place { case formola, own }

    let app: AppModel
    let name: String
    /// Kept by the window, so signing in or a try that failed comes back to the same answer.
    @Binding var chosen: Place?
    /// What this page started with. Signing in somewhere else doesn't change it any more.
    @State private var preset: Place?
    /// Nil on the window's first page, which closes it instead.
    let back: (() -> Void)?
    let turnOn: (SyncServer) -> Void
    @State private var server = ServerDraft()
    /// Formola's server said what this account has there and whether there is room, or couldn't.
    @State private var asked = false
    @State private var device: String?
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissWindow) private var dismissWindow
    @Environment(\.look) private var look

    private var account: AccountModel { app.account }
    /// The server someone used here before.
    private var remembered: String? { app.introduction.values.server }

    /// Why Formola's server is no answer now, if so.
    private var closed: String? {
        if account.server == nil { return "This build isn't connected to it." }
        if account.hasRoom { return nil }
        return account.ownsItsShare ? "Your account already has the two workspaces it can have there. Turn sync off in one of them first."
            : "It has no room for more workspaces right now."
    }

    private var usual: Place { account.signedIn == nil && remembered != nil ? .own : .formola }
    private var usesOwn: Bool { closed != nil || (chosen ?? preset ?? usual) == .own }

    /// The account is made on the way, so nobody has to look for it first.
    private var formola: String {
        guard let identity = account.signedIn else { return "Sign in with GitHub. The first time, that creates your account." }
        return identity.login.map { "Signed in as @\($0)." } ?? "You're signed in with GitHub."
    }

    /// The one they mean may be on another Mac. Its name is encrypted, so nobody can say which.
    private var others: String? {
        guard let count = app.elsewhere else {
            return account.signedIn == nil ? nil : account.problem.map { "Formola couldn't read which workspaces your account has. " + SyncWords.failure($0) }
        }
        guard count > 0 else { return nil }
        return (count == 1 ? "Your account has a workspace that isn't on this Mac yet. If you meant that one, add it here."
            : "Your account has \(count) workspaces that aren't on this Mac yet. If you meant one of them, add it here.")
            + (account.hasRoom ? " Turning on sync makes \(name) another one." : "")
    }

    private var next: String {
        if usesOwn, server.origin == nil { return "Check address" }
        return usesOwn || account.signedIn != nil ? "Turn on sync…" : "Sign in to sync"
    }

    var body: some View {
        FlowPage(title: "Use \(name) on more than one device",
                 detail: "Sync is optional. Formola works fully on this Mac without it. When it's on, issues are encrypted on this Mac before they leave. None leave before you've saved your recovery key.") {
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Where should the encrypted copy be kept?").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                ChoiceRow(title: "Formola's server", detail: closed ?? formola, on: !usesOwn, enabled: closed == nil) { chosen = .formola }
                ChoiceRow(title: "Your own server", detail: "A computer that runs formola-self-host. No account needed.",
                          on: usesOwn) { chosen = .own }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Where the encrypted copy is kept")
            if !usesOwn || closed != nil, let others {
                VStack(alignment: .leading, spacing: Gap.control) {
                    Note(text: others)
                    if app.elsewhere != nil {
                        Button("Add it to this Mac…") { openWindow(id: WindowID.join) }.buttonStyle(Secondary())
                    }
                }
            }
            if usesOwn { ServerField(app: app, draft: server, first: remembered == nil, submit: go) }
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Name of this Mac").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                DeviceNameField(app: app, typed: $device, submit: go)
                Note(text: "Others see it, the server doesn't. It can't change once sync is on.", color: Palette.ink3)
            }
            Note(text: "The server sees your network address, which devices connect and manage access, and the sizes and times of transfers.")
            DisclosureGroup("What the server can see") {
                HStack(alignment: .top, spacing: Gap.panel) {
                    Facts(title: "THE SERVER SEES", icon: "eye", facts:
                        ["That a workspace exists"] + (usesOwn ? [] : ["Your GitHub account"])
                        + ["Your network address", "Sizes and times of changes", "Which devices connect, join and leave",
                           "Which one adds and removes them"])
                    Facts(title: "ENCRYPTED ON THIS MAC", icon: "lock", facts:
                        ["Titles and descriptions", "Comments and labels", "Names, people, branches"])
                }
                if !usesOwn {
                    Note(text: "Formola's server links your GitHub account to workspace and device numbers while connected, keeps sign-ins up to 30 days and holds encrypted data until replaced or removed.")
                }
            }.font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
            Note(text: "Every device you add gets a full copy, including Trash. Moving \(name) to another server later means turning sync on again there.")
            PreviewNote()
        } actions: {
            Button(back == nil ? "Not now" : "Back") {
                if let back { back() } else { dismissWindow(id: WindowID.sync) }
            }
            .buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button(next, action: go).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                .disabled(usesOwn ? server.origin == nil && !server.canCheck : !asked && account.signedIn != nil)
        }
        .onAppear {
            preset = usual
            if server.isEmpty { server.address = remembered ?? "" }
        }
        .onChange(of: server.address) {
            // Whoever writes an address means a server of their own.
            if usesOwn { chosen = .own }
            // An emptied one isn't offered again.
            if server.isEmpty, remembered != nil { app.introduction.update { $0.server = nil } }
        }
        // Whether there is room at all comes before anyone signs in for it.
        .task {
            if account.server != nil { await account.refresh() }
            asked = true
        }
    }

    private func go() {
        if usesOwn, server.origin == nil {
            Task { await server.check(app) }
            return
        }
        if let device { app.setDeviceName(device) }
        chosen = usesOwn ? .own : .formola
        if let place = usesOwn ? server.origin.map({ account.server(at: $0) }) : account.server { turnOn(place) }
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

/// An address someone typed, and what this Mac found there.
@MainActor @Observable
final class ServerDraft {
    var address = "" { didSet { if address != oldValue { origin = nil; problem = nil } } }
    private(set) var origin: String?
    private(set) var problem: SyncFailure?
    private(set) var checking = false

    var news: String? { problem.map(SyncWords.failure) }
    var isEmpty: Bool { address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    var canCheck: Bool { !checking && !isEmpty }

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
