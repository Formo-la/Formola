import FormolaModel
import FormolaProcess
import SwiftUI

/// Who this person is, and everything that reaches beyond this Mac. None of it is needed
/// to work here.
struct AccountPane: View {
    let app: AppModel
    @State private var page = Page.overview
    @State private var signIn: SyncRun?
    @State private var addingServer = false
    @State private var server = ServerDraft()
    @State private var device = ""
    @Environment(\.openWindow) private var openWindow
    @Environment(\.look) private var look

    private enum Page { case overview, people, service }

    var body: some View {
        Pane {
            switch page {
            case .overview: overview
            case .people:
                if let workspace = app.workspace { PeoplePage(app: app, workspace: workspace) { page = .overview } }
            case .service: ServicePage(app: app, signIn: { signIn = app.account.signIn() }) { page = .overview }
            }
        }
        .onChange(of: app.workspace?.engine.workspace) { if page == .people { page = .overview } }
        .sheet(item: $signIn) { run in
            RunView(run: run, name: "") {
                app.account.dismiss(run)
                signIn = nil
            }
            .frame(width: 420, height: 400)
            .background(Palette.panel)
            .interactiveDismissDisabled()
        }
    }

    private func show(_ window: String) { openWindow(id: window) }
    private func checkServer() { Task { await server.check(app) } }

    @ViewBuilder private var overview: some View {
        if let workspace = app.workspace {
            ProfileCard(app: app, workspace: workspace)
            PaneSection(workspace.name) {
                let without = without(workspace)
                SettingRow(icon: "arrow.triangle.2.circlepath", title: "Sync", detail: without ?? workspace.sync.glance.text,
                           tone: workspace.sync.glance.tone) {
                    Button(workspace.sync.isSetUp ? "Manage" : "Turn on") { show(WindowID.sync) }
                        .buttonStyle(Secondary()).disabled(without != nil)
                        .accessibilityLabel(workspace.sync.isSetUp ? "Manage sync" : "Turn on sync")
                }
                SettingRow(icon: "person.2", title: "People", detail: people(workspace)) {
                    Button("Manage") { page = .people }.buttonStyle(Secondary()).accessibilityLabel("Manage people")
                }
            }
        }
        PaneSection("This Mac") {
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Name").font(look.ui(TypeSize.control, .medium))
                Field(label: "Name of this Mac", text: $device, prompt: app.deviceName) { app.setDeviceName(device); device = app.deviceName }
                Text("Other people and devices see it once this Mac joins a workspace. Workspaces it's already in keep the name it had.")
                    .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
            }
            .onAppear { device = app.deviceName }
            .onDisappear { app.setDeviceName(device) }
            if app.canSync {
                DisclosureGroup("Self-hosting") {
                SettingRow(icon: "server.rack", title: "Your own server",
                           detail: app.introduction.values.server ?? "None yet. Sync can use a computer you run yourself.") {
                    Button(addingServer ? "Done" : app.introduction.values.server == nil ? "Set up" : "Change") {
                        addingServer.toggle()
                        server.address = app.introduction.values.server ?? ""
                    }
                    .buttonStyle(Secondary()).accessibilityLabel(addingServer ? "Done with your own server" : "Set up your own server")
                }
                if addingServer {
                    ServerField(app: app, draft: server, submit: checkServer)
                    HStack(spacing: Gap.control) {
                        Button("Check address", action: checkServer).buttonStyle(Secondary()).disabled(!server.canCheck)
                        if app.introduction.values.server != nil {
                            Button("Forget it") {
                                app.introduction.update { $0.server = nil }
                                addingServer = false
                            }
                            .buttonStyle(Secondary())
                        }
                    }
                    Text("It's offered for workspaces you turn sync on for from now on. Ones that already sync stay where they are.")
                        .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
                }
                }.font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
            }
        }
        PaneSection("Formola account") { account }
        if app.canSync {
            PaneSection("More workspaces") {
                SettingRow(icon: "arrow.down.to.line", title: "Join a workspace",
                           detail: "With an invitation from someone, or from your other device.") {
                    Button("Join…") { show(WindowID.join) }.buttonStyle(Secondary())
                }
                SettingRow(icon: "key", title: "Recover a workspace",
                           detail: "Opens the last encrypted copy with your recovery key, when every device is lost.") {
                    Button("Recover…") {
                        show(WindowID.join)
                        _ = app.recover()
                    }
                    .buttonStyle(Secondary())
                }
            }
        }
    }

    /// Why this workspace can't sync at all, if so.
    private func without(_ workspace: WorkspaceModel) -> String? {
        guard app.canSync else { return "This build can't sync." }
        return workspace.settings?.sample == true ? "The sample stays on this Mac." : nil
    }

    private func people(_ workspace: WorkspaceModel) -> String {
        let here = workspace.people.filter(\.active)
        let names = here.prefix(4).map { $0.me ? "you" : $0.name }.joined(separator: ", ")
        return "\(here.count) in \(workspace.name): \(names)\(here.count > 4 ? " and \(here.count - 4) more" : "")"
    }

    @ViewBuilder private var account: some View {
        if app.account.server == nil {
            SettingRow(icon: "person.crop.circle", title: "Not needed",
                       detail: app.canSync
                           ? "Formola's own service isn't running yet. Everything works on this Mac without an account, and sync works with a server of your own."
                           : "Everything works on this Mac without an account. This build can't sync.")
        } else if let identity = app.account.signedIn {
            SettingRow(icon: "person.crop.circle", title: "Signed in with GitHub",
                       detail: identity.login.map { "@\($0)" } ?? "Until \(SyncWords.when(Date(timeIntervalSince1970: Double(identity.expires))))") {
                Button("Manage") { page = .service }.buttonStyle(Secondary()).accessibilityLabel("Manage account")
            }
        } else {
            SettingRow(icon: "person.crop.circle", title: app.account.hasEnded ? "Your sign-in ended" : "Not signed in",
                       detail: app.account.hasEnded ? "Workspaces on Formola's server wait until you sign in again. Your issues stay here."
                           : "An account lets your devices find each other through Formola's server. Signing in opens no workspace and sends no issues.") {
                Button("Sign in with GitHub") { signIn = app.account.signIn() }.buttonStyle(Secondary())
            }
            if let problem = app.account.problem { Note(text: SyncWords.failure(problem), color: Palette.signal) }
        }
    }
}

// MARK: This person's profile

/// A name and a picture in this workspace. Only the person changes them.
struct ProfileCard: View {
    let app: AppModel
    let workspace: WorkspaceModel
    @State private var name = ""
    /// The name as it was before anyone typed here.
    @State private var filled = ""
    @State private var conflicts: [Conflict] = []
    @Environment(\.look) private var look

    var body: some View {
        PaneSection("You in \(workspace.name)", footer: "Everyone in \(workspace.name) sees this. Other workspaces keep the name you gave there.") {
            HStack(spacing: 14) {
                Avatar(person: workspace.me, size: 44, assigned: false)
                VStack(alignment: .leading, spacing: Gap.control) {
                    Field(label: "Your name", text: $name, prompt: "Your name", submit: save)
                    pictures
                }
            }
            if let proposed = app.account.proposedName, proposed != workspace.me?.name {
                HStack(spacing: Gap.control) {
                    Note(text: "GitHub knows you as \(proposed).")
                    Spacer()
                    Button("Use it here") {
                        Task { if await app.setMyName(proposed) { app.account.forgetProposal() } }
                    }
                    .buttonStyle(Secondary())
                    Button("No thanks") { app.account.forgetProposal() }.buttonStyle(Secondary())
                }
            }
            ForEach(conflicts) { conflict in
                ConflictCard(conflict: conflict) { value in
                    conflict.field == "name" ? await app.setMyName(value.string ?? "")
                        : await app.setMyPicture(workspace.avatars.first { $0.avatar == value.string })
                }
            }
        }
        .disabled(!workspace.canWrite)
        .onAppear(perform: fill)
        // Only what someone typed is a decision. A name two devices disagree on isn't one.
        .onDisappear { if name != filled { save() } }
        .onChange(of: workspace.me?.name) { if name == filled { fill() } }
        .task(id: workspace.me?.conflicts) { conflicts = await workspace.profileConflicts() }
    }

    private var pictures: some View {
        HStack(spacing: Gap.inset) {
            picture(nil, label: "Initials without a color")
            ForEach(workspace.avatars) { choice in picture(choice, label: Words.tone(choice.color)) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Picture")
    }

    private func picture(_ choice: AvatarChoice?, label: String) -> some View {
        let on = workspace.me?.avatar == choice?.avatar
        return Button { Task { await app.setMyPicture(choice) } } label: {
            Circle().fill(choice.map { Palette.label($0.color) } ?? Palette.ink)
                .frame(width: 16, height: 16)
                .padding(4)
                .overlay(Circle().strokeBorder(on ? Palette.ink2 : Color.clear, lineWidth: 1.5))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(label)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func fill() {
        filled = workspace.me.map { $0.unnamed ? "" : $0.name } ?? ""
        name = filled
    }

    private func save() {
        let typed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !typed.isEmpty else { return fill() }
        Task {
            let saved = await app.setMyName(typed)
            if saved, name.trimmingCharacters(in: .whitespacesAndNewlines) == typed { fill() }
        }
    }
}

/// The way back from a page inside Settings.
private struct BackLink: View {
    let title: String
    /// Something on the page takes Escape first, such as a question.
    var isBlocked = false
    let back: () -> Void
    @Environment(\.look) private var look

    var body: some View {
        Button(action: back) {
            HStack(spacing: Gap.tight) {
                Image(systemName: "chevron.left").font(.system(size: 10, weight: .semibold))
                Text(title).font(look.ui(TypeSize.item))
            }
            .foregroundStyle(Palette.ink2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .keyboardShortcut(isBlocked ? nil : .cancelAction)
        .accessibilityLabel("Back to \(title)")
    }
}

// MARK: People

private struct PeoplePage: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let back: () -> Void
    @State private var removing: String?
    @State private var newKey = false
    @Environment(SyncUI.self) private var ui: SyncUI?
    @Environment(\.openWindow) private var openWindow
    @Environment(\.look) private var look

    private var sync: SyncModel { workspace.sync }
    private var status: SyncStatus? { sync.isShared ? sync.status : nil }
    private var owner: Bool { status?.owner == true && sync.isConnected }
    private var busy: Bool { sync.isBusy }

    var body: some View {
        BackLink(title: "Account", isBlocked: removing != nil, back: back)
        PaneSection("People in \(workspace.name)", footer: footer) {
            ForEach(workspace.people) { person in
                row(person)
                if removing == person.person { confirm(person) }
            }
            if owner {
                Button("Add a person…") {
                    ui?.addPerson()
                    openWindow(id: WindowID.sync)
                }
                .buttonStyle(Secondary()).disabled(busy)
            } else if let missing {
                HStack {
                    Note(text: missing.why)
                    Spacer()
                    Button(missing.act) { openWindow(id: WindowID.sync) }.buttonStyle(Secondary())
                }
            }
        }
        .animation(look.fade(FadeMs.feedback), value: removing)
    }

    /// What stands between this Mac and adding someone, if it is the one that can.
    private var missing: (why: String, act: String)? {
        guard app.canSync, workspace.settings?.sample != true else { return nil }
        if let status {
            return status.owner ? ("This Mac isn't connected to \(sync.server ?? "the server"), so nobody can be added or removed now.", "Show sync") : nil
        }
        return switch sync.state {
        case .blocked: ("Sync is paused, so nobody can be added now.", "Show sync")
        case .halted: ("Finish turning on sync to add people.", "Finish")
        case .on where sync.isUnfinished: ("Finish turning on sync to add people.", "Finish")
        case .on: ("Sync is off for \(workspace.name). Turn it on again to add people.", "Turn on sync")
        case .off: ("\(workspace.name) is only on this Mac. Turn on sync to add people.", "Turn on sync")
        case .unavailable, .reading: nil
        }
    }

    private var footer: String {
        let access = "Everyone here can see and change every issue in \(workspace.name). There are no roles."
        guard let status, !status.owner else { return access }
        return access + " Only \(status.members.first(where: \.owner)?.label ?? "the owner's device") can add or remove people."
    }

    private func devices(_ person: Person) -> [SyncStatus.Member] { status?.everyone.filter { $0.person == person.person } ?? [] }
    private func removable(_ person: Person) -> [String] {
        devices(person).filter { status?.canRemove($0) == true }.map(\.device)
    }

    private func row(_ person: Person) -> some View {
        let devices = devices(person)
        return HStack(spacing: Gap.panel) {
            Avatar(person: person, size: 26, assigned: false).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(person.name).font(look.ui(TypeSize.control, .medium)).lineLimit(1)
                Text(about(person, devices)).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            if owner {
                Button("Add a device") {
                    ui?.addDevice(for: person)
                    openWindow(id: WindowID.sync)
                }
                .buttonStyle(Secondary()).disabled(busy)
                .accessibilityLabel("Add a device for \(person.name)")
                if !person.me, !removable(person).isEmpty {
                    IconButton(icon: "trash", label: "Remove \(person.name)") { newKey = false; removing = person.person }.disabled(busy)
                }
            }
        }
    }

    private func about(_ person: Person, _ devices: [SyncStatus.Member]) -> String {
        guard status != nil else { return person.me ? "You" : person.active ? "" : "No device here any more" }
        let names = devices.map { device in
            let news = status.flatMap { SyncWords.underway(device, $0) }.map { " (\($0.lowercased()))" }
            return (device.label ?? "A device without a name") + (news ?? "")
        }.joined(separator: ", ")
        let what = devices.isEmpty ? "No device here any more. Their issues and comments stay." : names
        return person.me ? (names.isEmpty ? "You" : "You · \(names)") : what
    }

    private func confirm(_ person: Person) -> some View {
        ConfirmCard(title: "Remove \(person.name)?",
                    detail: "Their devices stop syncing and can't read new changes. The copy already on their devices stays there. Their issues and comments stay in \(workspace.name).",
                    keep: "Keep them", act: "Remove person",
                    option: ("Also replace the recovery key, if they may have it", $newKey), cancel: { removing = nil }) {
            let leaving = removable(person)
            removing = nil
            guard sync.remove(leaving, newKey: newKey) != nil else { return }
            openWindow(id: WindowID.sync)
        }
    }
}

// MARK: The account on Formola's service

private struct ServicePage: View {
    let app: AppModel
    let signIn: () -> Void
    let back: () -> Void
    @State private var note: String?
    @State private var closing = false
    @Environment(\.openWindow) private var openWindow
    /// Closing wants proof that it's really them, from minutes ago.
    @State private var stale = false
    @State private var working = false
    @Environment(\.look) private var look

    private var account: AccountModel { app.account }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            BackLink(title: "Account", isBlocked: closing, back: back)
            if let identity = account.signedIn {
                workspaces
                Button("Join a workspace…") { openWindow(id: WindowID.join) }.buttonStyle(Secondary())
                DisclosureGroup("Account code for live pairing") {
                    CopyBox(label: "Account code", text: identity.id, isCode: true)
                    Note(text: "Only share this with the owner when you’re comparing words on both devices.")
                }.font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
                sessions(identity)
                leaving(identity)
            } else {
                Note(text: note ?? "Your sign-in on this Mac ended. Sign in again under Account to see this.")
            }
            if let problem = account.problem { Note(text: SyncWords.failure(problem), color: Palette.signal) }
        }
        .task { await account.refresh() }
        .onChange(of: note) { if let note { announce(note) } }
    }

    @ViewBuilder private var workspaces: some View {
        PaneSection("Workspaces on Formola's server", footer: "The server knows them by number only. Names come from this Mac.") {
            if let found = account.facts?.workspaces {
                if found.isEmpty { Note(text: "None yet.", color: Palette.ink3) }
                let here = app.shared
                ForEach(found) { workspace in
                    SettingRow(icon: "square.stack", title: here[workspace.handle]?.name ?? "A workspace that isn't on this Mac",
                               detail: (workspace.owner ? "Yours" : "You're a member")
                                   + " · \(workspace.devices) \(workspace.devices == 1 ? "device" : "devices")"
                                   + (here[workspace.handle] != nil ? "" : workspace.owner
                                       ? ". From Join a workspace, copy a device request. Use Add a device on your other Mac. If every device is lost, use your recovery key."
                                       : ". Send the owner a device request from Join a workspace."))
                }
                ForEach(account.facts?.invitations ?? []) { invitation in
                    SettingRow(icon: "envelope", title: "An invitation is waiting",
                               detail: "Until \(SyncWords.when(Date(timeIntervalSince1970: Double(invitation.expires)))). Open the one you were sent in Join a workspace.")
                }
            } else { Working(text: "Asking Formola's server") }
        }
    }

    private func sessions(_ identity: AccountFacts.Identity) -> some View {
        PaneSection("Signed in") {
            ForEach(account.facts?.sessions ?? []) { session in
                SettingRow(icon: session.current == true ? "laptopcomputer" : "globe",
                           title: session.current == true ? "This Mac" : "Another device or browser",
                           detail: "Since \(SyncWords.when(Date(timeIntervalSince1970: Double(session.issued)))), until \(SyncWords.when(Date(timeIntervalSince1970: Double(session.expires))))") {
                    if session.current != true {
                        Button("Sign out") { Task { await account.end(session) } }.buttonStyle(Secondary())
                            .accessibilityLabel("Sign out the one from \(SyncWords.when(Date(timeIntervalSince1970: Double(session.issued))))")
                    }
                }
            }
            if account.facts?.sessions == nil {
                Note(text: "Until \(SyncWords.when(Date(timeIntervalSince1970: Double(identity.expires))))", color: Palette.ink3)
            }
        }
    }

    @ViewBuilder private func leaving(_ identity: AccountFacts.Identity) -> some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            HStack(spacing: Gap.control) {
                Button("Sign out on this Mac") { signOut(identity) }.buttonStyle(Secondary())
                Button("Close account…") { closing = true }.buttonStyle(Secondary())
            }
            .disabled(working)
            Note(text: "Signing out stops sync with Formola's server on this Mac until you sign in again. Your issues stay here, and the server keeps its encrypted copy. To keep a copy outside Formola too, export one first under Workspace.", color: Palette.ink3)
            if let note { Note(text: note, color: Palette.progress) }
            if stale {
                Button("Sign in again") {
                    (note, stale) = (nil, false)
                    signIn()
                }
                .buttonStyle(Secondary())
            }
            if closing {
                ConfirmCard(title: "Close your Formola account?",
                            detail: "You leave every workspace of other people on Formola's server, and every sign-in ends. Your issues stay on your devices. Copies on your own servers and in backups stay where they are. The server then erases what it had about you, which can take a few days.",
                            keep: "Keep it", act: "Close account", cancel: { closing = false }) {
                    closing = false
                    close()
                }
            }
        }
    }

    private func signOut(_ identity: AccountFacts.Identity) {
        working = true
        Task {
            let confirmed = await app.signOut()
            working = false
            switch confirmed {
            case true?: note = "You're signed out. Your issues stay on this Mac."
            case false?:
                note = "This Mac forgot the sign-in, but couldn't confirm it with the server. There it ends by itself \(SyncWords.when(Date(timeIntervalSince1970: Double(identity.expires)))). You can also end it from another device."
            case nil: note = "Nothing changed. Try again."
            }
        }
    }

    private func close() {
        working = true
        Task {
            let answer = await account.close()
            working = false
            note = answer.map(SyncWords.closure)
            stale = answer.map { !$0.closed && !$0.fresh && $0.owned == 0 && !$0.copies } ?? false
        }
    }
}
