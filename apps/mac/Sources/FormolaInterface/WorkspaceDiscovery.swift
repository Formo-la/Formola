import FormolaModel
import FormolaProcess
import SwiftUI

/// Settings and Join show the same directory. Before a key arrives the
/// encrypted workspace's name isn't available on this device.
struct KnownWorkspaces: View {
    let app: AppModel
    let found: [AccountFacts.Workspace]
    let select: (AccountFacts.Workspace) -> Void
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        let here = app.shared
        ForEach(Array(found.enumerated()), id: \.element.id) { index, workspace in
            let local = here[workspace.handle]
            let title = local?.name ?? (workspace.owner ? "Your workspace" : "Shared workspace")
                + (found.count == 1 ? "" : " \(index + 1)")
            let role = workspace.owner ? "Yours" : "You're a member"
            SettingRow(icon: "square.stack", title: title,
                       detail: "\(role) · \(workspace.devices) \(workspace.devices == 1 ? "device" : "devices")") {
                if let local {
                    Button("Open") {
                        Task { if await app.open(local) { openWindow(id: WindowID.list) } }
                    }.buttonStyle(Secondary()).accessibilityLabel("Open \(title)")
                } else {
                    Button("Add this Mac") { select(workspace) }
                        .buttonStyle(Secondary()).accessibilityLabel("Add this Mac to \(title)")
                }
            }
        }
    }
}

/// Entry points on a new Mac. Reading a pending invitation is local. Only
/// explicit acceptance or a check after that asks the invitation's server.
struct WorkspaceDiscovery: View {
    let app: AppModel
    let pending: PendingInvite?
    let busy: Bool
    let login: () -> Void
    let check: () -> Void
    let cancel: () -> Void
    let discover: (AccountFacts.Workspace) -> Void
    @State private var forget = false

    var body: some View {
        if let pending {
            VStack(alignment: .leading, spacing: Gap.control) {
                SlabTitle(text: pending.ready ? "Ready to open" : "Pending invitation")
                Note(text: pending.hosted ? "Formola's server" : pending.origin)
                Note(text: "The owner needs to approve this Mac in Sync. Check access to retry or open the workspace. You can quit and return here before \(Date(timeIntervalSince1970: Double(pending.expires)).formatted()).")
                HStack(spacing: Gap.control) {
                    Button(pending.ready ? "Open workspace" : "Check access", action: check).buttonStyle(Primary())
                    Button("Forget on this Mac…") { forget = true }.buttonStyle(Aside())
                }
                if forget {
                    ConfirmCard(title: "Forget on this Mac?",
                                detail: "Ask the owner to withdraw it. They can still grant access after you forget it here. If they already have, ask them to remove this device.",
                                keep: "Keep it", act: "Forget", cancel: { forget = false }) {
                        forget = false
                        cancel()
                    }
                }
            }.disabled(busy).padding(13).slab(Palette.panel, radius: 11)
        }
        if app.account.server != nil {
            if let account = app.account.signedIn {
                VStack(alignment: .leading, spacing: Gap.control) {
                    SlabTitle(text: account.login.map { "Workspaces for @\($0)" } ?? "Your workspaces")
                    if let found = app.account.facts?.workspaces {
                        if found.isEmpty { Note(text: "No synced workspaces yet. Open a private link from the owner to join one.") }
                        else {
                            KnownWorkspaces(app: app, found: found, select: discover)
                            Note(text: "Names stay encrypted until you open the workspace on this Mac.", color: Palette.ink3)
                        }
                    }
                    if let problem = app.account.problem { Note(text: SyncWords.failure(problem), color: Palette.signal) }
                    Button("Refresh workspaces") { Task { await app.account.refresh() } }.buttonStyle(Aside())
                }.disabled(busy)
            } else {
                Button("Sign in with GitHub", action: login).buttonStyle(Secondary()).disabled(busy)
            }
        }
    }
}

/// A URL may come from anywhere. Inspect it locally, then show its actual
/// destination and the identity the sender will see before contacting it.
struct AcceptInvitation: View {
    let app: AppModel
    @Bindable var draft: JoinDraft
    let hosted: Bool
    let origin: String
    let busy: Bool
    let problem: String?
    let back: () -> Void
    let accept: () -> Void

    private var compatible: Bool { hosted == app.account.server(at: origin).isHosted }
    private var needsLogin: Bool { hosted && app.account.signedIn == nil }

    var body: some View {
        FlowPage(title: "Accept this invitation?",
                 detail: "Continue only if the owner sent you this private link. The owner must approve this Mac before it can open the workspace.",
                 news: problem) {
            SlabTitle(text: "Where this Mac will connect")
            Note(text: hosted && compatible ? "Formola's server" : origin)
            if !compatible {
                Note(text: "This invitation is for another service. Use a build configured for that service.", color: Palette.signal)
            } else {
                if hosted, let login = app.account.signedIn?.login { Note(text: "Signed in as @\(login)") }
                SlabTitle(text: "Name of this Mac")
                Field(label: "Name of this Mac", text: $draft.device, prompt: app.deviceName)
                Note(text: "The owner sees this device name. Everyone in the workspace can see it once you join.", color: Palette.ink3)
                if let expires = draft.facts?.expires {
                    Note(text: "Expires \(Date(timeIntervalSince1970: Double(expires)).formatted()).", color: Palette.ink3)
                }
                PreviewNote()
            }
            if let problem { Note(text: problem, color: Palette.signal) }
        } actions: {
            Button("Back", action: back).buttonStyle(Secondary()).keyboardShortcut(.cancelAction).disabled(busy)
            Button(needsLogin ? "Sign in and accept" : "Accept invitation") {
                app.setDeviceName(draft.device)
                accept()
            }.buttonStyle(Primary()).disabled(!compatible || busy)
        }
        .onAppear {
            if draft.device.isEmpty { draft.device = app.deviceName }
            #if FORMOLA_DEVELOPMENT
            // The package check uses a synthetic destination and stops before consent.
            // No invitation or account data goes back to the launcher.
            if ProcessInfo.processInfo.environment["FORMOLA_INVITATION_SMOKE"] == "1",
               !hosted, origin == "https://smoke.invalid", draft.facts?.handle == String(repeating: "0", count: 64) {
                FileHandle.standardOutput.write(Data("Invitation review opened\n".utf8))
            }
            #endif
        }
    }
}
