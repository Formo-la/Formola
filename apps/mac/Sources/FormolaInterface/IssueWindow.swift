import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

struct IssueTargetKey: FocusedValueKey { typealias Value = String }

extension FocusedValues {
    /// The issue whose window is key, so menu commands act on it.
    var issueTarget: String? {
        get { self[IssueTargetKey.self] }
        set { self[IssueTargetKey.self] = newValue }
    }
}

/// The document window: one issue at a time, with open issues as tabs along the bottom.
struct IssueWindow: View {
    let app: AppModel
    let ui: ListUI
    @Environment(\.look) private var look

    var body: some View {
        Group {
            if let workspace = app.workspace, let document = workspace.documents.first(where: { $0.id == workspace.activeDocument }) {
                VStack(spacing: 0) {
                    titleBar(document, workspace)
                    DocumentView(document: document, workspace: workspace)
                        .id(document.id)
                    TabBar(workspace: workspace, active: document)
                }
                .navigationTitle(document.key)
                .focusedSceneValue(\.issueTarget, document.id)
                .sheet(item: Binding(get: { ui.sheet }, set: { ui.sheet = $0 })) { sheet in
                    ToolSheetView(sheet: sheet, workspace: workspace, ui: ui)
                }
                .onDisappear {
                    Task { for document in workspace.documents { await document.finish() } }
                }
            } else {
                Quiet(text: "Open an issue from the list. Select it and press Return.")
            }
        }
        .frame(minWidth: 520, idealWidth: 720, maxWidth: .infinity, minHeight: 420, idealHeight: 640, maxHeight: .infinity)
        .ignoresSafeArea(edges: .top)
        .background(Palette.floor)
    }

    private func titleBar(_ document: IssueDocument, _ workspace: WorkspaceModel) -> some View {
        ZStack {
            HStack(spacing: 6) {
                FMark(size: 13, color: Palette.ink3)
                Text(document.key).font(look.mono(12)).foregroundStyle(Palette.ink2)
            }
            .accessibilityElement(children: .combine)
            HStack(spacing: 8) {
                Spacer()
                if let row = document.detail?.row {
                    Button { ui.sheet = .share(row) } label: {
                        Label("Share", systemImage: "square.and.arrow.up").font(look.ui(12, .medium))
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(Palette.ink2)
                    .help("Share  ⌘L")
                }
            }
            .padding(.trailing, 12)
        }
        .frame(height: 30)
        .overlay(alignment: .bottom) { Palette.line.frame(height: 1) }
    }
}

struct DocumentView: View {
    @Bindable var document: IssueDocument
    let workspace: WorkspaceModel
    @Environment(\.look) private var look

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                if let failure = document.failure {
                    Text(failure).font(look.ui(13)).foregroundStyle(Palette.signal)
                    Button("Try again") { Task { await document.load() } }.buttonStyle(Secondary())
                }
                if let detail = document.detail {
                    FormulaLine(detail: detail, workspace: workspace)
                    NativeText(text: $document.title, font: look.nsFont(24, .semibold), placeholder: "Issue title",
                               singleLine: true, label: "Title", editable: workspace.canWrite,
                               onEdit: { document.edit(.title, composing: $0) },
                               onCommit: { trigger in Task { await document.commit(.title, trigger) } },
                               onEscape: { Task { await document.escape(.title) } })
                    recovery(detail)
                    NativeText(text: $document.body, font: look.nsFont(15), color: NSColor(Palette.ink2),
                               placeholder: "Add a description", label: "Description", editable: workspace.canWrite,
                               onEdit: { document.edit(.body, composing: $0) },
                               onCommit: { trigger in Task { await document.commit(.body, trigger) } },
                               onEscape: { Task { await document.escape(.body) } })
                    plan
                    if let pull = detail.pullRequest { pullRequest(pull) }
                    discussion
                }
            }
            .frame(maxWidth: 640, alignment: .leading)
            .padding(.horizontal, 32)
            .padding(.vertical, 22)
            .frame(maxWidth: .infinity)
        }
    }

    /// Stale, failed or uncertain saves keep the text and offer the next step.
    @ViewBuilder private func recovery(_ detail: IssueDetail) -> some View {
        switch document.saveState {
        case .stale:
            VStack(alignment: .leading, spacing: 8) {
                Text(Words.stale).font(look.ui(12.5, .medium)).foregroundStyle(Palette.progress)
                Text("Latest title: \(detail.title)").font(look.ui(12.5)).foregroundStyle(Palette.ink2)
                HStack {
                    Button("Keep my text") { Task { await document.keepDraft() } }.buttonStyle(Secondary())
                    Button("Use latest") { Task { await document.useLatest() } }.buttonStyle(Secondary())
                }
            }
            .padding(12).slab(Palette.panel, radius: 10)
        case .uncertain:
            HStack {
                Text(Words.lostReply).font(look.ui(12.5)).foregroundStyle(Palette.progress)
                Spacer()
                Button("Check again") { Task { await document.checkAgain() } }.buttonStyle(Secondary())
            }
            .padding(12).slab(Palette.panel, radius: 10)
        case .failed(let message):
            Text(message).font(look.ui(12.5)).foregroundStyle(Palette.signal)
        default:
            EmptyView()
        }
    }

    @ViewBuilder private var plan: some View {
        if !document.plan.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    Text("PLAN").font(look.ui(11, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
                    Spacer()
                    if let progress = document.progressText { Text(progress).font(look.ui(11.5)).foregroundStyle(Palette.ink3) }
                }
                .padding(.bottom, 4)
                ForEach(document.plan) { item in
                    Button { workspace.open(item.issue) } label: {
                        HStack(spacing: 9) {
                            StatusMark(status: item.state)
                            Text(item.title).font(look.ui(13.5))
                                .foregroundStyle(item.state == .done ? Palette.ink3 : Palette.ink)
                                .strikethrough(item.state == .done, color: Palette.ink3)
                                .lineLimit(1)
                            Spacer()
                            Text(item.key).font(look.mono(11)).foregroundStyle(Palette.ink3)
                        }
                        .frame(height: 30)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("\(item.key), \(item.title), \(Words.status(item.status))")
                }
            }
        }
    }

    private func pullRequest(_ pull: PullRequest) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "arrow.triangle.pull").foregroundStyle(Palette.ink2)
            VStack(alignment: .leading, spacing: 2) {
                Text("Pull request #\(pull.number)").font(look.ui(13, .medium)).foregroundStyle(Palette.ink)
                Text(pull.simulated == true ? "\(pull.state.capitalized) · sample data, not on GitHub" : pull.state.capitalized)
                    .font(look.ui(12)).foregroundStyle(Palette.ink3)
            }
            Spacer()
        }
        .padding(12)
        .slab(Palette.panel, radius: 11)
        .accessibilityElement(children: .combine)
    }

    private var discussion: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("DISCUSSION").font(look.ui(11, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
            ForEach(document.discussion) { entry in
                switch entry {
                case .comment(let comment):
                    CommentCard(comment: comment, author: workspace.person(comment.author), mine: workspace.me?.person,
                                react: workspace.canWrite ? { Task { await document.react(comment) } } : nil)
                case .event(let event): EventLine(event: event, actor: workspace.person(event.actor))
                }
            }
            composer
        }
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            NativeText(text: $document.reply, font: look.nsFont(13.5), placeholder: "Reply…", label: "Reply",
                       editable: workspace.canWrite)
                .frame(minHeight: 36, alignment: .topLeading)
            HStack {
                Spacer()
                Button { Task { await document.send() } } label: {
                    HStack(spacing: 6) { Text("Send"); KeyCap(text: "⌘↵") }
                }
                .buttonStyle(Primary())
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(document.reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || document.sending)
            }
        }
        .padding(12)
        .slab(Palette.panel, radius: 12)
    }
}

/// `ƒ COR-128 · in progress · urgent · MC · Dec 18`. Each value opens its choices.
struct FormulaLine: View {
    let detail: IssueDetail
    let workspace: WorkspaceModel
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: 6) {
            FMark(size: 13, color: Palette.ink3)
            token(detail.key, color: Palette.ink3) {
                Button("Copy key") { copy(detail.key) }
                Button("Copy link") { copy(workspace.link(detail.row)) }
            }
            dot
            token(Words.status(detail.status).lowercased(), color: Palette.status(detail.state)) {
                ForEach(IssueStatus.allCases, id: \.self) { status in
                    Button(Words.status(status.rawValue)) { Task { await workspace.setStatus(status, for: [detail.issue]) } }
                }
            }
            if detail.rank != Priority.none {
                dot
                token(Words.priority(detail.priority).lowercased(), color: detail.rank == .urgent ? Palette.signal : Palette.ink2) { priorities }
            }
            dot
            token(workspace.person(detail.assignee)?.initials ?? "unassigned", color: Palette.ink2) {
                if let me = workspace.me { Button("Assign to me") { Task { await workspace.assign(me, for: [detail.issue]) } } }
                ForEach(workspace.people.filter { !$0.me }) { person in
                    Button(person.name) { Task { await workspace.assign(person, for: [detail.issue]) } }
                }
                Button("Unassigned") { Task { await workspace.assign(nil, for: [detail.issue]) } }
            }
            if let due = detail.due {
                dot
                token(Words.shortDate(due), color: Words.dueHint(due) == "Late" ? Palette.signal : Palette.ink2) {
                    Button("Remove due date") { Task { await workspace.setDue(nil, for: [detail.issue]) } }
                }
            }
            ForEach(detail.labels, id: \.self) { label in
                dot
                Text("#\(label)").font(look.mono(12)).foregroundStyle(Palette.ink2)
            }
            if detail.rank == Priority.none {
                dot
                token("+ priority", color: Palette.ink3) { priorities }
            }
        }
        .lineLimit(1)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Properties")
    }

    @ViewBuilder private var priorities: some View {
        ForEach(Priority.allCases, id: \.self) { priority in
            Button(Words.priority(priority.rawValue)) { Task { await workspace.setPriority(priority, for: [detail.issue]) } }
        }
    }

    private var dot: some View { Text("·").font(look.mono(12)).foregroundStyle(Palette.ink3).accessibilityHidden(true) }

    private func token<Items: View>(_ text: String, color: Color, @ViewBuilder items: () -> Items) -> some View {
        Menu { items() } label: { Text(text).font(look.mono(12)).foregroundStyle(color) }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(!workspace.canWrite)
    }

    private func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

struct CommentCard: View {
    let comment: Comment
    let author: Person?
    var mine: String?
    var react: (() -> Void)?
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Avatar(person: author, size: 20)
                Text(author?.name ?? "Someone").font(look.ui(13, .semibold)).foregroundStyle(Palette.ink)
                if comment.source != "person" { Text(comment.source).font(look.ui(12)).foregroundStyle(Palette.agent) }
                Spacer()
            }
            Text(comment.body).font(look.ui(13.5)).foregroundStyle(Palette.ink2).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            if react != nil || !comment.plusOne.isEmpty {
                let added = mine.map(comment.plusOne.contains) ?? false
                Button { react?() } label: {
                    Text(comment.plusOne.isEmpty ? "+1" : "+1 \(comment.plusOne.count)")
                        .font(look.ui(11.5, .medium))
                        .foregroundStyle(added ? Palette.ink : Palette.ink3)
                        .padding(.horizontal, 8).frame(height: 22)
                        .background(Capsule().fill(added ? Palette.raised : .clear))
                        .overlay(Capsule().strokeBorder(Palette.line3, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .disabled(react == nil)
                .accessibilityLabel(added ? "Remove your +1" : "+1")
                .accessibilityValue("\(comment.plusOne.count)")
            }
        }
        .padding(12)
        .slab(Palette.panel, radius: 12)
        .accessibilityElement(children: .contain)
    }
}

struct EventLine: View {
    let event: HistoryEvent
    let actor: Person?
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: 8) {
            Circle().fill(Palette.line3).frame(width: 6, height: 6).padding(.horizontal, 7)
            Text("\(actor?.name ?? "Someone") \(Self.describe(event.changed))")
                .font(look.ui(12.5)).foregroundStyle(Palette.ink3)
        }
        .accessibilityElement(children: .combine)
    }

    /// History records which fields changed, not their values or times.
    static func describe(_ changed: [String]) -> String {
        let fields = Set(changed)
        if fields.contains("title"), fields.contains("life"), fields.count >= 5 { return "created the issue" }
        if fields == ["life"] { return "updated it" }
        let names: [String: String] = ["status": "the status", "priority": "the priority", "title": "the title",
                                       "body": "the description", "assignee": "the assignee", "due": "the due date",
                                       "labels": "the labels", "cycle": "the cycle", "placement": "the plan"]
        let words = changed.compactMap { names[$0] }
        guard !words.isEmpty else { return "changed the issue" }
        return "changed " + ListFormatter.localizedString(byJoining: words)
    }
}

struct TabBar: View {
    let workspace: WorkspaceModel
    let active: IssueDocument
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: 6) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(workspace.documents) { document in tab(document) }
                }
                .padding(.horizontal, 10)
            }
            Spacer(minLength: 8)
            HStack(spacing: 6) {
                Circle().fill(active.saveState == .saved ? Palette.ink3 : Palette.progress).frame(width: 6, height: 6)
                Text(active.saveState == .saved ? Words.savedHere : active.saveState.words)
            }
            .font(look.ui(11.5)).foregroundStyle(Palette.ink3)
            .padding(.trailing, 14)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.updatesFrequently)
        }
        .frame(height: 40)
        .overlay(alignment: .top) { Palette.line.frame(height: 1) }
    }

    private func tab(_ document: IssueDocument) -> some View {
        let selected = document.id == active.id
        return HStack(spacing: 7) {
            StatusMark(status: document.detail?.state, size: 12)
            Text(document.detail == nil ? "Opening" : document.key).font(look.mono(11.5)).foregroundStyle(Palette.ink2)
            Text(document.detail?.title ?? "").font(look.ui(12)).foregroundStyle(selected ? Palette.ink : Palette.ink3)
                .lineLimit(1).frame(maxWidth: 140, alignment: .leading)
            Button { workspace.close(document.id) } label: {
                Image(systemName: "xmark").font(.system(size: 9, weight: .semibold)).foregroundStyle(Palette.ink3)
                    .frame(width: 16, height: 16).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close \(document.detail == nil ? "issue" : document.key)")
        }
        .padding(.horizontal, 9)
        .frame(height: 28)
        .background { if selected { Color.clear.slab(Palette.raised, radius: 8) } }
        .contentShape(Rectangle())
        .onTapGesture { workspace.activeDocument = document.id }
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
