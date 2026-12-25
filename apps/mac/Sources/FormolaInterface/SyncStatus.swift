import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Which page of the sync window another window asked for, and whom an invitation is for.
@MainActor @Observable
final class SyncUI {
    enum Page: Equatable {
        case overview
        /// Setting up once more, for a group that ended.
        case server
        /// Going on alone with everything this Mac has.
        case leave
        /// Turning sync off for every device.
        case end
        case person
        /// Another device for someone who is already here.
        case device(String)
    }
    struct Invitee: Equatable {
        /// Nil for someone new.
        let person: String?
        let name: String
        let account: String?
        var request: String? = nil
        /// Where all that was filled in.
        var page: Page { person.map(Page.device) ?? .person }
    }
    var page = Page.overview
    /// The workspace selected in Settings for the Join window.
    var discover: AccountFacts.Workspace?
    /// Bounded, in-memory delivery from the app's URL handler to the Join window.
    /// No parsing or network request. The worker inspects it on this Mac first.
    var incoming: URL?

    static func isInvitation(_ text: String) -> Bool {
        text.utf8.count <= 6144 && text.hasPrefix("formola://invite/v1#")
    }

    func receive(_ url: URL) -> Bool {
        guard incoming == nil, Self.isInvitation(url.absoluteString) else { return false }
        incoming = url
        return true
    }

    /// Transient selection, shared only by Settings and its entry points.
    var settingsTab = "general"
    /// Kept while its invitation is open, so a new one can be made after it ran out.
    var invitee: Invitee?

    func invite(_ sync: SyncModel) {
        guard let invitee else { return }
        _ = sync.add(person: invitee.person, name: invitee.name, account: invitee.account, request: invitee.request)
    }

    /// Another try for the same person. When the service refused their account code before
    /// there was an invitation, the code is what has to change.
    func inviteAgain(after run: SyncRun, to sync: SyncModel) {
        if let invitee, invitee.request != nil { page = invitee.page; return }
        guard !run.invited, let invitee, invitee.account != nil else { return invite(sync) }
        page = invitee.page
    }

    func addPerson() {
        invitee = nil
        page = .person
    }

    func addDevice(for person: Person) {
        invitee = nil
        page = .device(person.person)
    }
}

/// Where edits are, as a color. The words beside it always say the same.
struct SyncDot: View {
    let tone: SyncGlance.Tone
    @Environment(\.look) private var look

    var body: some View {
        if tone == .working, !look.reduceMotion {
            dot.phaseAnimator([1, 0.35]) { view, opacity in view.opacity(opacity) } animation: { _ in .easeInOut(duration: 0.7) }
        } else {
            dot
        }
    }

    private var dot: some View {
        Circle().fill(color).frame(width: 6, height: 6).accessibilityHidden(true)
    }

    private var color: Color {
        switch tone {
        case .quiet: Palette.ink3
        case .still: Palette.ink2
        case .waiting: Palette.progress
        case .working: Palette.review
        case .good: Palette.done
        case .attention: Palette.signal
        }
    }
}

/// The foot of the list: where this workspace's edits are, nothing unchecked. It opens to
/// say more and to offer the one thing that helps.
struct SyncFooter: View {
    let workspace: WorkspaceModel
    let open: (String) -> Void
    @State private var shown = false

    var body: some View {
        let glance = workspace.sync.glance
        Button { shown.toggle() } label: {
            HStack(spacing: 7) {
                SyncDot(tone: glance.tone)
                Text(glance.text).lineLimit(1).truncationMode(.tail)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(glance.detail)
        .accessibilityLabel(glance.text)
        .accessibilityHint("Says where your edits are")
        // Nobody looks at the foot of a list all day.
        .onChange(of: glance.tone == .attention ? glance.text : nil) { _, news in if let news { announce(news) } }
        .popover(isPresented: $shown, arrowEdge: .bottom) {
            SyncPopover(workspace: workspace, open: open) { shown = false }
        }
    }
}

struct SyncPopover: View {
    let workspace: WorkspaceModel
    let open: (String) -> Void
    let close: () -> Void
    @Environment(\.look) private var look
    @Environment(\.openWindow) private var openWindow
    @Environment(SyncUI.self) private var ui: SyncUI?
    @State private var changes: [WaitingChange] = []

    private var sync: SyncModel { workspace.sync }

    var body: some View {
        let glance = sync.glance
        VStack(alignment: .leading, spacing: Gap.control) {
            HStack(spacing: Gap.control) {
                SyncDot(tone: glance.tone)
                Text(glance.text).font(look.ui(TypeSize.control, .semibold)).foregroundStyle(Palette.ink)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .accessibilityAddTraits(.isHeader)
            Note(text: glance.detail)
            if sync.status?.retired == false {
                Palette.line2.frame(height: 1).padding(.vertical, 2)
                if let server = glance.server { fact("Server", server) }
                fact("Last checked", sync.checked.map { SyncWords.when($0) } ?? "Never")
                fact("Waiting to send", sync.waiting == 0 ? "None" : SyncWords.changes(sync.waiting))
                let shown = changes.prefix(5)
                ForEach(shown) { change in
                    Text(SyncWords.waiting(change)).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3).lineLimit(1)
                }
                if !shown.isEmpty, sync.waiting > shown.count {
                    Text("and \(sync.waiting - shown.count) more").font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                }
            }
            HStack(spacing: Gap.control) {
                if let action = glance.action {
                    Button(action.title) { act(action) }.buttonStyle(Secondary())
                }
                if sync.isSetUp {
                    Button("Sync settings") { show(.overview) }.buttonStyle(.plain)
                        .font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2)
                }
            }
            .padding(.top, 2)
        }
        .padding(14)
        .frame(width: 290, alignment: .leading)
        .background(Palette.panel)
        .task(id: sync.waiting) { changes = sync.waiting == 0 ? [] : await sync.waitingChanges() }
    }

    private func fact(_ name: String, _ value: String) -> some View {
        HStack {
            Text(name).foregroundStyle(Palette.ink2)
            Spacer()
            Text(value).foregroundStyle(Palette.ink3).lineLimit(1)
        }
        .font(look.ui(TypeSize.label))
        .accessibilityElement(children: .combine)
    }

    private func act(_ action: SyncGlance.Action) {
        if case .open(let issue) = action {
            close()
            return open(issue)
        }
        guard !sync.perform(action) else { return }
        show(action == .separate ? .leave : action == .turnOff ? .end : .overview)
        switch action {
        case .reviewRecipients: _ = sync.reviewRecipients()
        case .finishChange: _ = sync.finish()
        case .newKey: _ = sync.newKey()
        default: break
        }
    }

    private func show(_ page: SyncUI.Page) {
        close()
        ui?.page = page
        openWindow(id: WindowID.sync)
    }
}
