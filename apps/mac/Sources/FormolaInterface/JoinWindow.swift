import FormolaModel
import FormolaProcess
import SwiftUI

/// Brings a workspace onto this Mac: from someone's invitation, from another device of
/// one's own, or from the encrypted copy a recovery key opens.
struct JoinWindow: View {
    let app: AppModel
    @State private var signIn: SyncRun?
    /// What to go on with once someone is signed in.
    @State private var next: (@MainActor () -> Void)?
    /// What became of keeping an earlier copy, whose workspace closes on the way.
    @State private var leaving = Leaving.no
    @State private var problem: String?
    @State private var draft = JoinDraft()
    @State private var scanning = false
    @State private var copied: (request: DeviceRequest, hosted: Bool)?
    @State private var preparing: Task<Void, Never>?
    @State private var replacement: Bool?
    @State private var pending: PendingInvite?
    @State private var replacingInvite = false
    @Environment(SyncUI.self) private var ui: SyncUI?
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissWindow) private var dismissWindow

    private enum Leaving { case no, asking, working }

    private var service: String? {
        if case .hosted(_, let relay)? = app.account.server { return relay }
        return nil
    }

    var body: some View {
        content
            .workspaceFrame(WindowSize.join, minimumHeight: 420)
            .background(Palette.floor)
            .navigationTitle("Join a workspace")
            .task(id: app.account.signedIn?.id) {
                await app.account.load()
                if !Task.isCancelled, app.canSync { await resume() }
            }
            .onChange(of: ui?.incoming, initial: true) {
                guard let url = ui?.incoming else { return }
                ui?.incoming = nil
                guard idle, draft.trimmed.isEmpty else {
                    problem = "Finish this step, then open the other invitation again."
                    return
                }
                inspect(url)
            }
            .onChange(of: ui?.discover, initial: true) {
                guard let selected = ui?.discover else { return }
                ui?.discover = nil
                discover(selected)
            }
            .onChange(of: app.account.signedIn?.id) {
                copied = nil
                pending = nil
                if draft.facts?.hosted == nil, !draft.reading {
                    let text = draft.text
                    draft = JoinDraft()
                    draft.text = text
                }
            }
            .onDisappear {
                if let run = app.arrival { app.dismissArrival(run) }
                if let signIn { app.account.dismiss(signIn) }
                signIn = nil
                scanning = false
                draft = JoinDraft()
                preparing?.cancel()
                preparing = nil
                copied = nil
                replacement = nil
                pending = nil
                replacingInvite = false
                next = nil
                (leaving, problem) = (.no, nil)
            }
    }

    @ViewBuilder private var content: some View {
        if let signIn {
            RunView(run: signIn, name: "") {
                let worked = signIn.outcome == .done
                app.account.dismiss(signIn)
                self.signIn = nil
                if worked { next?() }
                next = nil
            }
        } else if let run = app.arrival {
            if case .failed(let failure)? = run.outcome, failure.reason == .present, let here = failure.workspace {
                alreadyHere(here, run)
            } else if needsSignIn(run) {
                signInFirst(run)
            } else {
                RunView(run: run, name: "this workspace", close: { close(run) },
                        again: { app.dismissArrival(run); if run.purpose == .recover { _ = app.recover() } })
            }
        } else if !app.canSync {
            FlowPage(title: "This build can't sync", detail: "Joining and recovering need a build that includes sync.") { EmptyView() } actions: { EmptyView() }
        } else if scanning {
            ScanPage(found: scanned) { scanning = false }
        } else if let facts = draft.facts, let hosted = facts.hosted, let origin = facts.origin {
            AcceptInvitation(app: app, draft: draft, hosted: hosted, origin: origin,
                             busy: preparing != nil, problem: problem, back: { draft = JoinDraft(); problem = nil }) {
                accept(draft.trimmed, origin: origin, hosted: hosted)
            }
            .confirmationDialog("Replace the invitation on this Mac?", isPresented: $replacingInvite) {
                Button("Replace invitation", role: .destructive) {
                    accept(draft.trimmed, origin: origin, hosted: hosted, replace: true)
                }
            } message: { Text("The earlier invitation will no longer open. If the owner already granted access, ask them to remove that device.") }
        } else {
            JoinPage(app: app, draft: draft, service: service, request: copied?.request, preparing: preparing != nil, problem: problem, useHosted: copied?.hosted ?? false,
                     prepare: prepare, authenticate: authenticate, join: join, scan: { scanning = true }, recover: { _ = app.recover() }) {
                WorkspaceDiscovery(app: app, pending: pending, busy: preparing != nil,
                                   login: { signIn = app.account.signIn() }, check: checkAccess, cancel: forget, discover: discover)
            }
            .confirmationDialog("Replace the request on this Mac?", isPresented: Binding(
                get: { replacement != nil }, set: { if !$0 { replacement = nil } }
            ), presenting: replacement) { hosted in
                Button("Replace request", role: .destructive) { makeRequest(hosted, replacing: true) }
            } message: { _ in Text("Invitations for the previous request won’t open. Ask the owner to remove that device if they already granted access.") }
        }
    }

    private var idle: Bool { signIn == nil && app.arrival == nil && preparing == nil && !scanning && !draft.reading }

    /// Never place a deep link in a focusable field, even briefly.
    private func inspect(_ url: URL) {
        preparing = Task {
            defer { if !Task.isCancelled { preparing = nil } }
            let found = JoinDraft()
            found.text = url.absoluteString
            await found.read(app)
            guard !Task.isCancelled, draft.trimmed.isEmpty else { return }
            guard found.facts?.hosted != nil else {
                problem = "This private link is invalid or expired. Ask the owner for another invitation."
                return
            }
            problem = nil
            draft = found
        }
    }

    private func resume() async {
        let identity = app.account.signedIn?.id
        let result = await app.pendingInvite()
        guard !Task.isCancelled, identity == app.account.signedIn?.id, preparing == nil else { return }
        switch result {
        case .success(let found):
            pending = found
            // Opening the directory after quitting should rediscover workspaces.
            // A link preview, pending acceptance and sign-in have their own paths.
            if found == nil, identity != nil, app.account.facts?.workspaces == nil,
               ui?.incoming == nil, problem == nil, idle, draft.trimmed.isEmpty, app.account.run == nil {
                await app.account.refresh()
            }
        case .failure(let failure): problem = SyncWords.failure(failure)
        }
    }

    private func discover(_ workspace: AccountFacts.Workspace) {
        guard idle, draft.trimmed.isEmpty, let account = app.account.signedIn, let origin = service else { return }
        if pending?.handle == workspace.handle { return checkAccess() }
        problem = nil
        draft.guidance = nil
        let action = workspace.owner
            ? "On your other Mac, open Sync → Add a device. Send the invitation with AirDrop or scan the code here."
            : "Ask the owner for a private invitation for your existing profile. Open it on this Mac."
        guard workspace.owner, let handoff = app.personalHandoff else { draft.guidance = action; return }
        preparing = Task {
            defer { if !Task.isCancelled { preparing = nil } }
            let link = await handoff.receive(account: account.id, origin: origin, handle: workspace.handle)
            guard !Task.isCancelled, app.account.signedIn == account else { return }
            guard let link else {
                draft.guidance = "On your other Mac, choose Sync → Add a device → Create invitation link, then Send through iCloud Keychain. If you already did that, try again in a moment. You can also use AirDrop or scan the code."
                return
            }
            let found = JoinDraft()
            found.text = link
            await found.read(app)
            guard !Task.isCancelled, app.account.signedIn == account, draft.trimmed.isEmpty else { return }
            guard found.facts?.handle == workspace.handle, found.facts?.origin == origin, found.facts?.hosted == true else {
                problem = "The saved invitation doesn’t match this workspace or has expired. " + action
                return
            }
            problem = nil
            draft = found
        }
    }

    private func checkAccess() {
        guard let pending else { return }
        accept(pending.invitation, origin: pending.origin, hosted: pending.hosted)
    }

    /// Only after a person saw the service, decided to join and, for hosted
    /// workspaces, reviewed their account. The link itself grants no access.
    private func accept(_ link: String, origin: String, hosted: Bool, replace: Bool = false) {
        let server = app.account.server(at: origin)
        guard idle else { return }
        guard hosted == server.isHosted else {
            problem = "Use a build connected to the original service."
            return
        }
        if hosted, app.account.signedIn == nil {
            next = { accept(link, origin: origin, hosted: hosted, replace: replace) }
            signIn = app.account.signIn()
            return
        }
        if let pending, pending.invitation != link, !replace { replacingInvite = true; return }
        let identity = app.account.signedIn
        problem = nil
        preparing = Task {
            defer { if !Task.isCancelled { preparing = nil } }
            let result = await app.apply(invitation: link, server: server, replace: replace)
            guard !Task.isCancelled, !hosted || identity == app.account.signedIn else { return }
            switch result {
            case .success(let found):
                pending = found
                draft = JoinDraft()
                if found.ready { _ = app.join(link, at: server, route: .invitation) }
                else { announce("Waiting for the owner’s approval") }
            case .failure(let failure):
                switch failure.reason {
                case .conflict where !replace && !draft.trimmed.isEmpty: replacingInvite = true
                case .recipient:
                    problem = "This invitation doesn’t match your membership. Ask the owner to invite your existing profile in Settings → Account → People, or to add you as a new person."
                case .authentication where hosted:
                    await app.account.refresh()
                    problem = "Use the same account as the invitation. You can switch in Settings → Account."
                case .expired, .revoked:
                    problem = "The invitation has ended or was withdrawn. Ask the owner for a new link."
                default: problem = SyncWords.failure(failure)
                }
            }
        }
    }

    private func forget() {
        guard idle else { return }
        preparing = Task {
            defer { if !Task.isCancelled { preparing = nil } }
            let result = await app.cancelInvite()
            guard !Task.isCancelled else { return }
            switch result {
            case .success: pending = nil; problem = nil
            case .failure(let failure): problem = SyncWords.failure(failure)
            }
        }
    }

    private func authenticate() {
        let text = draft.trimmed
        next = { scanned(text) }
        signIn = app.account.signIn()
    }

    private func prepare(_ hosted: Bool, _ replacing: Bool) {
        if replacing { replacement = hosted }
        else { makeRequest(hosted, replacing: false) }
    }

    private func makeRequest(_ hosted: Bool, replacing: Bool) {
        guard preparing == nil else { return }
        preparing = Task {
            defer { if !Task.isCancelled { preparing = nil } }
            if hosted {
                await app.account.load()
                guard !Task.isCancelled else { return }
                guard app.account.isRead else {
                    problem = "Unlock the keychain, then try again."
                    return
                }
                guard app.account.signedIn != nil else {
                    next = { makeRequest(hosted, replacing: replacing) }
                    signIn = app.account.signIn()
                    return
                }
            }
            let identity = app.account.signedIn?.id
            let reply = await app.requestDevice(hosted: hosted, replace: replacing)
            guard !Task.isCancelled, !hosted || identity == app.account.signedIn?.id else { return }
            switch reply {
            case .success(let found):
                copied = (found, hosted)
                problem = nil
                Pasteboard.copy(found.link, secret: true)
                announce("Device request copied")
            case .failure(let failure):
                copied = nil
                problem = failure.reason == .authentication
                    ? "Use the account or service that made the request, or replace it."
                    : SyncWords.failure(failure)
                announce(problem ?? "")
            }
        }
    }

    private func scanned(_ text: String) {
        scanning = false
        problem = nil
        if SyncUI.isInvitation(text), let url = URL(string: text) { return inspect(url) }
        draft.text = text
        Task { await draft.read(app) }
    }

    private func close(_ run: SyncRun) {
        let worked = run.outcome == .done
        app.dismissArrival(run)
        guard worked else { return }
        openWindow(id: WindowID.list)
        dismissWindow(id: WindowID.join)
    }

    /// The person saw the server's address before this Mac talks to it.
    private func join(_ invitation: String, _ origin: String) {
        let server = app.account.server(at: origin)
        let route: SyncRun.Route = draft.facts?.title == nil ? .live : .privateReply
        guard server.isHosted, app.account.signedIn == nil else {
            _ = app.join(invitation, at: server, route: route)
            return
        }
        next = { _ = app.join(invitation, at: server, route: route) }
        signIn = app.account.signIn()
    }

    /// The copy a key opens is on Formola's service, which hands it only to its owner, and
    /// only just after they proved who they are.
    private func needsSignIn(_ run: SyncRun) -> Bool {
        guard run.purpose == .recover, run.hosted else { return false }
        if case .failed(let failure)? = run.outcome { return [.expired, .revoked].contains(failure.reason) || run.signedOut }
        return run.question == .ticket
    }

    private func signInFirst(_ run: SyncRun) -> some View {
        let refused = run.outcome == .failed(SyncFailure(.revoked)) && app.account.signedIn != nil
        let login = app.account.signedIn?.login.map { "@\($0)" } ?? "this account"
        return FlowPage(title: refused ? "Not with \(login)" : app.account.signedIn == nil ? "Sign in first" : "Sign in again",
                        detail: refused ? SyncWords.ending(of: run, in: "")?.detail ?? ""
                            : "The encrypted copy is on Formola's server. It hands it out only to the account that owns it, within five minutes of signing in. Sign in with that account to continue with the key you selected.") {
            if refused, !app.shared.isEmpty {
                Note(text: "This Mac is signed in with one account at a time. What syncs through \(login) here waits until it signs in again. Your issues stay on this Mac.",
                     color: Palette.ink3)
            }
        } actions: {
            Button("Cancel") {
                run.decline()
                app.dismissArrival(run)
            }
            .buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button("Sign in with GitHub") {
                run.decline()
                app.dismissArrival(run)
                next = { _ = app.recover(reusing: run) }
                signIn = app.account.signIn()
            }
            .buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
    }

    @ViewBuilder private func alreadyHere(_ workspace: String, _ run: SyncRun) -> some View {
        let registration = app.registrations.first { $0.workspace == workspace }
        let name = registration?.name ?? "This workspace"
        switch leaving {
        case .working: LeavingPage()
        case .asking:
            LeavePage(name: name, status: app.workspace.flatMap { $0.engine.workspace == workspace ? $0.sync.status : nil },
                      problem: problem, stay: { leaving = .no }) {
                leaving = .working
                Task {
                    problem = await app.separate(workspace)
                    leaving = problem == nil ? .no : .asking
                    if problem == nil { app.dismissArrival(run) }
                }
            }
        case .no:
            FlowPage(title: "\(name) is already on this Mac",
                     detail: "If this Mac still syncs \(name), you have everything. If it was removed, keep the copy here as a workspace of your own, then use a new invitation.") {
                EmptyView()
            } actions: {
                Button("Keep the copy as my own…") { leaving = .asking }.buttonStyle(Secondary())
                Button("Open \(name)") {
                    app.dismissArrival(run)
                    guard let registration else { return }
                    Task {
                        await app.open(registration)
                        openWindow(id: WindowID.list)
                        dismissWindow(id: WindowID.join)
                    }
                }
                .buttonStyle(Primary()).keyboardShortcut(.defaultAction).disabled(registration == nil)
            }
        }
    }
}

/// What someone pasted or typed, and what it names. Read on this Mac alone.
@MainActor @Observable
final class JoinDraft {
    var text = "" { didSet { if text != oldValue { facts = nil; problem = nil; guidance = nil } } }
    var guidance: String?
    var device = ""
    let server = ServerDraft()
    private(set) var facts: InvitationFacts?
    private(set) var problem: SyncFailure?
    private(set) var reading = false

    var news: String? {
        switch problem?.reason {
        case .expired: "This invitation or its request has expired. Ask the owner for another link. If they already granted access, they should remove that device first."
        case .unverified: "This Mac couldn’t verify the invitation. Check the sender and open the original link on the intended device."
        case .authentication: "Sign in with the account you used to make the request."
        default: problem.map(SyncWords.failure)
        }
    }
    var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// The invitation's own server, or the one typed beside a typed code.
    var origin: String? { facts.flatMap { $0.origin ?? server.origin } }

    func read(_ app: AppModel) async {
        guard !reading, !trimmed.isEmpty else { return }
        reading = true
        let asked = text
        let answer = await app.read(invitation: trimmed)
        reading = false
        guard text == asked else { return }
        switch answer {
        case .success(let found): facts = found
        case .failure(let failure): problem = failure
        }
    }
}

private struct JoinPage<Discovery: View>: View {
    let app: AppModel
    @Bindable var draft: JoinDraft
    let service: String?
    let request: DeviceRequest?
    let preparing: Bool
    let problem: String?
    let useHosted: Bool
    let prepare: (Bool, Bool) -> Void
    let authenticate: () -> Void
    let join: (String, String) -> Void
    let scan: () -> Void
    let recover: () -> Void
    @ViewBuilder let discovery: () -> Discovery
    @State private var advanced = false
    @Environment(\.look) private var look
    @FocusState private var focused: Bool

    var body: some View {
        FlowPage(title: "Join a workspace",
                 detail: service == nil ? "Open a private invitation from the owner or from Sync on your other Mac." : "Sign in to find your workspaces, or open a private invitation.",
                 news: draft.news ?? problem ?? draft.guidance) {
            if let problem { Note(text: problem, color: Palette.signal) }
            else if let guidance = draft.guidance { Note(text: guidance) }
            if draft.trimmed.isEmpty {
                discovery()
                Button("Lost every device? Recover with your recovery key", action: recover).buttonStyle(Aside())
            }
            if draft.trimmed.isEmpty, advanced || request != nil {
                Note(text: "For an older Mac, send a device request directly to the owner. Paste the private invitation you get back here.")
                HStack {
                    Button(request == nil ? "Copy device request" : "Copy request again") {
                        prepare(request == nil ? service != nil : useHosted, false)
                    }.buttonStyle(Secondary())
                    Menu("More") {
                        if service != nil { Button("Request for a self-hosted workspace") { prepare(false, false) } }
                        Button("Replace device request…") { prepare(service != nil, true) }
                        if service != nil { Button("Replace for self-hosting…") { prepare(false, true) } }
                    }.fixedSize()
                }.disabled(preparing)
                if let request {
                    let date = Date(timeIntervalSince1970: Double(request.expires))
                    Note(text: "Copied for \(request.label). Return here with the link before \(date.formatted()). You can close Formola now.")
                } else if service == nil { Note(text: "This build supports requests for self-hosted workspaces.") }
            }
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Invitation or code").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                TextField("", text: $draft.text, prompt: Text("Paste it here").foregroundStyle(Palette.ink3), axis: .vertical)
                    .textFieldStyle(.plain).lineLimit(2...5)
                    .font(look.mono(TypeSize.item)).foregroundStyle(Palette.ink)
                    .padding(10)
                    .slab(Palette.floor, radius: 9)
                    .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(Palette.line2, lineWidth: 1))
                    .focused($focused)
                    .onSubmit(go)
                    .accessibilityLabel("Invitation or code")
                if ScanPage.isOffered, draft.trimmed.isEmpty {
                    Button("Read it with the camera…", action: scan).buttonStyle(Secondary())
                }
                if draft.problem?.reason == .authentication, service != nil {
                    Button("Sign in with the requesting account", action: authenticate).buttonStyle(Secondary())
                }
                if let news = draft.news { Note(text: news, color: Palette.signal) }
            }
            if draft.facts != nil, draft.facts?.origin == nil {
                ServerField(app: app, draft: draft.server, first: true, submit: go)
            }
            if let origin = draft.origin {
                VStack(alignment: .leading, spacing: Gap.inset) {
                    Text("Server").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                    Text(origin == service ? "Formola's server" : origin).font(look.mono(TypeSize.item)).foregroundStyle(Palette.ink)
                        .textSelection(.enabled)
                    Note(text: "This Mac talks to it when you continue. If you didn't expect this address, ask whoever invited you.", color: Palette.ink3)
                }
                if draft.facts?.title == nil {
                VStack(alignment: .leading, spacing: Gap.inset) {
                    Text("Name of this Mac").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                    Field(label: "Name of this Mac", text: $draft.device, prompt: app.deviceName, submit: go)
                    Note(text: "Everyone in the workspace sees it.", color: Palette.ink3)
                }
                }
                PreviewNote()
            }
            if draft.trimmed.isEmpty, !advanced && request == nil {
                Button("Other ways to pair") { advanced = true }.buttonStyle(Aside())
            }
        } actions: {
            Button("Continue", action: go).buttonStyle(Primary()).keyboardShortcut(.defaultAction).disabled(!ready)
        }
        .onAppear {
            focused = true
            draft.device = app.deviceName
            if draft.server.address.isEmpty { draft.server.address = app.introduction.values.server ?? service ?? "" }
        }
    }

    /// A typed code names no server.
    private var needsAddress: Bool { draft.facts != nil && draft.origin == nil }
    private var ready: Bool {
        !preparing && !draft.trimmed.isEmpty && !draft.reading && !draft.server.checking && (!needsAddress || draft.server.canCheck)
    }

    private func go() {
        guard ready else { return }
        if let origin = draft.origin {
            app.setDeviceName(draft.device)
            return join(draft.trimmed, origin)
        }
        Task {
            if needsAddress { await draft.server.check(app) }
            else {
                await draft.read(app)
                if let origin = draft.origin, draft.facts?.title != nil, draft.facts?.hosted == nil { join(draft.trimmed, origin) }
            }
        }
    }
}
