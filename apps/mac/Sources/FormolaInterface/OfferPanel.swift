import FormolaModel
import FormolaProcess
import SwiftUI

/// Only the invitation travels through a sharing service. The owner reviews
/// the actual device here, even when the same account is signed in there.
struct OfferPanel: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let status: SyncStatus
    let offer: SyncStatus.Offer
    @Environment(\.scenePhase) private var phase
    @Environment(\.look) private var look
    @State private var cancelling = false
    @State private var working = false
    @State private var news: String?

    private var sync: SyncModel { workspace.sync }
    private var mine: Bool { offer.person != nil && offer.person == workspace.me?.person }
    private var deadline: String { Date(timeIntervalSince1970: Double(offer.expires)).formatted() }
    private var disabled: Bool { working || sync.isBusy || !sync.isConnected }

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            SlabTitle(text: mine ? "Your other device" : "Invitation for \(offer.name)")
            switch offer.state {
            case .opening:
                Note(text: "This invitation hasn’t reached the server yet.")
            case .waiting:
                if let link = offer.link {
                    Note(text: mine
                         ? "Open this private link on your other Mac. Then come back here to approve that device."
                         : "Share this private link with \(offer.name) only. Come back to Sync to approve their device after they accept.")
                    sharing(link)
                    Note(text: "The link expires \(deadline). Either Mac can quit between steps.", color: Palette.ink3)
                }
            case .review:
                Note(text: "\(offer.label ?? "A new device") wants to join as \(offer.name). You decide whether it gets access.")
                Button("Review device…") { _ = sync.reviewOffer() }.buttonStyle(Primary()).disabled(disabled)
            case .delivery:
                Note(text: "Access was granted. Finish sending the invitation so the new device can open this workspace.")
            case .sent:
                Note(text: "Access was sent. On the new Mac, return to Join a Workspace to open it.")
            case .expired:
                Note(text: "This link expired. Devices that already joined still have access.")
                Button("Dismiss expired invitation") { Task { await change(.withdraw) } }
                    .buttonStyle(Aside()).disabled(disabled)
            }
            controls
            if let news { Note(text: news, color: Palette.ink2) }
        }
        .padding(13).frame(maxWidth: .infinity, alignment: .leading)
        .slab(Palette.panel, radius: 11)
        .task { await checkWhenVisible() }
        .onChange(of: phase) { if phase == .active { Task { await checkWhenVisible() } } }
        .onChange(of: news) { if let news { announce(news) } }
    }

    @ViewBuilder private func sharing(_ link: String) -> some View {
        if mine, let handoff = app.personalHandoff, let account = status.account, app.account.signedIn?.id == account {
            Note(text: "If both Macs use the same Apple account, you can share this link through iCloud Keychain. An encrypted backup may include it.", color: Palette.ink3)
            Button("Send through iCloud Keychain") {
                working = true
                Task {
                    let saved = await handoff.offer(link: link, expires: offer.expires, account: account,
                                                    origin: status.origin, handle: status.handle)
                    news = saved ? "Saved on this Mac. If iCloud Keychain is on, sign in and choose the workspace on the other Mac. It may take a moment to appear."
                                 : "Keychain sharing is unavailable. Use AirDrop or scan the code instead."
                    working = false
                }
            }.buttonStyle(Secondary()).disabled(disabled)
        }
        HStack(spacing: Gap.control) {
            if let url = URL(string: link) {
                ShareLink(item: url) { Label("Share link", systemImage: "square.and.arrow.up") }.buttonStyle(Secondary())
            }
            CopyButton(title: "Copy invitation link", text: link, secret: true)
        }
        DisclosureGroup("Show code to scan") {
            QRCode(text: link, size: 220)
            Note(text: "On the other Mac, choose Join a Workspace and read it with the camera.")
        }.font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
    }

    @ViewBuilder private var controls: some View {
        HStack(spacing: Gap.control) {
            if [.opening, .waiting, .delivery].contains(offer.state) {
                Button(offer.state == .waiting ? "Check for acceptance" : "Try again") {
                    Task { await change(.check) }
                }.buttonStyle(Secondary())
            }
            if [.opening, .waiting, .review].contains(offer.state) {
                Button("Withdraw invitation…") { cancelling = true }.buttonStyle(Aside())
            }
        }.disabled(disabled)
        if cancelling {
            ConfirmCard(title: "Withdraw this invitation?", detail: "The link will stop working. Nobody loses access they already have.",
                        keep: "Keep it", act: "Withdraw", cancel: { cancelling = false }) {
                cancelling = false
                Task { await change(.withdraw) }
            }.disabled(disabled)
        }
    }

    private func checkWhenVisible() async {
        if [.sent, .expired].contains(offer.state) { await clearHandoff(); return }
        guard !disabled, !status.paused, [.opening, .waiting, .delivery].contains(offer.state) else { return }
        await change(.visible)
    }

    private func clearHandoff() async {
        guard mine, let account = status.account, app.account.signedIn?.id == account else { return }
        await app.personalHandoff?.forget(expires: offer.expires, account: account, origin: status.origin, handle: status.handle)
    }

    private enum Update { case visible, check, withdraw }

    private func change(_ action: Update) async {
        guard !disabled else { return }
        working = true
        defer { working = false }
        let failure = action == .withdraw ? await sync.closeOffer() : await sync.refreshOffer()
        if let failure { news = SyncWords.failure(failure) }
        else if action == .withdraw { await clearHandoff() }
        else if sync.status?.offer?.state != .waiting { news = nil }
        else if action == .check { news = "No one has accepted yet." }
    }
}
