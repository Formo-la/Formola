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
        ui.invitee = nil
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
        } else if let run = followed, run.outcome == .done, run.isInvitation, run.route == .privateReply,
                  let link = sync.status?.privateInvitation {
            FlowPage(title: "Send the invitation", detail: "The device now has access. It can open this workspace even when you’re offline.") {
                ShareInvitation(link: link)
            } actions: {
                Button("Done") { close(run) }.buttonStyle(Primary()).keyboardShortcut(.defaultAction)
            }
        } else if let run = followed {
            VStack(spacing: 0) {
                if run.purpose == .turnOn { steps(run.isSending ? 3 : 2) }
                RunView(run: run, name: workspace.name, handle: sync.status?.handle, origin: sync.status?.origin,
                        person: name(of:), me: workspace.me?.person, isNew: sync.isNew, close: { close(run) },
                        again: run.isInvitation && run.route != .invitation ? { close(run); ui.inviteAgain(after: run, to: sync) } : nil,
                        leave: { close(run); ui.page = .leave })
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
                case .overview, .server, .leave, .end:
                    ManagePage(app: app, workspace: workspace, ui: ui, status: status, signIn: startSignIn)
                }
            case .blocked(let failure): blocked(failure)
            }
        }
    }

    private func steps(_ step: Int) -> some View {
        // Choose a destination, keep the key, send the first copy. An optional server
        // address belongs to the first decision, even when it has its own page.
        StepBar(step: step, steps: 3).padding(.horizontal, 22).padding(.top, Gap.section)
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
            steps(1)
            if ui.page == .server || startingOver {
                ServerPage(app: app, name: workspace.name, back: { back() }) { server in
                    if case .hosted = server, app.account.signedIn == nil { startSignIn() } else { turnOn(server) }
                }
            } else {
                BeforeSyncPage(app: app, name: workspace.name, next: { ui.page = .server }) {
                    guard let server = app.account.server else { return }
                    if app.account.signedIn == nil { startSignIn() } else { turnOn(server) }
                }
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
                 detail: SyncWords.failure(failure) + " Your issues stay on this Mac and you can go on working.",
                 news: SyncWords.failure(failure)) {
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
