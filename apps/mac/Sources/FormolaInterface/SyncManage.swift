import FormolaModel
import FormolaProcess
import SwiftUI

// MARK: Letting someone in

/// A private link lets the recipient ask to join. The owner grants access later.
struct InvitePage: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let ui: SyncUI
    let status: SyncStatus
    @State private var mine = ""
    @State private var name = ""
    @State private var account = ""
    @State private var request = ""
    @State private var live = false
    @State private var advanced = false
    @State private var problem: String?
    @State private var saving = false
    @State private var superseding = false
    private var outstanding: Bool {
        guard let offer = status.offer else { return false }
        return ![.sent, .expired].contains(offer.state)
    }
    @Environment(\.look) private var look

    private var known: Person? {
        if case .device(let person) = ui.page { return workspace.people.first { $0.person == person } }
        return nil
    }
    private var needsMyName: Bool { known?.me != true && workspace.me?.unnamed == true }
    private var needsCode: Bool { status.hosted && known?.me != true }

    var body: some View {
        FlowPage(title: known.map { "Add a device for \($0.name)" } ?? "Add a person to \(workspace.name)",
                 detail: "The device gets a full copy, including Trash, and can change issues. Only this Mac can add devices.",
                 news: problem) {
            if outstanding {
                Note(text: "An invitation is still open. Go back to Sync and finish or withdraw it first.", color: Palette.progress)
            }
            if needsMyName {
                field("Your name", $mine, "How others see you in \(workspace.name)", first: true)
            }
            if known == nil { field("Their name", $name, "Ada", first: !needsMyName) }
            if !advanced {
                Note(text: known?.me == true
                     ? "Open the invitation on your other Mac. Return here to approve that device when you’re ready."
                     : "Share a private link. They can accept later, even when this Mac is offline. You’ll approve their device here before they get access.")
                if let known, !known.active {
                    Note(text: "This person has no active device. Check their identity before restoring access.", color: Palette.progress)
                }
                Button("Other ways to pair") { advanced = true }.buttonStyle(Aside())
            } else if !live {
                Note(text: "On the other Mac, open Join a Workspace and copy a device request. Ask for it in a private conversation where you know who’s replying.")
                field("Device request", $request, "Paste the request", mono: true, first: !needsMyName && known != nil)
                if let known, !known.active {
                    Note(text: "This person has no active device. Confirm their identity directly before restoring access.", color: Palette.progress)
                }
                Button("Pair live instead") { live = true }.buttonStyle(Aside())
            } else if needsCode {
                field("Their account code", $account, "", mono: true, first: !needsMyName && known != nil)
                Note(text: "They sign in with GitHub in Formola and read it to you from Settings, under Account.", color: Palette.ink3)
            }
            if live { Note(text: "Keep both devices nearby to compare six words.") }
            if let problem { Note(text: problem, color: Palette.signal) }
        } actions: {
            Button("Back") { ui.page = .overview }.buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
            Button(!advanced ? "Create invitation link" : live ? "Make invitation" : "Review access") { invite() }.buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                .disabled(!ready || saving)
        }
        .confirmationDialog("Replace the last invitation?", isPresented: $superseding) {
            Button("Continue") { makeInvitation() }
        } message: { Text("If the previous device hasn’t opened the workspace yet, another membership change can keep it from joining. Check that it’s in first.") }
        // An earlier try is still here, so only what was wrong with it needs typing.
        .onAppear {
            guard let earlier = ui.invitee, earlier.page == ui.page else { return }
            advanced = true
            live = earlier.request == nil
            request = earlier.request ?? ""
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
        !outstanding && (known != nil || filled(name)) && (!needsMyName || filled(mine)) && (!advanced || (live ? (!needsCode || filled(account)) : filled(request)))
    }

    private func invite() {
        guard ready, !saving else { return }
        if status.offer?.state == .sent { superseding = true }
        else { makeInvitation() }
    }

    private func makeInvitation() {
        guard ready, !saving else { return }
        saving = true
        Task {
            defer { saving = false }
            if needsMyName, await !app.setMyName(mine) {
                problem = "Your name couldn't be saved. Try again."
                return
            }
            if !advanced {
                if let failure = await workspace.sync.offer(person: known?.person, name: known?.name ?? name) {
                    problem = SyncWords.failure(failure)
                } else { ui.page = .overview }
                return
            }
            ui.invitee = SyncUI.Invitee(person: known?.person, name: known?.name ?? name, account: live && needsCode ? account : nil,
                                           request: live ? nil : request.trimmingCharacters(in: .whitespacesAndNewlines))
            ui.invite(workspace.sync)
        }
    }
}

// MARK: Once it syncs

struct ManagePage: View {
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
                // The line above offered it, so the question stands right below.
                if ui.page == .end { ending { ui.page = .overview } }
                if status.owner, let offer = status.offer, !status.unlinked {
                    OfferPanel(app: app, workspace: workspace, status: status, offer: offer)
                        .id(offer.expires)
                }
                if !isOut { devices }
                if let link = status.privateInvitation,
                   let recipient = status.members.first(where: { $0.device == status.invitedDevice }) {
                    DisclosureGroup("Invitation for " + (recipient.label ?? "the new device")) {
                        ShareInvitation(link: link)
                    }.font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
                }
                thisMac
                if status.owner {
                    if status.rotationPending || status.keyLost { recoveryKey }
                    else {
                        DisclosureGroup("Recovery key") { recoveryKey }
                            .font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
                    }
                }
            }
            .padding(.horizontal, 22).padding(.vertical, 18)
        }
        .animation(look.fade(FadeMs.feedback), value: asking)
        .animation(look.fade(FadeMs.feedback), value: ui.page)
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
            // Its question stands right below, with a button of the same name.
            if let action = glance.action, action != .turnOff || ui.page != .end {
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
        case .turnOff: (asking, ui.page) = (nil, .end)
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
                    Button("Add a device") { if let me = workspace.me { ui.addDevice(for: me) } }.buttonStyle(Secondary())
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
            if status.owner, status.canRemove(member) {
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
         SyncWords.underway(member, status)].compactMap { $0 }.joined(separator: " · ")
    }

    // MARK: The recovery key

    private var recoveryKey: some View {
        // A new key is saved and waits. Another one would leave that file worthless.
        let isWaiting = status.rotationPending && !status.stopped
        return VStack(alignment: .leading, spacing: Gap.control) {
            SlabTitle(text: "Recovery key")
            VStack(alignment: .leading, spacing: Gap.section) {
                Note(text: isWaiting
                     ? "The new key you saved isn't in use yet. " + (status.keyLost ? "Keep its file and choose Finish." : "Keep both files until it is.")
                     : status.keyLost
                     ? "The file of the current key is lost, so nobody can open the encrypted copy of \(workspace.name) if every device is gone. Make a new one."
                     : SyncWords.key(workspace.name, hosted: status.hosted) + (status.publishedSeconds.map {
                         " It was last finished \(SyncWords.when(Date(timeIntervalSince1970: Double($0)))). Edits after that aren't in it."
                     } ?? " This Mac hasn't confirmed one yet."))
                HStack(spacing: Gap.control) {
                    if isWaiting {
                        Button("Finish…") { _ = sync.finish() }.buttonStyle(Secondary()).disabled(!sync.isConnected)
                            .accessibilityLabel("Finish changing the recovery key")
                    } else if status.keyLost {
                        Button("Make a new key…") { _ = sync.newKey() }.buttonStyle(Secondary()).disabled(!sync.isConnected)
                    }
                    if !status.keyLost {
                        Button("Check a key…") { _ = sync.checkKey() }.buttonStyle(Secondary())
                    }
                    if !status.keyLost, !isWaiting {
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
                DisclosureGroup("Sync details") {
                    fact("Server", status.hosted ? server : status.origin)
                    fact("Last checked", sync.checked.map { SyncWords.when($0) } ?? "Never")
                    WaitingList(sync: sync)
                }.font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
            }
            .padding(13).slab(Palette.panel, radius: 11)
            if !isOut { leaving }
        }
    }

    private var pause: some View {
        SettingSwitch(title: "Pause sync", detail: "Edits stay on this Mac and send when you resume.",
                      isOn: Binding(get: { status.paused }, set: { on in Task { await sync.setPaused(on) } }))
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
                Button("Turn off sync…") { (asking, ui.page) = (.end, .overview) }.buttonStyle(Secondary()).disabled(!sync.canTurnOff)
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
        case .end: ending { asking = nil }
        case .remove, nil: EmptyView()
        }
    }

    private func ending(_ close: @escaping () -> Void) -> some View {
        ConfirmCard(title: "Turn off sync for every device?",
                    detail: "Each device keeps its own full copy of \(workspace.name) and gets nothing more from the others. The encrypted copy on \(server) is no longer handed out, so your recovery key opens nothing there any more. Edits other devices haven't sent stay on them."
                        + (status.unlinked ? " What was written on this Mac since you disconnected it stays here." : ""),
                    keep: "Keep syncing", act: "Turn off sync", cancel: close) {
            close()
            _ = sync.end()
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


struct ShareInvitation: View {
    let link: String
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.inset) {
            Button(copied ? "Copied" : "Copy invitation link") {
                Pasteboard.copy(link, secret: true)
                copied = true
                announce("Invitation copied")
            }.buttonStyle(Secondary())
            Note(text: "Reply in the same private conversation. On the requesting Mac, paste the link in Join a Workspace. Another membership change can replace it.")
        }.onChange(of: link) { copied = false }
    }
}
