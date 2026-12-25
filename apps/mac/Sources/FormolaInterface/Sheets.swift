import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Sheets for real choices. Each says what happens, where data goes and what is
/// unavailable in this build, and never reports a success the engine didn't confirm.
struct ToolSheetView: View {
    let sheet: ToolSheet
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look

    var body: some View {
        Group {
            switch sheet {
            case .startWork(let row): StartWorkSheet(row: row, workspace: workspace, done: dismiss)
            case .agent(let row): AgentSheet(row: row, done: dismiss)
            case .share(let row): ShareSheet(row: row, workspace: workspace, done: dismiss)
            case .delete(let row, let preview): DeleteSheet(row: row, preview: preview, workspace: workspace, done: dismiss)
            case .pickDue(let ids): DueSheet(ids: ids, workspace: workspace, done: dismiss)
            case .newLabel(let row): LabelSheet(row: row, workspace: workspace, done: dismiss)
            case .pending: PendingSheet(workspace: workspace, done: dismiss)
            }
        }
        .padding(20)
        .frame(width: 360)
        .background(Palette.panel)
    }

    private func dismiss() { ui.sheet = nil }
}

struct SheetTitle: View {
    @Environment(\.look) private var look
    let text: String
    var body: some View {
        Text(text).font(look.ui(TypeSize.body, .semibold)).foregroundStyle(Palette.ink).accessibilityAddTraits(.isHeader)
    }
}

struct Note: View {
    @Environment(\.look) private var look
    let text: String
    var color = Palette.ink2
    var body: some View {
        Text(text).font(look.ui(TypeSize.item)).foregroundStyle(color).fixedSize(horizontal: false, vertical: true)
    }
}

/// A note about something this build can't do yet. It shows until the person chooses
/// Don't show this again, which is remembered on this Mac.
struct OnceNote: View {
    let id: String
    let text: String
    @Environment(\.look) private var look
    @AppStorage("hiddenNotes") private var hidden = ""

    private var ids: [String] { hidden.split(separator: ",").map(String.init) }

    var body: some View {
        if !ids.contains(id) {
            VStack(alignment: .leading, spacing: Gap.inset) {
                Note(text: text, color: Palette.ink3)
                Button("Don't show this again") { hidden = (ids + [id]).joined(separator: ",") }
                    .buttonStyle(.plain).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3).underline()
            }
        }
    }
}

/// Says only what will change: an issue already in progress isn't moved again, and one
/// already yours isn't assigned again.
struct StartWorkSheet: View {
    let row: IssueRow
    let workspace: WorkspaceModel
    let done: () -> Void

    var body: some View {
        let change = workspace.startWorkChange(row)
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Start work on \(row.key)")
            Note(text: Words.startWork(row.key, change))
            OnceNote(id: "github-branch",
                     text: "Creating a branch needs GitHub. Connecting GitHub isn't available in this build yet.")
            HStack {
                Spacer()
                if change == .nothing {
                    Button("Close", action: done).buttonStyle(Secondary()).keyboardShortcut(.defaultAction)
                } else {
                    Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                    Button("Start work") {
                        done()
                        Task { await workspace.startWork(row) }
                    }
                    .buttonStyle(Primary())
                    .keyboardShortcut(.defaultAction)
                    .disabled(!workspace.canWrite || workspace.me == nil)
                }
            }
        }
    }
}

struct AgentSheet: View {
    let row: IssueRow
    let done: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Agent access for \(row.key)")
            Note(text: "This build can't send an agent.")
            Note(text: "Nothing was sent.", color: Palette.ink3)
            HStack {
                Spacer()
                Button("Close", action: done).buttonStyle(Secondary()).keyboardShortcut(.defaultAction)
            }
        }
    }
}

struct ShareSheet: View {
    let row: IssueRow
    let workspace: WorkspaceModel
    let done: () -> Void
    @Environment(\.look) private var look
    @State private var preview: CopyPreview?
    @State private var problem: String?
    @State private var copied: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Share \(row.key)")
            option("Copy link", detail: "People in this workspace can open it. Anyone who sees the link can see the workspace and issue IDs.") {
                copy(workspace.link(row), as: "Link copied")
            }
            .keyboardShortcut(.defaultAction)
            option("Copy as Markdown", detail: "The title, status, description and sub-issues as plain text.") {
                Task { await loadMarkdown() }
            }
            if let preview {
                ScrollView {
                    Text(preview.text).font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink2)
                        .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                }
                .frame(maxHeight: 140)
                .padding(8)
                .slab(Palette.floor, radius: 8)
                if preview.provisional { Note(text: "Some values need review. They're marked in the text.", color: Palette.progress) }
                Button("Copy this text") { copy(preview.text, as: "Markdown copied") }.buttonStyle(Secondary())
            }
            OnceNote(id: "publish", text: "Publishing a read-only copy isn't available in this build yet.")
            if let problem { Note(text: problem, color: Palette.signal) }
            if let copied { Note(text: copied, color: Palette.done).accessibilityAddTraits(.updatesFrequently) }
            HStack { Spacer(); Button("Done", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction) }
        }
    }

    private func option(_ title: String, detail: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                Text(detail).font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(10)
            .slab(Palette.raised, radius: 9)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func loadMarkdown() async {
        do {
            preview = try await workspace.markdown(row)
            problem = nil
        } catch {
            problem = Words.failure(error)
        }
    }

    /// Writes only after the person chose Copy.
    private func copy(_ text: String, as message: String) {
        NSPasteboard.general.clearContents()
        copied = NSPasteboard.general.setString(text, forType: .string) ? message : nil
        if copied == nil { problem = "Formola couldn't copy. Select the text and copy it yourself." }
    }
}

struct DeleteSheet: View {
    let row: IssueRow
    let preview: DeletePreview
    let workspace: WorkspaceModel
    let done: () -> Void

    /// The preview also lists comments; only issues are counted here.
    private var subIssues: [DeletePreview.Item] {
        preview.items.filter { $0.kind == "issue" && $0.target != row.issue }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: subIssues.isEmpty ? "Delete \(row.key)?"
                       : "Delete \(row.key) and \(subIssues.count) sub-issue\(subIssues.count == 1 ? "" : "s")\(preview.next == nil ? "" : " or more")?")
            Note(text: "It goes to Trash with its sub-issues and discussion. You can restore it from Trash for at least 30 days. Trash shows the date for each issue.")
            if !subIssues.isEmpty {
                Note(text: subIssues.compactMap(\.key).joined(separator: ", "), color: Palette.ink3)
            }
            HStack {
                Spacer()
                Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button("Delete") {
                    done()
                    Task { await workspace.delete(row, preview: preview) }
                }
                .buttonStyle(Secondary(danger: true))
                .keyboardShortcut(.defaultAction)
            }
        }
    }
}

struct DueSheet: View {
    let ids: [String]
    let workspace: WorkspaceModel
    let done: () -> Void
    @State private var date = Date()

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Due date")
            DatePicker("Due date", selection: $date, displayedComponents: .date)
                .datePickerStyle(.graphical)
                .labelsHidden()
            HStack {
                Spacer()
                Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button("Set due date") {
                    done()
                    Task { await workspace.setDue(date, for: ids) }
                }
                .buttonStyle(Primary())
                .keyboardShortcut(.defaultAction)
            }
        }
    }
}

struct LabelSheet: View {
    let row: IssueRow
    let workspace: WorkspaceModel
    let done: () -> Void
    @Environment(\.look) private var look
    @State private var name = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "New label for \(row.key)")
            TextField("Label", text: $name)
                .textFieldStyle(.plain).font(look.ui(TypeSize.control))
                .padding(.horizontal, 10).frame(height: 32).slab(Palette.floor, radius: 8)
                .onSubmit(add)
            HStack {
                Spacer()
                Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button("Add label", action: add).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
    }

    private func add() {
        let label = name.trimmingCharacters(in: .whitespaces)
        guard !label.isEmpty else { return }
        done()
        Task { await workspace.setLabel(label, on: true, for: row) }
    }
}

/// Changes whose reply was lost. Check first; send again only the identical change.
struct PendingSheet: View {
    let workspace: WorkspaceModel
    let done: () -> Void
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Changes to check")
            Note(text: "Formola couldn't confirm these. Check each one before sending it again.")
            ForEach(workspace.pending) { write in
                VStack(alignment: .leading, spacing: Gap.control) {
                    Text(write.summary).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
                    HStack(spacing: Gap.control) {
                        Button("Check again") { Task { await workspace.check(write.op) } }.buttonStyle(Secondary())
                        Button("Send again") { Task { await workspace.retry(write.op) } }.buttonStyle(Secondary())
                            .disabled(!workspace.absent.contains(write.op))
                            .help(workspace.absent.contains(write.op) ? "Send the same change once more" : "Check again first")
                        Button("Forget") { workspace.forget(write.op) }.buttonStyle(Secondary(danger: true))
                    }
                }
                .padding(10)
                .slab(Palette.raised, radius: 9)
            }
            if workspace.pending.isEmpty { Note(text: "Nothing left to check.") }
            if workspace.disconnected { Note(text: "Formola's helper stopped. Reopen the workspace to check these.", color: Palette.progress) }
            HStack { Spacer(); Button("Done", action: done).buttonStyle(Secondary()).keyboardShortcut(.defaultAction) }
        }
    }
}
