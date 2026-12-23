import FormolaModel
import SwiftUI

/// Deleted issues, restorable until they are purged.
struct TrashWindow: View {
    let app: AppModel
    @Environment(\.look) private var look
    @State private var rows: [IssueRow] = []
    @State private var problem: String?
    @State private var loading = true

    private var kept: [KeptIssue] { app.workspace?.kept ?? [] }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Trash").font(look.ui(TypeSize.body, .semibold)).foregroundStyle(Palette.ink)
                .padding(.horizontal, 18).padding(.vertical, 14)
                .accessibilityAddTraits(.isHeader)
            if let problem { Text(problem).foregroundStyle(Palette.signal).padding(.horizontal, 18) }
            if !loading, rows.isEmpty, kept.isEmpty, problem == nil {
                Quiet(text: "Trash is empty.")
            } else {
                Scroll {
                    VStack(spacing: 1) {
                        ForEach(kept) { lost in
                            if let workspace = app.workspace { KeptCard(workspace: workspace, lost: lost) }
                        }
                        .padding(.horizontal, 10).padding(.bottom, Gap.panel)
                        ForEach(rows) { row in
                            HStack(spacing: Gap.row) {
                                StatusMark(status: row.state)
                                VStack(alignment: .leading, spacing: 2) {
                                    HStack(spacing: 7) {
                                        Text(row.key).font(look.mono(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                                        Text(row.title).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink).lineLimit(1)
                                    }
                                    Text(Self.recovery(row.recovery)).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                                }
                                Spacer()
                                Button("Restore") { Task { await restore(row) } }.buttonStyle(Secondary())
                                    .disabled(app.workspace?.canWrite != true || row.recovery?.restorable == false)
                            }
                            .padding(.horizontal, 10)
                            .frame(minHeight: 44)
                            .accessibilityElement(children: .combine)
                        }
                    }
                    .padding(.horizontal, 8)
                }
            }
            if app.workspace?.trashPartial == true {
                Text("Showing the most recent 1,000 deleted issues.").font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 18)
            }
            Text("Restoring brings back the issue with its sub-issues and discussion. Issues in Trash can be removed for good after the date shown.")
                .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                .padding(.horizontal, 18).padding(.vertical, 14)
        }
        .workspaceFrame(WindowSize.trash, minimumHeight: 360)
        .background(Palette.floor)
        .task(id: app.workspace?.viewSequence) { await load() }
    }

    /// The earliest purge time is a lower bound, so it is never stated as a deadline.
    static func recovery(_ recovery: Recovery?) -> String {
        guard let recovery else { return "" }
        var parts: [String] = []
        if let deleted = recovery.deleted { parts.append("Deleted \(deleted.formatted(.dateTime.month(.abbreviated).day()))") }
        if !recovery.restorable { parts.append("Needs review before it can be restored") }
        else if recovery.retentionPending || recovery.eligible == nil { parts.append("How long it's kept is not known yet") }
        else if let eligible = recovery.eligible {
            parts.append("Kept at least until \(eligible.formatted(.dateTime.month(.abbreviated).day()))")
        }
        return parts.joined(separator: ". ")
    }

    private func load() async {
        guard let workspace = app.workspace else { return }
        do {
            rows = try await workspace.trash()
            problem = nil
        } catch {
            problem = Words.failure(error)
        }
        loading = false
    }

    private func restore(_ row: IssueRow) async {
        guard let workspace = app.workspace else { return }
        if await workspace.restore(row) { await load() }
    }
}

/// Text someone wrote here about something that was deleted for good meanwhile. It can't go
/// back where it was, so they choose what becomes of it.
private struct KeptCard: View {
    let workspace: WorkspaceModel
    let lost: KeptIssue
    @State private var asking = false
    @State private var working = false
    @Environment(\.look) private var look

    private var texts: [String] { ([lost.body ?? ""] + lost.comments).filter { !$0.isEmpty } }

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.row) {
            VStack(alignment: .leading, spacing: Gap.tight) {
                HStack(spacing: 7) {
                    Text(lost.key).font(look.mono(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    // Its title can be gone for good as well.
                    if lost.title != lost.key {
                        Text(lost.title).font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink).lineLimit(1)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
                Note(text: lost.isHere
                     ? "Your comments here were deleted for good. Only this Mac has what you wrote last."
                     : "It was deleted for good. Only this Mac has what you wrote here last.")
            }
            ForEach(Array(texts.enumerated()), id: \.offset) { _, text in
                Text(text).font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2).lineLimit(4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 10).padding(.vertical, Gap.control)
                    .slab(Palette.floor, radius: 8)
            }
            HStack(spacing: Gap.control) {
                Button("Throw away…") { asking = true }.buttonStyle(Secondary())
                Spacer()
                CopyButton(title: "Copy text", text: lost.text)
                Button(lost.isHere ? "Add them again" : "Make a new issue") {
                    working = true
                    Task {
                        await workspace.reuse(lost)
                        working = false
                    }
                }
                .buttonStyle(Primary()).disabled(working || !workspace.canWrite)
            }
            if asking {
                ConfirmCard(title: "Throw this text away?", detail: "Only this Mac has it, so it's gone for good then.",
                            keep: "Keep it", act: "Throw away", cancel: { asking = false }) {
                    asking = false
                    Task { await workspace.discard(lost) }
                }
            }
        }
        .padding(13)
        .slab(Palette.panel, radius: 12)
        .animation(look.fade(FadeMs.feedback), value: asking)
    }
}
