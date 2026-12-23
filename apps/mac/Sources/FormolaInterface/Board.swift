import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// A board is the same view laid out in columns: the view's groups in the engine's order,
/// the engine's counts, the view's order inside each. Dragging a card writes the grouped
/// field through the ordinary write and Undo. Hand ordering waits for an engine rank.
struct BoardView: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    let open: (String) -> Void
    @Environment(\.look) private var look
    @State private var focus: String?
    @State private var unfolded: Set<String> = []
    @State private var target: String?
    @State private var lastClick: (issue: String, time: Date)?
    @FocusState private var focused: Bool

    static let minimumWidth: CGFloat = 600

    typealias Column = WorkspaceModel.Group
    private var definition: ViewDefinition? { workspace.views.current }
    var columns: [Column] { workspace.boardColumns }

    var body: some View {
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: Gap.panel) {
                ForEach(columns) { column in
                    if column.closed, !unfolded.contains(column.bucket) { strip(column) } else { columnView(column) }
                }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 10)
        }
        .safeAreaInset(edge: .bottom) {
            if workspace.searchPaused { ContinueSearch(workspace: workspace) }
        }
        .scrollContentBackground(.hidden)
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onKeyPress(.leftArrow) { across(-1); return .handled }
        .onKeyPress(.rightArrow) { across(1); return .handled }
        .onKeyPress(.upArrow) { within(-1); return .handled }
        .onKeyPress(.downArrow) { within(1); return .handled }
        .onKeyPress(.space) {
            if let focus { workspace.selection = workspace.selection.contains(focus) ? [] : [focus] }
            return .handled
        }
        .onKeyPress(.return) { if let focus { open(focus) }; return .handled }
        .onKeyPress(characters: .letters, phases: .down) { press in letter(press) }
        .onAppear { focused = true }
        .accessibilityLabel("Board")
    }

    private func columnView(_ column: Column) -> some View {
        VStack(alignment: .leading, spacing: Gap.inset) {
            HStack(spacing: 7) {
                if column.byPriority { PriorityMark(priority: Priority(rawValue: column.bucket), showNone: true) }
                else { StatusMark(status: IssueStatus(rawValue: column.bucket), size: 12) }
                Text(column.title).font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                if let count = column.count { Text("\(count)").font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3) }
                Spacer()
                if column.closed {
                    Button { withAnimation(look.move(MoveMs.panel)) { _ = unfolded.remove(column.bucket) } } label: {
                        Image(systemName: "chevron.left.2")
                    }
                        .buttonStyle(.plain).foregroundStyle(Palette.ink3).help("Fold \(column.title)")
                }
            }
            .padding(.horizontal, 4)
            .frame(height: 28)
            .accessibilityElement(children: .combine)
            .accessibilityLabel(column.count.map { "\(column.title), \($0)" } ?? column.title)
            .accessibilityAddTraits(.isHeader)
            ScrollView {
                LazyVStack(spacing: Gap.inset) {
                    ForEach(column.rows) { row in card(row) }
                    if workspace.hasMore, !workspace.searchPaused, !column.rows.isEmpty,
                       column.id == columns.last(where: { !$0.rows.isEmpty })?.id {
                        Quiet(text: "Opening issues").frame(height: 28)
                            .id(workspace.rows.count)
                            .onAppear { Task { await workspace.loadMore() } }
                    }
                }
                .padding(.bottom, 6)
                .animation(look.move(MoveMs.panel), value: column.rows.map(\.issue))
            }
        }
        .padding(6)
        .frame(width: 240)
        .frame(maxHeight: .infinity, alignment: .top)
        .background {
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(target == column.bucket ? Palette.raised : Palette.panel.opacity(0.6))
                .animation(look.fade(FadeMs.focus), value: target)
        }
        .dropDestination(for: String.self) { ids, _ in
            drop(ids, on: column)
        } isTargeted: { over in
            if over { target = column.bucket } else if target == column.bucket { target = nil }
        }
    }

    /// Done and Canceled fold to a narrow strip until asked for.
    private func strip(_ column: Column) -> some View {
        Button { withAnimation(look.move(MoveMs.panel)) { _ = unfolded.insert(column.bucket) } } label: {
            VStack(spacing: Gap.control) {
                StatusMark(status: IssueStatus(rawValue: column.bucket), size: 12)
                Text(column.count.map { "\(column.title) · \($0)" } ?? column.title)
                    .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    .fixedSize()
                    .rotationEffect(.degrees(90))
                    .frame(width: 20, height: 120)
                Spacer()
            }
            .padding(.top, 8)
            .frame(width: 40)
            .frame(maxHeight: .infinity)
            .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Palette.panel.opacity(0.6)))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("Show \(column.title)")
        .accessibilityLabel(column.count.map { "\(column.title), \($0), folded" } ?? "\(column.title), folded")
        .dropDestination(for: String.self) { ids, _ in drop(ids, on: column) }
    }

    private func card(_ row: IssueRow) -> some View {
        let selected = workspace.selection.contains(row.issue)
        let ring = focused && focus == row.issue
        let properties = definition?.properties
        return VStack(alignment: .leading, spacing: Gap.inset) {
            HStack(spacing: Gap.inset) {
                StatusMark(status: row.state, size: 12)
                if properties?.contains("key") != false {
                    Text(row.key).font(look.mono(TypeSize.key)).foregroundStyle(Palette.ink3)
                }
                Spacer(minLength: 4)
                if properties?.contains("priority") ?? true, let level = row.level, level != Priority.none {
                    PriorityMark(priority: level, size: 12)
                }
            }
            Text(row.title).font(look.ui(TypeSize.item)).foregroundStyle(row.state?.isOpen == false ? Palette.ink3 : Palette.ink)
                .lineLimit(2).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: Gap.inset) {
                if properties?.contains("labels") ?? true { LabelTag(labels: row.labels, workspace: workspace) }
                if properties?.contains("due") ?? true, let due = row.due, row.state?.isOpen == true, let hint = Words.dueHint(due) {
                    Text(hint).font(look.ui(TypeSize.caption)).foregroundStyle(hint == "Late" ? Palette.signal : Palette.ink3)
                }
                Spacer(minLength: 4)
                if properties?.contains("assignee") ?? true { Avatar(person: workspace.person(row.assignee), size: 18) }
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background {
            RoundedRectangle(cornerRadius: 9, style: .continuous).fill(selected ? Palette.raised : Palette.floor)
                .overlay {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .strokeBorder(ring ? Color(nsColor: .keyboardFocusIndicatorColor) : (selected ? Palette.line3 : Palette.line),
                                      lineWidth: ring ? 2 : 1)
                }
        }
        .animation(look.fade(FadeMs.focus), value: selected)
        .animation(look.fade(FadeMs.focus), value: ring)
        .contentShape(Rectangle())
        .onTapGesture { tap(row) }
        .draggable(row.issue) {
            Text(row.title).font(look.ui(TypeSize.item)).padding(8)
                .background(RoundedRectangle(cornerRadius: 9).fill(Palette.raised)).opacity(0.85)
        }
        .contextMenu { RowMenu(workspace: workspace, ui: ui, row: row, open: open) }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(row.key), \(row.title), \(Words.status(row.status))")
        .accessibilityAddTraits(selected ? [.isSelected, .isButton] : .isButton)
        .accessibilityAction(named: "Open") { open(row.issue) }
    }

    /// A click selects at once; a second click on the same card opens it.
    private func tap(_ row: IssueRow) {
        let now = Date()
        if let lastClick, lastClick.issue == row.issue, now.timeIntervalSince(lastClick.time) < NSEvent.doubleClickInterval {
            self.lastClick = nil
            return open(row.issue)
        }
        lastClick = (row.issue, now)
        focus = row.issue
        workspace.selection = [row.issue]
    }

    /// Moving a card is the same write as S or P, with the same Undo.
    private func drop(_ ids: [String], on column: Column) -> Bool {
        target = nil
        guard workspace.canWrite else {
            workspace.show(Words.readOnly)
            return false
        }
        let moving = ids.filter { id in
            guard let row = workspace.rows.first(where: { $0.issue == id }) else { return false }
            return (column.byPriority ? row.priority : row.status) != column.bucket
        }
        guard !moving.isEmpty else { return false }
        Task {
            if column.byPriority, let priority = Priority(rawValue: column.bucket) {
                await workspace.setPriority(priority, for: moving)
            } else if let status = IssueStatus(rawValue: column.bucket) {
                await workspace.mark(status, for: moving)
            }
        }
        return true
    }

    private func across(_ offset: Int) {
        let filled = columns.filter { !$0.rows.isEmpty && (!$0.closed || unfolded.contains($0.bucket)) }
        guard !filled.isEmpty else { return }
        guard let current = filled.firstIndex(where: { column in column.rows.contains { $0.issue == focus } }) else {
            focus = filled[offset > 0 ? 0 : filled.count - 1].rows.first?.issue
            return
        }
        let row = position(in: filled[current])
        let rows = filled[max(0, min(filled.count - 1, current + offset))].rows
        focus = rows[min(row, rows.count - 1)].issue
    }

    private func position(in column: Column) -> Int { column.rows.firstIndex { $0.issue == focus } ?? 0 }

    private func within(_ offset: Int) {
        guard let column = columns.first(where: { column in column.rows.contains { $0.issue == focus } }) else {
            focus = columns.first { !$0.rows.isEmpty && !$0.closed }?.rows.first?.issue
            return
        }
        let index = max(0, min(column.rows.count - 1, position(in: column) + offset))
        focus = column.rows[index].issue
    }

    private func letter(_ press: KeyPress) -> KeyPress.Result {
        guard press.modifiers.isDisjoint(with: [.command, .control, .option, .shift]) else { return .ignored }
        if workspace.selection.isEmpty, let focus { workspace.selection = [focus] }
        guard !workspace.selection.isEmpty else { return .ignored }
        switch press.characters.lowercased() {
        case "s": ui.menu = .status
        case "p": ui.menu = .priority
        case "a": ui.menu = .assign
        case "d": ui.menu = .due
        default: return .ignored
        }
        return .handled
    }
}
