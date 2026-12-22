import FormolaModel
import FormolaProcess
import SwiftUI

/// Turning on sync for the open workspace, and everything about it afterwards: where its
/// encrypted copy is, which devices read it, the recovery key, pausing and leaving.
struct SyncWindow: View {
    let app: AppModel
    let ui: SyncUI
    /// The workspace these pages are about. It closes for a moment when it leaves its
    /// group, and what happened then has to outlive them.
    @State private var about: String?
    @State private var isLeaving = false
    @State private var problem: String?

    var body: some View {
        Group {
            if isLeaving {
                LeavingPage()
            } else if let workspace = app.workspace {
                SyncPages(app: app, workspace: workspace, ui: ui, problem: problem) { leave(workspace) }
                    .id(workspace.engine.workspace)
            } else {
                Quiet(text: "Open a workspace to sync it.")
            }
        }
        .workspaceFrame(WindowSize.sync, minimumHeight: 460)
        .background(Palette.floor)
        .navigationTitle(app.workspace.map { "Sync · \($0.name)" } ?? "Sync")
        // Another workspace starts on its first page. The same one coming back doesn't.
        .onChange(of: app.workspace?.engine.workspace, initial: true) { _, now in
            guard let now, now != about else { return }
            if about != nil { startAgain() }
            about = now
        }
        .onDisappear {
            startAgain()
            about = nil
        }
    }

    private func startAgain() {
        ui.page = .overview
        problem = nil
    }

    private func leave(_ workspace: WorkspaceModel) {
        isLeaving = true
        Task {
            problem = await app.separate(workspace.engine.workspace)
            isLeaving = false
            if problem == nil { startAgain() }
        }
    }
}

private struct SyncPages: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let ui: SyncUI
    /// Why this Mac couldn't leave the group.
    let problem: String?
    let leave: () -> Void
    @State private var signIn: SyncRun?
    /// Someone chose a new group with a new key over finishing the one that was started.
    @State private var startingOver = false

    private var sync: SyncModel { workspace.sync }

    var body: some View {
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .onChange(of: sync.isShared) { startingOver = false }
            // Without this window nobody can answer. What someone agreed to goes on by
            // itself, everything else stops, and the footer says how things stand.
            .onDisappear {
                if let run = sync.run { sync.dismiss(run) }
                if let signIn { app.account.dismiss(signIn) }
                signIn = nil
            }
    }

    /// The run to follow. A set-up that worked goes straight on to the workspace's devices.
    private var followed: SyncRun? {
        guard let run = sync.run, run.purpose != .quiet, !(run.purpose == .turnOn && run.outcome == .done) else { return nil }
        return run
    }

    @ViewBuilder private var content: some View {
        if let signIn {
            RunView(run: signIn, name: workspace.name) { signedIn(signIn) }
        } else if let run = followed {
            VStack(spacing: 0) {
                if run.purpose == .turnOn { steps(run.isSending ? 4 : 3) }
                RunView(run: run, name: workspace.name, handle: sync.status?.handle, origin: sync.status?.origin,
                        person: name(of:), me: workspace.me?.person, isNew: sync.isNew, close: { close(run) },
                        again: run.isInvitation ? { close(run); ui.inviteAgain(after: run, to: sync) } : nil)
            }
        } else if ui.page == .leave, sync.isSetUp {
            LeavePage(name: workspace.name, status: sync.status, problem: problem, stay: { ui.page = .overview }, leave: leave)
        } else {
            switch sync.state {
            case .unavailable:
                message("This build can't sync", "Everything in \(workspace.name) stays on this Mac.")
            case .reading:
                Working(text: "Looking at what this Mac keeps").padding(24)
            case .off where workspace.settings?.sample == true:
                message("The sample stays on this Mac", "Create a workspace of your own to use it on more devices.")
            case .off, .halted: setup
            case .on(let status) where startingOver || (status.retired && ui.page == .server): setup
            case .on(let status) where status.retired: ended
            case .on(let status) where status.publishedGeneration == 0: unfinished(status)
            case .on(let status):
                switch ui.page {
                case .person, .device: InvitePage(app: app, workspace: workspace, ui: ui, status: status)
                case .overview, .server, .leave:
                    ManagePage(app: app, workspace: workspace, ui: ui, status: status, signIn: startSignIn)
                }
            case .blocked(let failure): blocked(failure)
            }
        }
    }

    private func steps(_ step: Int) -> some View {
        StepBar(step: step).padding(.horizontal, 22).padding(.top, Gap.section)
    }

    private func name(of person: String) -> String? { workspace.people.first { $0.person == person }?.name }

    private func close(_ run: SyncRun) {
        sync.dismiss(run)
        startingOver = false
        // A set-up that didn't work goes back to its last page.
        if run.purpose != .turnOn { ui.page = .overview }
    }

    // MARK: Signing in on the way

    private func startSignIn() { signIn = app.account.signIn() }

    /// Goes on with what the sign-in was for.
    private func signedIn(_ run: SyncRun) {
        let worked = run.outcome == .done
        app.account.dismiss(run)
        signIn = nil
        guard worked else { return }
        if sync.isUnfinished, !startingOver { if !sync.needsSignIn { turnOn(nil) } }
        // A workspace that syncs goes on by itself, unless someone disconnected it.
        else if sync.isShared { if sync.status?.unlinked == true { Task { await sync.reconnect() } } }
        else if let server = app.account.server { turnOn(server) }
    }

    // MARK: Setting up

    private var setup: some View {
        VStack(spacing: 0) {
            steps(ui.page == .server ? 2 : 1)
            if ui.page == .server || startingOver {
                ServerPage(app: app, name: workspace.name, back: { back() }) { server in
                    if case .hosted = server, app.account.signedIn == nil { startSignIn() } else { turnOn(server) }
                }
            } else {
                BeforeSyncPage(app: app, name: workspace.name) { ui.page = .server }
            }
        }
    }

    private func back() {
        ui.page = .overview
        startingOver = false
    }

    /// Without a server it goes on with the one the saved key names.
    private func turnOn(_ server: SyncServer?) {
        _ = sync.turnOn(server, label: app.deviceName, again: startingOver)
    }

    /// The key is saved and nothing reached the server yet.
    private func unfinished(_ status: SyncStatus) -> some View {
        FlowPage(title: "Finish turning on sync",
                 detail: "Your recovery key is saved, but the encrypted copy isn't on \(SyncWords.server(status.origin, hosted: status.hosted)) yet. Until it is, \(workspace.name) is only on this Mac.") {
            if let other = sync.otherAccount {
                Note(text: "You began with a different account than \(other.login.map { "@\($0)" } ?? "the one signed in now"). Sign in with that one, or start over.",
                     color: Palette.progress)
            }
            Note(text: "If you no longer have the key's file, start over with a new one. Nothing was shared, so nothing is lost.", color: Palette.ink3)
            Button("Never mind, keep \(workspace.name) on this Mac only") { ui.page = .leave }.buttonStyle(Aside())
        } actions: {
            Button("Start over") { ui.page = .server; startingOver = true }.buttonStyle(Secondary())
            Button(sync.needsSignIn ? "Sign in with GitHub" : "Continue") { if sync.needsSignIn { startSignIn() } else { turnOn(nil) } }
            .buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
    }

    // MARK: Afterwards

    /// Only the Mac that turned it off knows this. The others hear that they are out.
    private var ended: some View {
        FlowPage(title: "Sync is off for \(workspace.name)", detail: "It was turned off for every device. Each keeps its own full copy.") {
            EmptyView()
        } actions: {
            Button("Turn on sync again") { ui.page = .server }.buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
    }

    private func blocked(_ failure: SyncFailure) -> some View {
        FlowPage(title: "Sync is paused",
                 detail: SyncWords.failure(failure) + " Your issues stay on this Mac and you can go on working.") {
            EmptyView()
        } actions: {
            if [.continuity, .revoked].contains(failure.reason) {
                Button("Keep as my own…") { ui.page = .leave }.buttonStyle(Secondary())
            }
            Button("Try again") { Task { await sync.retry() } }.buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
    }

    private func message(_ title: String, _ detail: String) -> some View {
        FlowPage(title: title, detail: detail) { EmptyView() } actions: { EmptyView() }
    }
}

private extension SyncRun {
    var isInvitation: Bool {
        switch purpose {
        case .device, .person: true
        default: false
        }
    }

    /// The key is saved. What is left happens between this Mac and the server.
    var isSending: Bool {
        if question == .ticket { return true }
        switch step {
        case .sending, .syncing, .kit: return true
        default: return false
        }
    }
}

// MARK: Going on alone

/// Asks before this Mac leaves the group with everything it has.
struct LeavePage: View {
    let name: String
    /// Nil while this Mac can't tell what it is in the group.
    let status: SyncStatus?
    let problem: String?
    let stay: () -> Void
    let leave: () -> Void

    private var isUnfinished: Bool { status?.publishedGeneration == 0 }

    var body: some View {
        FlowPage(title: isUnfinished ? "Keep \(name) on this Mac only?" : "Keep your own copy of \(name)?",
                 detail: SyncWords.leaving(status), news: problem) {
            if let problem { Note(text: problem, color: Palette.signal) }
        } actions: {
            Button("Back", action: stay).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button("Keep my own copy", action: leave).buttonStyle(Secondary(danger: true))
        }
    }
}

struct LeavingPage: View {
    var body: some View {
        FlowPage(title: "Keeping your own copy", detail: "Everything on this Mac stays.") {
            Working(text: "Making it a workspace of its own")
        } actions: { EmptyView() }
    }
}

// MARK: Before anything is sent

/// Who would see what, before anyone chooses a server.
private struct BeforeSyncPage: View {
    let app: AppModel
    let name: String
    let next: () -> Void
    @Environment(\.dismissWindow) private var dismissWindow

    var body: some View {
        FlowPage(title: "Use \(name) on more than one device",
                 detail: "Sync is optional. Formola works fully on this Mac without it. When it's on, issues are encrypted on this Mac before they leave.") {
            HStack(alignment: .top, spacing: Gap.panel) {
                Facts(title: "THE SERVER SEES", icon: "eye", facts:
                    ["That a workspace exists"] + (app.account.server == nil ? [] : ["Your GitHub account"])
                    + ["Your network address", "Sizes and times of changes", "Which devices connect, join and leave",
                       "Which one adds and removes them"])
                Facts(title: "ENCRYPTED ON THIS MAC", icon: "lock", facts:
                    ["Titles and descriptions", "Comments and labels", "Names, people, branches"])
            }
            Note(text: "Each device keeps a full copy and keeps working offline. Edits made offline wait on the device and send when it reconnects. Devices you add can read everything, with Trash and versions nobody has chosen between.")
            PreviewNote()
        } actions: {
            Button("Not now") { dismissWindow(id: WindowID.sync) }.buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button("Continue", action: next).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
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
        Note(text: "Sync is a preview. Nobody independent has reviewed its encryption yet, so use it with test workspaces only.",
             color: Palette.progress)
    }
}

/// Where the encrypted copy is kept, confirmed before anything is sent there.
struct ServerPage: View {
    let app: AppModel
    let name: String
    let back: () -> Void
    let choose: (SyncServer) -> Void
    @State private var own: Bool?
    @State private var device = ""
    @State private var server = ServerDraft()
    @Environment(\.look) private var look

    private var usesOwn: Bool { own ?? (app.account.server == nil || full != nil || app.introduction.values.server != nil) }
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
                          detail: app.account.server == nil ? "It isn't running yet. Sync works with a server of your own meanwhile."
                            : full ?? "Free. You sign in with GitHub, so your devices can find each other.",
                          on: !usesOwn, enabled: app.account.server != nil && full == nil) { own = false }
                ChoiceRow(title: "Your own server", detail: "A computer that runs formola-self-host. No account needed.",
                          on: usesOwn) { own = true }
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

// MARK: Letting someone in

/// Who the invitation is for. Nothing is shared until both screens showed the same words.
private struct InvitePage: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let ui: SyncUI
    let status: SyncStatus
    @State private var mine = ""
    @State private var name = ""
    @State private var account = ""
    @State private var problem: String?
    @State private var saving = false
    @Environment(\.look) private var look

    private var known: Person? {
        if case .device(let person) = ui.page { return workspace.people.first { $0.person == person } }
        return nil
    }
    private var needsMyName: Bool { workspace.me?.unnamed == true }

    var body: some View {
        FlowPage(title: known.map { "Add a device for \($0.name)" } ?? "Add a person to \(workspace.name)",
                 detail: "They get their own copy of \(workspace.name) and can see and change everything in it. Every device they use is added from this Mac.",
                 news: problem) {
            if needsMyName {
                field("Your name", $mine, "How others see you in \(workspace.name)", first: true)
            }
            if known == nil { field("Their name", $name, "Ada", first: !needsMyName) }
            if status.hosted {
                field("Their account code", $account, "", mono: true, first: !needsMyName && known != nil)
                Note(text: "They sign in with GitHub in Formola and read it to you from Settings, under Account.", color: Palette.ink3)
            }
            if let problem { Note(text: problem, color: Palette.signal) }
        } actions: {
            Button("Back") { ui.page = .overview }.buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button("Make invitation") { invite() }.buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                .disabled(!ready || saving)
        }
        // An earlier try is still here, so only what was wrong with it needs typing.
        .onAppear {
            guard let earlier = ui.invitee, earlier.page == ui.page else { return }
            (name, account) = (earlier.name, SyncWords.grouped(earlier.account ?? ""))
        }
    }

    private func field(_ title: String, _ text: Binding<String>, _ prompt: String, mono: Bool = false, first: Bool) -> some View {
        VStack(alignment: .leading, spacing: Gap.inset) {
            Text(title).font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
            Field(label: title, text: text, prompt: prompt, mono: mono, first: first, submit: invite)
        }
    }

    private func filled(_ text: String) -> Bool { !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    private var ready: Bool {
        (known != nil || filled(name)) && (!needsMyName || filled(mine)) && (!status.hosted || filled(account))
    }

    private func invite() {
        guard ready, !saving else { return }
        saving = true
        Task {
            defer { saving = false }
            if needsMyName, await !app.setMyName(mine) {
                problem = "Your name couldn't be saved. Try again."
                return
            }
            ui.invitee = SyncUI.Invitee(person: known?.person, name: known?.name ?? name, account: status.hosted ? account : nil)
            ui.invite(workspace.sync)
        }
    }
}

// MARK: Once it syncs

private struct ManagePage: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let ui: SyncUI
    let status: SyncStatus
    let signIn: () -> Void
    @Environment(\.look) private var look
    @Environment(\.openWindow) private var openWindow
    @State private var asking: Asking?
    @State private var newKey = false

    private enum Asking: Equatable { case remove(SyncStatus.Member), disconnect, end }

    private var sync: SyncModel { workspace.sync }
    private var busy: Bool { sync.isBusy }
    private var full: Bool { status.deviceLimit.map { status.members.count >= $0 } ?? false }
    private var server: String { SyncWords.server(status.origin, hosted: status.hosted) }
    /// Its owner took this Mac out. All that is left to choose is a copy of one's own.
    private var isOut: Bool { !status.owner && sync.glance.action == .separate }

    var body: some View {
        Scroll {
            VStack(alignment: .leading, spacing: 18) {
                standing
                if !isOut { devices }
                if status.owner { recoveryKey }
                thisMac
            }
            .padding(.horizontal, 22).padding(.vertical, 18)
        }
        .animation(look.fade(FadeMs.feedback), value: asking)
    }

    private var standing: some View {
        let glance = sync.glance
        return HStack(alignment: .top, spacing: Gap.section) {
            VStack(alignment: .leading, spacing: Gap.inset) {
                HStack(spacing: Gap.control) {
                    SyncDot(tone: glance.tone)
                    Text(glance.text).font(look.ui(TypeSize.body, .semibold)).foregroundStyle(Palette.ink)
                }
                .accessibilityAddTraits(.isHeader)
                Note(text: glance.tone == .good && status.members.count == 1
                     ? "This Mac is the only device so far. Add one when you need it." : glance.detail)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let action = glance.action {
                Button(action.title) { act(action) }.buttonStyle(Secondary()).disabled(busy)
            }
        }
    }

    private func act(_ action: SyncGlance.Action) {
        guard !sync.perform(action) else { return }
        switch action {
        case .reviewRecipients: _ = sync.reviewRecipients()
        case .finishChange: _ = sync.finish()
        case .newKey: _ = sync.newKey()
        case .signIn: signIn()
        case .separate: ui.page = .leave
        case .open(let issue):
            workspace.open(issue)
            openWindow(id: WindowID.issue)
        default: break
        }
    }

    // MARK: Devices

    private var devices: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            SlabTitle(text: "Devices · \(status.members.count)" + (status.deviceLimit.map { " of \($0)" } ?? ""))
            VStack(spacing: 0) {
                ForEach(status.everyone) { member in
                    if member.device != status.members.first?.device { Palette.line.frame(height: 1) }
                    row(member)
                }
            }
            .slab(Palette.panel, radius: 11)
            if status.owner {
                HStack(spacing: Gap.control) {
                    Button("Add a device") { if let me = workspace.me { ui.addDevice(for: me, to: sync) } }.buttonStyle(Secondary())
                    Button("Add a person") { ui.addPerson() }.buttonStyle(Secondary())
                }
                .disabled(busy || full || !sync.isConnected)
                if full {
                    Note(text: "This workspace has \(status.members.count) devices, which is its limit. Remove one before adding another.", color: Palette.ink3)
                }
            } else {
                Note(text: "Only \(status.members.first(where: \.owner)?.label ?? "the owner's device") can add or remove devices.", color: Palette.ink3)
            }
        }
    }

    @ViewBuilder private func row(_ member: SyncStatus.Member) -> some View {
        DeviceRow(label: member.label, detail: describe(member)) {
            if status.owner, !member.owner, !status.isComing(member.device), !status.isLeaving(member.device) {
                IconButton(icon: "trash", label: "Remove \(member.label ?? "this device")") { newKey = false; asking = .remove(member) }
                    .disabled(busy || !sync.isConnected)
            }
        }
        if asking == .remove(member) {
            ConfirmCard(title: "Remove \(member.label ?? "this device")?",
                        detail: "It stops syncing and can't read new changes. The copy already on it stays there until someone deletes it.",
                        keep: "Keep it", act: "Remove device",
                        option: ("Also replace the recovery key, if they may have it", $newKey), cancel: { asking = nil }) {
                asking = nil
                _ = sync.remove([member.device], newKey: newKey)
            }
            .padding(10)
        }
    }

    private func describe(_ member: SyncStatus.Member) -> String {
        [workspace.people.first { $0.person == member.person }.map { $0.me ? "You" : $0.name },
         member.device == sync.place.device ? "This Mac" : nil,
         member.owner ? "Adds and removes devices" : nil,
         status.isComing(member.device) ? "Being added" : nil,
         status.isLeaving(member.device) ? "Removal pending" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    // MARK: The recovery key

    private var recoveryKey: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            SlabTitle(text: "Recovery key")
            VStack(alignment: .leading, spacing: Gap.section) {
                Note(text: status.keyLost
                     ? "The file of the current key is lost, so nobody can open the encrypted copy of \(workspace.name) if every device is gone. Make a new one."
                     : SyncWords.key(workspace.name, hosted: status.hosted) + (status.publishedSeconds.map {
                         " It was last finished \(SyncWords.when(Date(timeIntervalSince1970: Double($0)))). Edits after that aren't in it."
                     } ?? " This Mac hasn't confirmed one yet."))
                HStack(spacing: Gap.control) {
                    if status.keyLost {
                        Button("Make a new key…") { _ = sync.newKey() }.buttonStyle(Secondary()).disabled(!sync.isConnected)
                    } else {
                        Button("Check a key…") { _ = sync.checkKey() }.buttonStyle(Secondary())
                        Button("Save updated file…") { _ = sync.updateKey() }.buttonStyle(Secondary())
                        Button("Replace…") { _ = sync.newKey() }.buttonStyle(Secondary()).disabled(!sync.isConnected)
                            .accessibilityLabel("Replace the recovery key")
                    }
                }
                .disabled(busy)
            }
            .padding(13).frame(maxWidth: .infinity, alignment: .leading)
            .slab(Palette.panel, radius: 11)
        }
    }

    // MARK: This Mac

    private var thisMac: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            SlabTitle(text: "This Mac")
            VStack(alignment: .leading, spacing: Gap.section) {
                if !isOut { pause }
                if status.paused, !status.unlinked {
                    Button("Sync once") { sync.syncNow() }.buttonStyle(Secondary()).disabled(busy || !sync.isConnected)
                }
                fact("Server", status.hosted ? server : status.origin)
                fact("Last checked", sync.checked.map { SyncWords.when($0) } ?? "Never")
                WaitingList(sync: sync)
            }
            .padding(13).slab(Palette.panel, radius: 11)
            if !isOut { leaving }
        }
    }

    private var pause: some View {
        HStack(spacing: Gap.section) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Pause sync").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                Text("Edits stay on this Mac and send when you resume.").font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            // VoiceOver doesn't connect a switch with two lines of text beside it.
            Toggle("Pause sync", isOn: Binding(get: { status.paused }, set: { on in Task { await sync.setPaused(on) } }))
                .labelsHidden().toggleStyle(.switch)
                .accessibilityLabel("Pause sync")
        }
        .disabled(!sync.canPause)
    }

    private func fact(_ name: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(name).foregroundStyle(Palette.ink2)
            Spacer()
            Text(value).foregroundStyle(Palette.ink3).textSelection(.enabled).lineLimit(1).truncationMode(.middle)
        }
        .font(look.ui(TypeSize.item))
        // Combined with text one can select, VoiceOver would call it unknown.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(name), \(value)")
        .accessibilityAddTraits(.isStaticText)
    }

    @ViewBuilder private var leaving: some View {
        HStack(spacing: Gap.control) {
            if !status.unlinked {
                Button("Disconnect this Mac…") { asking = .disconnect }.buttonStyle(Secondary())
            }
            if status.owner {
                Button("Turn off sync…") { asking = .end }.buttonStyle(Secondary()).disabled(!sync.isConnected)
            } else {
                Button("Leave with my own copy…") { ui.page = .leave }.buttonStyle(Secondary())
            }
        }
        .disabled(busy)
        switch asking {
        case .disconnect:
            ConfirmCard(title: "Disconnect this Mac?",
                        detail: "It stops sending and reading changes. Everything in \(workspace.name) stays here, and \(server) keeps its encrypted copy. Other devices go on. You can reconnect any time."
                            + (status.owner ? " Until you do, nobody can add or remove devices." : ""),
                        keep: "Stay connected", act: "Disconnect", cancel: { asking = nil }) {
                asking = nil
                Task { await sync.disconnect() }
            }
        case .end:
            ConfirmCard(title: "Turn off sync for every device?",
                        detail: "Each device keeps its own full copy of \(workspace.name) and gets nothing more from the others. The encrypted copy on \(server) is no longer handed out, so your recovery key opens nothing there any more. Edits other devices haven't sent stay on them.",
                        keep: "Keep syncing", act: "Turn off sync", cancel: { asking = nil }) {
                asking = nil
                _ = sync.end()
            }
        case .remove, nil: EmptyView()
        }
    }
}

/// The quiet heading over a panel.
struct SlabTitle: View {
    let text: String
    @Environment(\.look) private var look

    var body: some View {
        Text(text.uppercased()).font(look.ui(TypeSize.caption, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
            .accessibilityAddTraits(.isHeader)
    }
}

/// Edits the server hasn't confirmed: how many, and which issues when someone looks.
struct WaitingList: View {
    let sync: SyncModel
    @State private var shown = false
    @State private var changes: [WaitingChange] = []
    @Environment(\.look) private var look

    var body: some View {
        if sync.waiting == 0 {
            HStack {
                Text("Waiting to send").foregroundStyle(Palette.ink2)
                Spacer()
                Text("None").foregroundStyle(Palette.ink3)
            }
            .font(look.ui(TypeSize.item))
            .accessibilityElement(children: .combine)
        } else {
            VStack(alignment: .leading, spacing: Gap.inset) {
                Button { withAnimation(look.move(MoveMs.control)) { shown.toggle() } } label: {
                    HStack(spacing: Gap.inset) {
                        Text("Waiting to send").foregroundStyle(Palette.ink2)
                        Spacer()
                        Text(SyncWords.changes(sync.waiting)).foregroundStyle(Palette.ink3)
                        Image(systemName: shown ? "chevron.up" : "chevron.down")
                            .font(.system(size: 9, weight: .semibold)).foregroundStyle(Palette.ink3)
                    }
                    .font(look.ui(TypeSize.item)).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Waiting to send, \(SyncWords.changes(sync.waiting))")
                .accessibilityValue(shown ? "Expanded" : "Collapsed")
                if shown {
                    VStack(alignment: .leading, spacing: Gap.tight) {
                        ForEach(changes) { change in
                            Text(SyncWords.waiting(change)).font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink2).lineLimit(1)
                        }
                        if sync.waiting > changes.count, !changes.isEmpty {
                            Text("and \(sync.waiting - changes.count) more").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
                        }
                    }
                    .transition(.opacity)
                }
            }
            .task(id: "\(shown) \(sync.waiting)") { if shown { changes = await sync.waitingChanges() } }
        }
    }
}
