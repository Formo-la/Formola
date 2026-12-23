import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// The issue whose window is key and that window's state, so a sheet opens over it.
struct IssueTarget: Equatable {
    let issue: String
    let ui: ListUI
    static func == (a: IssueTarget, b: IssueTarget) -> Bool { a.issue == b.issue && a.ui === b.ui }
}

struct IssueTargetKey: FocusedValueKey { typealias Value = IssueTarget }
struct PropertiesShownKey: FocusedValueKey { typealias Value = Binding<Bool> }
struct AddingSubIssueKey: FocusedValueKey { typealias Value = Binding<Bool> }

extension FocusedValues {
    var issueTarget: IssueTarget? {
        get { self[IssueTargetKey.self] }
        set { self[IssueTargetKey.self] = newValue }
    }

    /// Whether the key issue window shows its Properties.
    var propertiesShown: Binding<Bool>? {
        get { self[PropertiesShownKey.self] }
        set { self[PropertiesShownKey.self] = newValue }
    }

    /// Whether the key issue window is taking a sub-issue's title.
    var addingSubIssue: Binding<Bool>? {
        get { self[AddingSubIssueKey.self] }
        set { self[AddingSubIssueKey.self] = newValue }
    }
}

/// The document window: one issue at a time, with open issues as tabs along the bottom.
struct IssueWindow: View {
    let app: AppModel
    let ui: ListUI
    @Environment(\.look) private var look
    @Environment(\.dismissWindow) private var dismissWindow
    @AppStorage("properties") private var properties = false

    var body: some View {
        Group {
            if let workspace = app.workspace, let document = workspace.documents.first(where: { $0.id == workspace.activeDocument }) {
                VStack(spacing: 0) {
                    titleBar(document, workspace)
                    DocumentView(app: app, document: document, workspace: workspace, properties: $properties)
                        .id(document.id)
                        .overlay(alignment: .bottom) {
                            ZStack(alignment: .bottom) { toast(workspace) }
                                .animation(look.move(MoveMs.control), value: workspace.toast?.id)
                        }
                    TabBar(workspace: workspace, active: document)
                }
                .inspector(isPresented: $properties) {
                    if let detail = document.detail {
                        PropertiesView(detail: detail, workspace: workspace).inspectorColumnWidth(min: 220, ideal: 250, max: 320)
                    }
                }
                .navigationTitle(document.key)
                .focusedSceneValue(\.issueTarget, IssueTarget(issue: document.id, ui: ui))
                .focusedSceneValue(\.propertiesShown, $properties.animation(look.move(MoveMs.panel)))
                .sheet(item: Binding(get: { ui.sheet }, set: { ui.sheet = $0 })) { sheet in
                    ToolSheetView(sheet: sheet, workspace: workspace, ui: ui)
                }
                .onDisappear { Task { await workspace.rest() } }
            } else {
                Quiet(text: "Open an issue from the list. Select it and press Return.")
            }
        }
        // One window until an issue is open: an empty issue window closes itself, and
        // closing the last tab closes it.
        .onAppear(perform: closeIfEmpty)
        .onChange(of: app.workspace?.documents.isEmpty ?? true) { _, _ in closeIfEmpty() }
        .onChange(of: app.phase) { _, _ in closeIfEmpty() }
        .workspaceFrame(WindowSize.issue, minimumHeight: 480)
        .ignoresSafeArea(edges: .top)
        .background(Palette.floor)
    }

    private func closeIfEmpty() {
        switch app.phase {
        case .open, .firstRun:
            if app.workspace?.documents.isEmpty ?? true { dismissWindow(id: WindowID.issue) }
        default:
            break
        }
    }

    @ViewBuilder private func toast(_ workspace: WorkspaceModel) -> some View {
        if let toast = workspace.toast {
            ToastView(toast: toast, workspace: workspace, open: { workspace.open($0) })
                .frame(maxWidth: 420)
                .padding(.bottom, 12)
                .transition(.opacity.combined(with: .offset(y: 8)))
                .id(toast.id)
        }
    }

    /// Back, the issue's path and its two actions share the bar: the path takes the room
    /// between them and gives up its outer steps first, so nothing overlaps.
    private func titleBar(_ document: IssueDocument, _ workspace: WorkspaceModel) -> some View {
        HStack(spacing: Gap.panel) {
            // Back returns to the issue shown before this one, such as a sub-issue's parent.
            Group {
                if let back = workspace.backTarget {
                    Button { workspace.goBack() } label: {
                        Image(systemName: "chevron.left").font(.system(size: 12, weight: .medium))
                            .frame(width: 26, height: 26).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(Palette.ink2)
                    .help("Back to \(back.key)")
                    .accessibilityLabel("Back to \(back.key)")
                } else {
                    Color.clear.frame(width: 26, height: 26)
                }
            }
            .padding(.leading, 78)
            // The path from the top-level issue down to this one; each step opens.
            ViewThatFits(in: .horizontal) {
                path(document, workspace, steps: 3)
                path(document, workspace, steps: 1)
                path(document, workspace, steps: 0)
            }
            .frame(maxWidth: .infinity)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(document.ancestors.isEmpty ? document.key
                                : "\(document.key), sub-issue of " + document.ancestors.reversed().map(\.key).joined(separator: ", "))
            HStack(spacing: Gap.control) {
                if let row = document.detail?.row {
                    Button { ui.sheet = .share(row) } label: {
                        Label("Share", systemImage: "square.and.arrow.up").font(look.ui(TypeSize.label, .medium))
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(Palette.ink2)
                    .help("Share  ⌘L")
                }
                Button { withAnimation(look.move(MoveMs.panel)) { properties.toggle() } } label: {
                    Label("Properties", systemImage: "sidebar.right").font(look.ui(TypeSize.label, .medium))
                }
                .buttonStyle(.plain)
                .foregroundStyle(properties ? Palette.ink : Palette.ink2)
                .help("Properties")
            }
            .fixedSize()
            .padding(.trailing, 12)
        }
        .frame(height: 30)
        .overlay(alignment: .bottom) { Palette.line.frame(height: 1) }
    }

    /// ƒ, then up to `steps` of the issues above this one, then its key.
    private func path(_ document: IssueDocument, _ workspace: WorkspaceModel, steps: Int) -> some View {
        HStack(spacing: Gap.inset) {
            FMark(size: 13, color: Palette.ink3)
            if document.ancestors.count > steps { Text(steps == 0 ? "… ›" : "…").font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink3) }
            ForEach(document.ancestors.suffix(steps), id: \.issue) { ancestor in
                Button { workspace.open(ancestor.issue) } label: {
                    Text(ancestor.key).font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help("\(ancestor.key) \(ancestor.title)")
                Text("›").font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink3).accessibilityHidden(true)
            }
            Text(document.key).font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink)
        }
        .fixedSize()
    }
}

struct DocumentView: View {
    let app: AppModel
    @Bindable var document: IssueDocument
    let workspace: WorkspaceModel
    @Binding var properties: Bool
    @Environment(\.look) private var look
    @Environment(\.openWindow) private var openWindow
    @FocusState private var namingSubIssue: Bool
    /// Shows every recorded change on its own, without comments: the history-only view.
    @State private var historyOnly = false
    /// Plan items opened in place to show their own sub-issues.
    @State private var openItems: Set<String> = []
    /// A long plan shows its first items and a count until the person asks for all of it,
    /// so the Discussion and the reply stay near at any size.
    @State private var planExpanded = false
    private static let planPreview = 5
    /// A sub-issue being dragged to a new place, and where it would land.
    @State private var drag: PlanDrag?
    @State private var rowFrames: [String: CGRect] = [:]
    /// A drag ends with the mouse over the row; that release must not open it.
    @State private var dragged = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                if document.detail == nil, let problem { trouble(problem) }
                if let detail = document.detail {
                    VStack(alignment: .leading, spacing: Gap.panel) {
                        if let parent = document.parent { parentLink(parent) }
                        FormulaLine(detail: detail, workspace: workspace, properties: $properties)
                    }
                    NativeText(text: $document.title, font: look.nsFont(TypeSize.title, .semibold), placeholder: "Issue title",
                               singleLine: true, label: "Title", editable: workspace.canWrite,
                               onEdit: { document.edit(.title, composing: $0) },
                               onCommit: { trigger in Task { await document.commit(.title, trigger) } },
                               onEscape: { Task { await document.escape(.title) } })
                    if let problem { trouble(problem) }
                    if document.isInTrash { inTrash } else if document.saveState == .stale { choice }
                    ForEach(document.conflicts) { conflict in
                        ConflictCard(conflict: conflict, enabled: workspace.canWrite) { await document.settle(conflict, with: $0) }
                    }
                    NativeText(text: $document.body, font: look.nsFont(TypeSize.body), color: NSColor(Palette.ink2),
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
        .focusedSceneValue(\.addingSubIssue, $document.isAddingSubIssue)
        .onChange(of: notice) { if let notice { announce(notice) } }
    }

    /// The card that comes up beside what someone is typing, in a few words.
    private var notice: String? {
        if let problem { return problem }
        if document.isInTrash { return Words.inTrash }
        if document.saveState == .stale { return Words.stale }
        return document.conflicts.first.map(Words.conflictReason) ?? (document.discussionUnread ? Words.discussionUnread : nil)
    }

    /// What keeps the issue from being read or its text from being saved, unless its writer
    /// has to choose.
    private var problem: String? {
        if document.isGone, document.detail != nil { return workspace.reason(document) }
        switch document.saveState {
        case .uncertain: return Words.lostReply
        case .failed(let words): return words
        default: return document.failure ?? (workspace.disconnected ? Words.failure(ProcessFailure.unavailable) : nil)
        }
    }

    /// Someone moved it to Trash while it is open here.
    private var inTrash: some View {
        HStack(spacing: Gap.control) {
            VStack(alignment: .leading, spacing: Gap.tight) {
                Text(Words.inTrash).font(look.ui(TypeSize.item, .medium)).foregroundStyle(Palette.ink)
                if document.hasUnsavedWork {
                    Note(text: "Your text is kept, and saved once the issue is back.", color: Palette.ink3)
                }
            }
            Spacer()
            Button("Restore") { Task { await document.putBack() } }.buttonStyle(Secondary()).disabled(!workspace.canWrite)
        }
        .padding(12).slab(Palette.panel, radius: 10)
    }

    /// The text stays in its field meanwhile. With a new helper Formola tries again by itself.
    private func trouble(_ words: String) -> some View {
        HStack(spacing: Gap.control) {
            Text(words).font(look.ui(TypeSize.item)).foregroundStyle(Palette.signal)
            Spacer()
            if workspace.disconnected {
                Button("Reopen") { Task { await app.reopen() } }.buttonStyle(Secondary())
            } else if document.failure != nil {
                Button("Try again") { Task { await document.load() } }.buttonStyle(Secondary())
            }
        }
        .padding(12).slab(Palette.panel, radius: 10)
    }

    private var choice: some View {
        ChangedCard(title: Words.stale, latest: [("Latest title", DraftField.title), ("Latest description", .body)]
            .filter { document.staleFields.contains($0.1) }.map { ($0.0, document.latest($0.1)) },
                    keep: { await document.keepDraft() }, use: { await document.useLatest() })
    }

    /// The way back up: the parent's key and title above a sub-issue.
    private func parentLink(_ parent: IssueRow) -> some View {
        Button { show(parent.issue) } label: {
            HStack(spacing: Gap.inset) {
                Image(systemName: "arrow.turn.left.up").font(.system(size: 10.5, weight: .medium))
                Text("Sub-issue of").font(look.ui(TypeSize.label))
                Text(parent.key).font(look.mono(TypeSize.metadata))
                Text(parent.title).font(look.ui(TypeSize.label)).lineLimit(1)
            }
            .foregroundStyle(Palette.ink3)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("Open the parent issue")
        .accessibilityLabel("Sub-issue of \(parent.key), \(parent.title)")
        .accessibilityHint("Opens the parent issue")
    }

    /// Opens an issue as a tab in the issue window, from a tab or a separate window.
    private func show(_ issue: String) {
        workspace.open(issue)
        openWindow(id: WindowID.issue)
    }

    /// Collapsing pays off only when it hides more than a couple of rows.
    private var planCollapses: Bool { document.plan.count > Self.planPreview + 2 }

    @ViewBuilder private var plan: some View {
        if !document.plan.isEmpty || workspace.canWrite {
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    Text("SUB-ISSUES").font(look.ui(TypeSize.caption, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
                        .accessibilityAddTraits(.isHeader)
                    Spacer()
                    if let progress = document.progressText { Text(progress).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3) }
                }
                .padding(.bottom, 4)
                let items = Array(document.plan.enumerated())
                let shown = planCollapses && !planExpanded ? Array(items.prefix(Self.planPreview)) : items
                ForEach(shown, id: \.element.id) { index, item in
                    planRow(item, index: index)
                        .background(GeometryReader { frame in
                            Color.clear.preference(key: PlanFrames.self, value: [item.issue: frame.frame(in: .named("plan"))])
                        })
                        .offset(y: dragOffset(item.issue, index: index))
                        .zIndex(drag?.issue == item.issue ? 1 : 0)
                        .simultaneousGesture(reorder(item, index: index, count: shown.count), including: canReorder ? .all : .subviews)
                    if openItems.contains(item.issue) {
                        NestedPlan(parent: item.issue, depth: 1, document: document, open: $openItems, show: show)
                    }
                }
                if planCollapses {
                    Button { withAnimation(look.move(MoveMs.panel)) { planExpanded.toggle() } } label: {
                        Label(planExpanded ? "Show fewer" : "Show all \(document.plan.count)",
                              systemImage: planExpanded ? "chevron.up" : "chevron.down")
                            .font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2)
                    }
                    .buttonStyle(.plain)
                    .frame(height: 28)
                    .accessibilityHint(planExpanded ? "Shows the first \(Self.planPreview) sub-issues" : "Shows every sub-issue")
                }
                if document.isAddingSubIssue {
                    HStack(spacing: Gap.row) {
                        StatusMark(status: .todo)
                        TextField("", text: $document.subIssue, prompt: Text("Sub-issue title").foregroundStyle(Palette.ink3))
                            .textFieldStyle(.plain).font(look.ui(TypeSize.input))
                            .onSubmit { Task { await document.addSubIssue() } }
                            .onExitCommand { (document.isAddingSubIssue, document.subIssue) = (false, "") }
                            .focused($namingSubIssue)
                            .task { namingSubIssue = true }
                            .accessibilityLabel("New sub-issue title")
                    }
                    .frame(height: 30)
                } else if workspace.canWrite {
                    Button { document.isAddingSubIssue = true } label: {
                        Label("Add sub-issue", systemImage: "plus").font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink3)
                    }
                    .buttonStyle(.plain)
                    .frame(height: 28)
                }
            }
            .coordinateSpace(.named("plan"))
            .onPreferenceChange(PlanFrames.self) { rowFrames = $0 }
            .animation(look.move(MoveMs.reorder), value: drag?.to)
        }
    }

    /// Drag to reorder works on the top level while no item is opened in place, so every
    /// row it passes has one height (decision 48).
    private var canReorder: Bool { workspace.canWrite && openItems.isEmpty && document.plan.count > 1 }

    private func dragOffset(_ issue: String, index: Int) -> CGFloat {
        guard let drag else { return 0 }
        if drag.issue == issue { return drag.offset }
        let step = (rowFrames[drag.issue]?.height ?? 30) + 2
        if drag.from < drag.to, index > drag.from, index <= drag.to { return -step }
        if drag.to < drag.from, index >= drag.to, index < drag.from { return step }
        return 0
    }

    /// The row follows the pointer; the others make room as it passes their middle, with
    /// a haptic bump each time the landing place changes. The engine places it on release.
    private func reorder(_ item: IssueRow, index: Int, count: Int) -> some Gesture {
        DragGesture(minimumDistance: 6, coordinateSpace: .named("plan"))
            .onChanged { value in
                if drag == nil {
                    drag = PlanDrag(issue: item.issue, from: index, to: index, offset: 0)
                    dragged = true
                }
                drag?.offset = value.translation.height
                guard let frame = rowFrames[item.issue] else { return }
                let middle = frame.midY + value.translation.height
                let others = document.plan.prefix(count).filter { $0.issue != item.issue }
                let target = others.filter { (rowFrames[$0.issue]?.midY ?? .infinity) < middle }.count
                if target != drag?.to {
                    drag?.to = target
                    Feedback.snap()
                }
            }
            .onEnded { _ in
                guard let done = drag else { return }
                drag = nil
                if done.to != done.from {
                    Task { await document.move(item, by: done.to - done.from) }
                }
                Task {
                    try? await Task.sleep(for: .milliseconds(300))
                    dragged = false
                }
            }
    }

    private func planRow(_ item: IssueRow, index: Int) -> some View {
        PlanLine(item: item, depth: 0, child: item.nestedPlan, open: openItems.contains(item.issue),
                 toggle: { toggle(item.issue) }, show: { if !dragged { show(item.issue) } },
                 lifted: drag?.issue == item.issue)
        .contextMenu {
            Button("Open") { show(item.issue) }
            Button("Open in New Window") { openWindow(id: WindowID.single, value: item.issue) }
            Divider()
            Button("Move Up") { Task { await document.move(item, by: -1) } }.disabled(index == 0 || !workspace.canWrite)
            Button("Move Down") { Task { await document.move(item, by: 1) } }
                .disabled(index == document.plan.count - 1 || !workspace.canWrite)
            Divider()
            Button("Remove as Sub-issue") { Task { await document.removeFromPlan(item) } }.disabled(!workspace.canWrite)
        }
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: "Move up") { Task { await document.move(item, by: -1) } }
        .accessibilityAction(named: "Move down") { Task { await document.move(item, by: 1) } }
        .accessibilityAction(named: "Remove as sub-issue") { Task { await document.removeFromPlan(item) } }
    }

    private func toggle(_ issue: String) {
        withAnimation(look.move(MoveMs.panel)) {
            if openItems.contains(issue) { openItems.remove(issue) } else { openItems.insert(issue) }
        }
    }

    private func pullRequest(_ pull: PullRequest) -> some View {
        HStack(spacing: Gap.panel) {
            Image(systemName: "arrow.triangle.pull").foregroundStyle(Palette.ink2)
            VStack(alignment: .leading, spacing: 2) {
                Text("Pull request #\(pull.number)").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                Text(pull.simulated == true ? "\(pull.state.capitalized) · sample data, not on GitHub" : pull.state.capitalized)
                    .font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
            }
            Spacer()
        }
        .padding(12)
        .slab(Palette.panel, radius: 11)
        .accessibilityElement(children: .combine)
    }

    /// Comments in full, each run of one person's changes as one line, then the reply.
    /// The history-only view lists every change.
    private var discussion: some View {
        VStack(alignment: .leading, spacing: Gap.panel) {
            HStack {
                Text(historyOnly ? "HISTORY" : "DISCUSSION").font(look.ui(TypeSize.caption, .medium)).tracking(0.6)
                    .foregroundStyle(Palette.ink3).accessibilityAddTraits(.isHeader)
                Spacer()
                if !document.history.isEmpty {
                    Button(historyOnly ? "Show discussion" : "Show history") { historyOnly.toggle() }
                        .buttonStyle(.plain).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                }
            }
            if document.discussionUnread, !workspace.disconnected {
                HStack(spacing: Gap.control) {
                    Text(Words.discussionUnread).font(look.ui(TypeSize.item)).foregroundStyle(Palette.signal)
                    Spacer()
                    Button("Try again") { Task { await document.refresh() } }.buttonStyle(Secondary())
                        .accessibilityLabel("Read the discussion again")
                }
            }
            if document.discussionPartial {
                Text("Showing the most recent part of a long discussion.").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
            }
            if historyOnly {
                ForEach(document.history) { event in
                    EventLine(text: Words.change(event.changed), actor: workspace.person(event.actor))
                }
            } else {
                ForEach(document.timeline) { line in
                    switch line {
                    case .comment(let comment):
                        CommentCard(comment: comment, document: document, workspace: workspace)
                        if let conflict = document.commentConflicts[comment.comment] {
                            ConflictCard(conflict: conflict, enabled: workspace.canWrite && document.mine(comment)) {
                                await document.settle(comment, conflict, with: $0)
                            }
                        }
                    case let .changes(actor, events): ChangeLine(events: events, actor: workspace.person(actor))
                    }
                }
                composer
            }
        }
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            NativeText(text: $document.reply, font: look.nsFont(TypeSize.input), placeholder: "Reply…", label: "Reply",
                       editable: workspace.canWrite, onCommandReturn: { asItStands { await document.send() } })
                .frame(minHeight: 36, alignment: .topLeading)
            HStack {
                Spacer()
                Button { asItStands { await document.send() } } label: {
                    HStack(spacing: Gap.inset) { Text("Send"); KeyCap(text: "⌘↵") }
                }
                .buttonStyle(Primary())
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
    @Binding var properties: Bool
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.inset) {
            Button { withAnimation(look.move(MoveMs.panel)) { properties.toggle() } } label: { FMark(size: 13, color: Palette.ink3) }
                .buttonStyle(.plain)
                .help("Properties")
                .accessibilityLabel("Properties")
            token(detail.key, color: Palette.ink3) {
                Button("Copy key") { copy(detail.key) }
                Button("Copy link") { copy(workspace.link(detail.row)) }
            }
            dot
            token(Words.status(detail.status).lowercased(), color: Palette.status(detail.state)) {
                ForEach(IssueStatus.allCases, id: \.self) { status in
                    Button(Words.status(status.rawValue)) { Task { await workspace.mark(status, for: [detail.issue]) } }
                }
            }
            if detail.level != Priority.none {
                dot
                token(Words.priority(detail.priority).lowercased(), color: detail.level == .urgent ? Palette.signal : Palette.ink2) { priorities }
            }
            dot
            token(workspace.person(detail.assignee)?.initials ?? "unassigned", color: Palette.ink2,
                  label: workspace.person(detail.assignee).map { "Assigned to \($0.name)" } ?? "Unassigned") {
                if let me = workspace.me { Button("Assign to me") { Task { await workspace.assign(me, for: [detail.issue]) } } }
                ForEach(workspace.people.filter { !$0.me }) { person in
                    Button(person.name) { Task { await workspace.assign(person, for: [detail.issue]) } }
                }
                Button("Unassigned") { Task { await workspace.assign(nil, for: [detail.issue]) } }
            }
            if let cycle = detail.cycle, workspace.settings?.cycles.enabled == true {
                dot
                token(workspace.window(cycle).map(Words.cycle) ?? "Cycle \(cycle)", color: Palette.ink2,
                      label: "Cycle \(cycle)") {
                    CycleItems(workspace: workspace, ids: [detail.issue], current: cycle)
                }
            }
            if let due = detail.due {
                dot
                token(Words.shortDate(due), color: Words.dueHint(due) == "Late" ? Palette.signal : Palette.ink2) {
                    Button("Remove due date") { Task { await workspace.setDue(nil, for: [detail.issue]) } }
                }
            }
            ForEach(detail.labels, id: \.self) { label in
                dot
                HStack(spacing: Gap.tight) {
                    LabelDot(tone: workspace.tone(of: label), size: 6)
                    Text("#\(label)").font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink2)
                }
                .contextMenu { LabelColorMenu(workspace: workspace, label: label) }
                .accessibilityElement(children: .combine)
                .accessibilityLabel("Label \(label)")
            }
            if detail.level == Priority.none {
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

    private var dot: some View { Text("·").font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink3).accessibilityHidden(true) }

    private func token<Items: View>(_ text: String, color: Color, label: String? = nil,
                                    @ViewBuilder items: () -> Items) -> some View {
        Menu { items() } label: { Text(text).font(look.mono(TypeSize.label)).foregroundStyle(color) }
            .accessibilityLabel(label ?? text)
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

/// Something else stands by now than someone saw when they began to type there. Both texts are
/// kept until they choose.
struct ChangedCard: View {
    let title: String
    /// What stands there, by the name of its field.
    let latest: [(name: String, text: String)]
    let keep: @MainActor () async -> Void
    let use: @MainActor () async -> Void
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            Text(title).font(look.ui(TypeSize.item, .medium)).foregroundStyle(Palette.progress)
            ForEach(latest, id: \.name) { name, text in
                Text("\(name): \(text.isEmpty ? "empty" : text)")
                    .font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2).lineLimit(4)
            }
            Text("Your text is kept until you choose.").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
            HStack {
                Button("Keep my text") { asItStands(keep) }.buttonStyle(Secondary())
                Button("Use latest") { asItStands(use) }.buttonStyle(Secondary())
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12).slab(Palette.panel, radius: 10)
    }
}

/// One comment. Its author changes it in place.
struct CommentCard: View {
    let comment: Comment
    let document: IssueDocument
    let workspace: WorkspaceModel
    @Environment(\.look) private var look

    private var author: Person? { workspace.person(comment.author) }
    private var editable: Bool { workspace.canWrite && document.mine(comment) }

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            HStack(spacing: Gap.control) {
                Avatar(person: author, size: 20, assigned: false)
                Text(author?.name ?? "Someone").font(look.ui(TypeSize.control, .semibold)).foregroundStyle(Palette.ink)
                if comment.source != "person" { Text(comment.source).font(look.ui(TypeSize.label)).foregroundStyle(Palette.agent) }
                Spacer()
            }
            if let edit = document.edits[comment.comment] {
                editor(edit)
            } else {
                Text(comment.body ?? "").font(look.ui(TypeSize.input)).foregroundStyle(Palette.ink2).textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if workspace.canWrite || !comment.plusOne.isEmpty { reaction }
        }
        .padding(12)
        .slab(Palette.panel, radius: 12)
        .contextMenu {
            if editable {
                Button("Edit Comment") { document.change(comment) }
                Button("Delete Comment", role: .destructive) { Task { await document.delete(comment) } }
            }
            Button("Copy Text") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(comment.body ?? "", forType: .string)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: "Edit comment") { if editable { document.change(comment) } }
        .onChange(of: document.latest(comment) == nil) { _, same in if !same { announce(Words.commentChanged) } }
    }

    @ViewBuilder private func editor(_ edit: CommentEdit) -> some View {
        NativeText(text: Binding(get: { edit.text }, set: { document.type($0, in: comment) }), font: look.nsFont(TypeSize.input),
                   label: "Edit comment", editable: workspace.canWrite, onEscape: { document.cancel(comment) },
                   onCommandReturn: save)
        if let latest = document.latest(comment) {
            ChangedCard(title: Words.commentChanged, latest: [("Latest", latest)],
                        keep: { await document.keepMine(comment) }, use: { document.useLatest(comment) })
        } else {
            HStack {
                Spacer()
                Button("Cancel") { document.cancel(comment) }.buttonStyle(Secondary())
                Button("Save", action: save).buttonStyle(Primary())
            }
        }
    }

    private func save() { asItStands { await document.save(comment) } }

    /// The people who gave a thumbs up, "you" for this person.
    private var reactors: [String] { comment.plusOne.compactMap { workspace.person($0).map { $0.me ? "you" : $0.name } } }

    /// A thumbs up with its count beside it. Yours is filled; hovering names who reacted.
    private var reaction: some View {
        let added = workspace.me.map { comment.plusOne.contains($0.person) } ?? false
        let count = comment.plusOne.count
        return Button { Task { await document.react(comment) } } label: {
            HStack(spacing: 5) {
                Image(systemName: added ? "hand.thumbsup.fill" : "hand.thumbsup").font(.system(size: 11, weight: .medium))
                if count > 0 { Text("\(count)").font(look.ui(TypeSize.metadata, .semibold)).monospacedDigit() }
            }
            .foregroundStyle(added ? Palette.ink : Palette.ink3)
            .padding(.horizontal, 8).frame(height: 22)
            .background(Capsule(style: .circular).fill(added ? Palette.line2 : .clear))
            .overlay(Capsule(style: .circular).strokeBorder(added ? Palette.ink3 : Palette.line3, lineWidth: 1))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .disabled(!workspace.canWrite)
        .help(reactors.isEmpty ? "Thumbs up" : "Thumbs up from " + ListFormatter.localizedString(byJoining: reactors))
        .accessibilityLabel("Thumbs up")
        .accessibilityValue(count == 0 ? "None" : added ? "\(count), including you" : "\(count)")
        .accessibilityHint(!workspace.canWrite ? "" : added ? "Removes your thumbs up" : "Adds your thumbs up")
    }
}


/// One recorded change. History records which fields changed, not their values or times.
struct EventLine: View {
    let text: String
    let actor: Person?
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.control) {
            Circle().fill(Palette.line3).frame(width: 6, height: 6).padding(.horizontal, 7)
            Text("\(actor?.name ?? "Someone") \(text)")
                .font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink3)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A run of one person's changes as one quiet line. With more than one change it opens
/// to list each, so history never pushes the conversation away.
struct ChangeLine: View {
    let events: [HistoryEvent]
    let actor: Person?
    @Environment(\.look) private var look
    @State private var expanded = false

    var body: some View {
        if events.count == 1 {
            EventLine(text: Words.change(events[0].changed), actor: actor)
        } else {
            VStack(alignment: .leading, spacing: Gap.inset) {
                Button { withAnimation(look.move(MoveMs.control)) { expanded.toggle() } } label: {
                    HStack(spacing: Gap.control) {
                        Circle().fill(Palette.line3).frame(width: 6, height: 6).padding(.horizontal, 7)
                        Text("\(actor?.name ?? "Someone") \(Words.changes(events))")
                            .foregroundStyle(Palette.ink3).lineLimit(1)
                        Text("· \(events.count) changes").foregroundStyle(Palette.ink3)
                        Image(systemName: expanded ? "chevron.up" : "chevron.down")
                            .font(.system(size: 9, weight: .semibold)).foregroundStyle(Palette.ink3)
                    }
                    .font(look.ui(TypeSize.item))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(actor?.name ?? "Someone") \(Words.changes(events)), \(events.count) changes")
                .accessibilityValue(expanded ? "Expanded" : "Collapsed")
                if expanded {
                    ForEach(events) { event in
                        EventLine(text: Words.change(event.changed), actor: actor).padding(.leading, 20)
                    }
                    .transition(.opacity)
                }
            }
        }
    }
}

struct TabBar: View {
    let workspace: WorkspaceModel
    let active: IssueDocument
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.inset) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: Gap.inset) {
                    ForEach(workspace.documents) { document in tab(document) }
                }
                .padding(.horizontal, 10)
            }
            Spacer(minLength: 8)
            HStack(spacing: Gap.inset) {
                Circle().fill(active.saveState == .saved ? Palette.ink3 : Palette.progress).frame(width: 6, height: 6)
                Text(active.saveState != .saved ? active.saveState.words : workspace.savedOnce ? Words.savedHere : "On this Mac")
            }
            .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
            .padding(.trailing, 14)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.updatesFrequently)
        }
        .frame(height: 40)
        .overlay(alignment: .top) { Palette.line.frame(height: 1) }
    }

    private func tab(_ document: IssueDocument) -> some View {
        let selected = document.id == active.id
        return HStack(spacing: 2) {
            Button { workspace.activeDocument = document.id } label: {
                HStack(spacing: 7) {
                    StatusMark(status: document.detail?.state, size: 12)
                    if let parent = document.parent {
                        Text("\(parent.key) ›").font(look.mono(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    }
                    Text(document.detail != nil ? document.key : document.failure == nil ? "Opening" : "Couldn't open").font(look.mono(TypeSize.metadata)).foregroundStyle(Palette.ink2)
                    Text(document.detail?.title ?? "").font(look.ui(TypeSize.label)).foregroundStyle(selected ? Palette.ink : Palette.ink3)
                        .lineLimit(1).frame(maxWidth: 140, alignment: .leading)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(document.key), \(document.detail?.title ?? "")")
            .accessibilityAddTraits(selected ? .isSelected : [])
            Button { close(document) } label: {
                Image(systemName: "xmark").font(.system(size: 9, weight: .semibold)).foregroundStyle(Palette.ink3)
                    .frame(width: 16, height: 16).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close \(document.detail == nil ? "issue" : document.key)")
        }
        .padding(.horizontal, 9)
        .frame(height: 28)
        .background { if selected { Color.clear.slab(Palette.raised, radius: 8) } }
    }

    /// The button is done before the field changes. Otherwise VoiceOver hears that the press failed.
    private func close(_ document: IssueDocument) {
        Task {
            if document.id == active.id { PlaceholderTextView.finishComposing(leaving: true) }
            await workspace.close(document.id)
        }
    }
}

/// One plan line: an opener when the item has its own plan, the status, the title, its
/// own progress and the key. Deeper levels indent under their parent.
struct PlanLine: View {
    let item: IssueRow
    let depth: Int
    let child: FormolaModel.Progress?
    let open: Bool
    let toggle: () -> Void
    let show: () -> Void
    /// Being dragged to a new place: raised off the page.
    var lifted = false
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.tight) {
            if depth > 0 { Color.clear.frame(width: CGFloat(depth) * 22, height: 1) }
            if child != nil {
                Button(action: toggle) {
                    Image(systemName: "chevron.right").font(.system(size: 9.5, weight: .semibold))
                        .rotationEffect(.degrees(open ? 90 : 0))
                        .frame(width: 18, height: 26).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(Palette.ink2)
                .help(open ? "Hide its sub-issues" : "Show its sub-issues")
                .accessibilityLabel(open ? "Hide sub-issues of \(item.key)" : "Show sub-issues of \(item.key)")
            } else {
                Color.clear.frame(width: 18, height: 26).accessibilityHidden(true)
            }
            Button(action: show) {
                HStack(spacing: Gap.row) {
                    StatusMark(status: item.state).help(Words.status(item.status))
                    Text(item.title).font(look.ui(TypeSize.input))
                        .foregroundStyle(item.state == .done ? Palette.ink3 : Palette.ink)
                        .strikethrough(item.state == .done, color: Palette.ink3)
                        .lineLimit(1)
                    Spacer()
                    if let child {
                        Text(Words.childPlan(child)).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    }
                    Text(item.key).font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink3)
                }
                .frame(height: 30)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(item.key), \(item.title), \(Words.status(item.status))" + (child.map { ", " + Words.childPlan($0) } ?? ""))
        }
        .padding(.leading, -22)
        .background {
            if lifted {
                RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.raised)
                    .padding(.leading, -4).padding(.trailing, -8)
                    .shadow(color: .black.opacity(0.5), radius: 10, y: 4)
            }
        }
    }
}

struct PlanDrag: Equatable {
    let issue: String
    let from: Int
    var to: Int
    var offset: CGFloat
}

struct PlanFrames: PreferenceKey {
    static let defaultValue: [String: CGRect] = [:]
    static func reduce(value: inout [String: CGRect], nextValue: () -> [String: CGRect]) {
        value.merge(nextValue()) { _, new in new }
    }
}

/// An item's own plan, shown in place under it. Each level loads when first opened.
struct NestedPlan: View {
    let parent: String
    let depth: Int
    let document: IssueDocument
    @Binding var open: Set<String>
    let show: (String) -> Void
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let items = document.children[parent] {
                ForEach(items) { item in
                    PlanLine(item: item, depth: depth, child: item.nestedPlan, open: open.contains(item.issue),
                             toggle: { toggle(item.issue) }, show: { show(item.issue) })
                    .contextMenu { Button("Open") { show(item.issue) } }
                    if open.contains(item.issue) {
                        AnyView(NestedPlan(parent: item.issue, depth: depth + 1, document: document, open: $open, show: show))
                    }
                }
            } else {
                Text("Opening…").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
                    .padding(.leading, CGFloat(depth) * 22).frame(height: 26)
            }
        }
        .transition(.opacity)
        .task(id: parent) { await document.loadChildren(of: parent) }
    }

    private func toggle(_ issue: String) {
        withAnimation(look.move(MoveMs.panel)) {
            if open.contains(issue) { open.remove(issue) } else { open.insert(issue) }
        }
    }
}
