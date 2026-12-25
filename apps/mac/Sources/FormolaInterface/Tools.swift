import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

enum ToolMenu: Equatable { case status, priority, more, assign, due, label, cycle }

enum ToolSheet: Identifiable {
    case startWork(IssueRow)
    case agent(IssueRow)
    case share(IssueRow)
    case delete(IssueRow, DeletePreview)
    case pickDue([String])
    case newLabel(IssueRow)
    case pending

    var id: String {
        switch self {
        case .startWork(let row): "start" + row.issue
        case .agent(let row): "agent" + row.issue
        case .share(let row): "share" + row.issue
        case .delete(let row, _): "delete" + row.issue
        case .pickDue(let ids): "due" + ids.joined()
        case .newLabel(let row): "label" + row.issue
        case .pending: "pending"
        }
    }
}

/// The selected issue and its six tools, always in this order: Status, Priority, Assign,
/// Start work, Share, More. Each tool shows the issue's current value where it has one.
struct SelectionTools: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    let open: (String) -> Void
    @Environment(\.look) private var look

    var body: some View {
        VStack(spacing: Gap.inset) {
            selected
            HStack(spacing: 0) {
                tool("Status", key: "S", menu: .status) { StatusMark(status: workspace.single?.state ?? .todo, size: 16) }
                tool("Priority", key: "P", menu: .priority, spoken: workspace.single.map { "Priority, \(Words.priority($0.priority))" }) {
                    if let level = workspace.single?.level {
                        PriorityMark(priority: level, size: 16, showNone: true)
                    } else {
                        Image(systemName: "chart.bar").font(.system(size: 13))
                    }
                }
                tool(assignee.map { $0.me ? "You" : String($0.name.split(separator: " ").first ?? "") } ?? "Assign",
                     key: "A", menu: .assign,
                     spoken: assignee.map { $0.me ? "Assign, assigned to you" : "Assign, assigned to \($0.name)" } ?? "Assign") {
                    if let assignee {
                        Avatar(person: assignee, size: 16)
                    } else {
                        Image(systemName: "person").font(.system(size: 13))
                    }
                }
                tool("Start work", key: "⌘B", single: true, action: { ui.sheet = .startWork($0) }) {
                    Image(systemName: "arrow.triangle.branch").font(.system(size: 13))
                }
                tool("Share", key: "⌘L", single: true, action: { ui.sheet = .share($0) }) {
                    Image(systemName: "square.and.arrow.up").font(.system(size: 13))
                }
                Button { toggle(.more) } label: {
                    Image(systemName: "ellipsis").font(.system(size: 13)).foregroundStyle(Palette.ink2)
                        .frame(width: 34, height: 46).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("More")
                .accessibilityLabel("More")
            }
            .padding(.horizontal, 4)
            .slab(Palette.panel, radius: 12)
        }
        .padding(.horizontal, 10)
        .padding(.bottom, 8)
    }

    /// The single selected issue's assignee, shown on the Assign tool and the selected line.
    private var assignee: Person? { workspace.single.flatMap { workspace.person($0.assignee) } }

    @ViewBuilder private var selected: some View {
        HStack(spacing: Gap.control) {
            if let row = workspace.single {
                Text(row.key).font(look.mono(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                Text(row.title).font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2).lineLimit(1)
                Spacer(minLength: 6)
                if let assignee {
                    HStack(spacing: 5) {
                        Avatar(person: assignee, size: 18)
                        Text(assignee.me ? "You" : assignee.name).font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink2).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
                Button { open(row.issue) } label: {
                    HStack(spacing: Gap.inset) { Text("Open"); KeyCap(text: "↵") }
                }
                .buttonStyle(Secondary())
            } else {
                Text("\(workspace.selection.count) selected").font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2)
                Spacer()
                Button("Clear") { workspace.selection = [] }.buttonStyle(Secondary())
            }
        }
        .padding(.horizontal, 4)
        .frame(height: 32)
    }

    private func toggle(_ menu: ToolMenu) { ui.menu = ui.menu == menu ? nil : menu }

    private func tool<Icon: View>(_ name: String, key: String, menu: ToolMenu? = nil, single: Bool = false,
                                  spoken: String? = nil, action: ((IssueRow) -> Void)? = nil,
                                  @ViewBuilder icon: () -> Icon) -> some View {
        let available = !single || workspace.single != nil
        return Button {
            if let menu { toggle(menu) } else if let row = workspace.single { ui.menu = nil; action?(row) }
        } label: {
            VStack(spacing: Gap.tight) {
                icon().frame(height: 16)
                Text(name).font(look.ui(TypeSize.caption)).lineLimit(1)
            }
            .foregroundStyle(Palette.ink2)
            .frame(maxWidth: .infinity, minHeight: 46)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!available)
        .help(available ? "\(spoken ?? name)  \(key)" : Words.selectOne)
        .accessibilityLabel(spoken ?? name)
        .accessibilityHint(available ? "" : Words.selectOne)
    }

}

@MainActor
func toolChoices(_ menu: ToolMenu, workspace: WorkspaceModel, ui: ListUI) -> [Choice] {
    let ids = Array(workspace.selection)
    let rows = workspace.selectedRows
    switch menu {
    case .status:
        return IssueStatus.allCases.enumerated().map { index, status in
            Choice(title: Words.status(status.rawValue), icon: .status(status), hint: "\(index + 1)",
                   current: rows.count == 1 && rows[0].state == status) {
                Task { await workspace.mark(status, for: ids) }
            }
        }
    case .priority:
        return Priority.allCases.enumerated().map { index, priority in
            Choice(title: Words.priority(priority.rawValue), icon: .priority(priority), hint: "\(index + 1)",
                   current: rows.count == 1 && rows[0].level == priority) {
                Task { await workspace.setPriority(priority, for: ids) }
            }
        }
    case .assign:
        var list = [Choice(title: "Assign to me", icon: .symbol("person"),
                           current: rows.count == 1 && workspace.me != nil && rows[0].assignee == workspace.me?.person,
                           enabled: workspace.me != nil) {
            Task { await workspace.assign(workspace.me, for: ids) }
        }]
        list += workspace.people.filter { !$0.me }.map { person in
            Choice(title: person.name, icon: .person(person), current: rows.count == 1 && rows[0].assignee == person.person) {
                Task { await workspace.assign(person, for: ids) }
            }
        }
        list.append(Choice(title: "Unassigned", icon: .symbol("person.slash"), current: rows.count == 1 && rows[0].assignee == nil,
                           clears: true) { Task { await workspace.assign(nil, for: ids) } })
        list.append(Choice(title: "Add a person…", icon: .symbol("person.badge.plus"), enabled: false,
                           note: "Adding people needs sync, which isn't available in this build yet."))
        return list
    case .due:
        let calendar = Calendar.current
        let today = calendar.startOfDay(for: Date())
        let dates: [(String, Date)] = [("Today", today), ("Tomorrow", calendar.date(byAdding: .day, value: 1, to: today)!),
                                       ("In a week", calendar.date(byAdding: .day, value: 7, to: today)!)]
        return dates.map { name, date in
            Choice(title: name, icon: .symbol("calendar"), hint: Words.shortDate(Words.iso(date)),
                   current: rows.count == 1 && rows[0].due == Words.iso(date)) {
                Task { await workspace.setDue(date, for: ids) }
            }
        } + [
            Choice(title: "Pick a date…", icon: .symbol("calendar.badge.plus")) { ui.sheet = .pickDue(ids) },
            Choice(title: "No due date", icon: .symbol("calendar.badge.minus"), current: rows.count == 1 && rows[0].due == nil,
                   clears: true) { Task { await workspace.setDue(nil, for: ids) } },
        ]
    case .label:
        guard let row = workspace.single else { return [] }
        return workspace.labels.map { label in
            Choice(title: label, icon: .label(workspace.tone(of: label)), current: row.labels.contains(label)) {
                Task { await workspace.toggleLabel(label, for: row) }
            }
        } + [Choice(title: "New label…", icon: .symbol("plus")) { ui.sheet = .newLabel(row) }]
    case .cycle:
        let shared = Set(rows.map(\.cycle)).count == 1 ? rows.first?.cycle : nil
        return workspace.cycleChoices.map { window in
            Choice(title: Words.cycle(window), icon: .symbol("arrow.triangle.2.circlepath"),
                   hint: CycleWords.when(window, workspace), current: shared == window.cycle) {
                Task { await workspace.setCycle(window.cycle, for: ids) }
            }
        } + [Choice(title: "No cycle", icon: .symbol("minus.circle"), current: !rows.isEmpty && shared == nil
                    && rows.allSatisfy { $0.cycle == nil }, clears: true) {
            Task { await workspace.setCycle(nil, for: ids) }
        }]
    case .more:
        let single = workspace.single
        let cycles = workspace.settings?.cycles.enabled == true
        var list = [
            Choice(title: "Label", icon: .symbol("tag"), enabled: single != nil, note: single == nil ? Words.selectOne : nil,
                   submenu: true) { ui.menu = .label },
            Choice(title: "Due", icon: .symbol("calendar"), hint: "D", submenu: true) { ui.menu = .due },
        ]
        // Cycle shows only when cycles are on.
        if cycles {
            list.append(Choice(title: "Cycle", icon: .symbol("arrow.triangle.2.circlepath"), submenu: true) { ui.menu = .cycle })
        }
        return list + [
            Choice(title: "Agent", icon: .agent, hint: "⌘R", enabled: false,
                   note: "This build can't send an agent."),
            Choice(title: "Duplicate", icon: .symbol("plus.square.on.square"), enabled: false,
                   note: "Duplicating isn't available in this build yet."),
            Choice(title: "Delete…", icon: .symbol("trash"), hint: "⌘⌫", enabled: single != nil && workspace.canWrite,
                   note: single == nil ? Words.selectOne : nil, danger: true) {
                guard let single else { return }
                Task { await confirmDelete(single, workspace: workspace, ui: ui) }
            },
        ]
    }
}

@MainActor
func confirmDelete(_ row: IssueRow, workspace: WorkspaceModel, ui: ListUI) async {
    do {
        ui.sheet = .delete(row, try await workspace.previewDelete(row))
    } catch {
        workspace.show(Words.failure(error))
    }
}

extension ToolMenu {
    var title: String {
        switch self {
        case .status: "Status"
        case .priority: "Priority"
        case .more: "More"
        case .assign: "Assign"
        case .due: "Due"
        case .label: "Label"
        case .cycle: "Cycle"
        }
    }
}

struct Choice: Identifiable {
    enum Icon { case status(IssueStatus), priority(Priority), person(Person), agent, label(String), symbol(String) }
    let id = UUID()
    var title: String
    var icon: Icon
    var hint: String?
    /// The issue has this now. Picking it again changes nothing.
    var current = false
    /// Takes a value away. A menu never starts on it, so Return sets something.
    var clears = false
    var enabled = true
    var note: String?
    var danger = false
    var submenu = false
    var run: () -> Void = {}
}

/// A menu that opens above the toolbar. Arrows move, Return or a number picks,
/// Escape closes. Unavailable items say why.
struct ChoiceMenu: View {
    let title: String
    let choices: [Choice]
    let command: MenuCommand?
    let close: () -> Void
    @Environment(\.look) private var look
    @State private var highlighted = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            ForEach(Array(choices.enumerated()), id: \.element.id) { index, choice in
                Button { pick(choice) } label: { row(choice, highlighted: index == highlighted) }
                    .buttonStyle(.plain)
                    .disabled(!choice.enabled)
                    .help(choice.note ?? "")
                    .onHover { if $0 { highlighted = index } }
                    .accessibilityLabel(choice.title)
                    .accessibilityHint(choice.note ?? "")
                    .accessibilityAddTraits(choice.current ? .isSelected : [])
            }
        }
        .padding(5)
        .slab(Palette.panel, radius: 11)
        .shadow(color: .black.opacity(0.6), radius: 18, y: 8)
        .onAppear {
            highlighted = choices.firstIndex { $0.current && !$0.clears } ?? choices.firstIndex(where: \.enabled) ?? 0
        }
        .onChange(of: command) { _, command in
            guard let command else { return }
            switch command.kind {
            case .move(let delta): step(delta)
            case .choose: if choices.indices.contains(highlighted) { pick(choices[highlighted]) }
            case .digit(let number):
                if let choice = choices.first(where: { $0.hint == "\(number)" }) { pick(choice) }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    private func row(_ choice: Choice, highlighted: Bool) -> some View {
        HStack(spacing: Gap.row) {
            icon(choice.icon).frame(width: 16)
            Text(choice.title).font(look.ui(TypeSize.control)).foregroundStyle(choice.danger ? Palette.signal : Palette.ink)
            Spacer(minLength: 8)
            if choice.current { Image(systemName: "checkmark").font(.system(size: 11)).foregroundStyle(Palette.ink2) }
            if let hint = choice.hint { Text(hint).font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink3) }
            if choice.submenu { Image(systemName: "chevron.right").font(.system(size: 10)).foregroundStyle(Palette.ink3) }
        }
        .padding(.horizontal, 8)
        .frame(height: 28)
        .background(RoundedRectangle(cornerRadius: 7).fill(highlighted && choice.enabled ? Palette.raised : .clear))
        .opacity(choice.enabled ? 1 : 0.45)
        .contentShape(Rectangle())
    }

    @ViewBuilder private func icon(_ icon: Choice.Icon) -> some View {
        switch icon {
        case .status(let status): StatusMark(status: status)
        case .priority(let priority): PriorityMark(priority: priority, showNone: true)
        case .person(let person): Avatar(person: person, size: 16)
        case .agent: AgentIcon(size: 14)
        case .label(let tone): LabelDot(tone: tone)
        case .symbol(let name): Image(systemName: name).font(.system(size: 12)).foregroundStyle(Palette.ink2)
        }
    }

    private func step(_ delta: Int) {
        guard !choices.isEmpty else { return }
        var index = highlighted
        for _ in choices.indices {
            index = (index + delta + choices.count) % choices.count
            if choices[index].enabled { break }
        }
        highlighted = index
    }

    private func pick(_ choice: Choice) {
        guard choice.enabled else { return }
        if !choice.submenu { close() }
        choice.run()
    }
}

/// The same actions in the native context menu, targeting the row under the pointer.
struct RowMenu: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    let row: IssueRow
    let open: (String) -> Void
    @Environment(\.openWindow) private var openWindow

    private var targets: [IssueRow] {
        workspace.selection.contains(row.issue) ? workspace.selectedRows : [row]
    }

    var body: some View {
        Button("Open") { open(row.issue) }
        Button("Open in New Window") { openWindow(id: WindowID.single, value: row.issue) }
        Divider()
        IssueFields(workspace: workspace, ui: ui, rows: targets)
        Divider()
        Button("Start work…") { ui.sheet = .startWork(row) }.disabled(targets.count > 1)
        Button("Agent availability…") { ui.sheet = .agent(row) }.disabled(targets.count > 1)
        Button("Share…") { ui.sheet = .share(row) }.disabled(targets.count > 1)
        Divider()
        if workspace.views.supported { FilterMenu(workspace: workspace, row: row) }
        Button("Copy key") { Pasteboard.copy(row.key) }
        Divider()
        Button("Delete…", role: .destructive) { Task { await confirmDelete(row, workspace: workspace, ui: ui) } }
            .disabled(targets.count > 1 || !workspace.canWrite)
    }
}

/// Status, priority, person, due date, label and cycle, the same in a row's menu and the
/// menu bar. A check marks the value every issue in `rows` has.
struct IssueFields: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    let rows: [IssueRow]

    var body: some View {
        let ids = rows.map(\.issue)
        Menu("Status") {
            ForEach(IssueStatus.allCases, id: \.self) { status in
                item(Words.status(status.rawValue), { $0.state == status }) { await workspace.mark(status, for: ids) }
            }
        }
        Menu("Priority") {
            ForEach(Priority.allCases, id: \.self) { priority in
                item(Words.priority(priority.rawValue), { $0.level == priority }) { await workspace.setPriority(priority, for: ids) }
            }
        }
        Menu("Assignee") {
            if let me = workspace.me {
                item("Assign to me", { $0.assignee == me.person }) { await workspace.assign(me, for: ids) }
            }
            ForEach(workspace.people.filter { !$0.me }) { person in
                item(person.name, { $0.assignee == person.person }) { await workspace.assign(person, for: ids) }
            }
            item("Unassigned", { $0.assignee == nil }) { await workspace.assign(nil, for: ids) }
        }
        Button("Due…") { ui.sheet = .pickDue(ids) }
        Menu("Label") {
            if let row = rows.first, rows.count == 1 {
                ForEach(workspace.labels, id: \.self) { label in
                    item(label, { $0.labels.contains(label) }) { await workspace.toggleLabel(label, for: row) }
                }
                Divider()
                Button("New Label…") { ui.sheet = .newLabel(row) }
            }
        }
        .disabled(rows.count != 1)
        if workspace.settings?.cycles.enabled == true {
            Menu("Cycle") {
                CycleItems(workspace: workspace, ids: ids, current: Set(rows.map(\.cycle)).count == 1 ? rows[0].cycle : nil)
            }
        }
    }

    private func item(_ title: String, _ has: (IssueRow) -> Bool, _ choose: @escaping @MainActor () async -> Void) -> some View {
        let on = !rows.isEmpty && rows.allSatisfy(has)
        return Toggle(title, isOn: Binding(get: { on }, set: { _ in Task { await choose() } }))
    }
}

enum Pasteboard {
    /// `secret` asks clipboard managers not to keep it, by the convention they follow.
    @MainActor static func copy(_ text: String, secret: Bool = false) {
        let board = NSPasteboard.general
        board.clearContents()
        board.setString(text, forType: .string)
        guard secret else { return }
        for kind in ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"] {
            board.setString("", forType: NSPasteboard.PasteboardType(kind))
        }
    }
}

/// One message above the toolbar with at most one action. Pauses while hovered.
struct ToastView: View {
    let toast: WorkspaceModel.Toast
    let workspace: WorkspaceModel
    let open: (String) -> Void
    @Environment(\.look) private var look
    @State private var hovering = false

    var body: some View {
        HStack(spacing: Gap.panel) {
            Text(toast.message).font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink).lineLimit(4)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, Gap.control)
            Spacer(minLength: 6)
            if let title = toast.actionTitle {
                Button(title) { act() }.buttonStyle(Secondary())
            }
        }
        .padding(.leading, 12).padding(.trailing, 6)
        .frame(minHeight: 40)
        .slab(Palette.raised, radius: 10)
        .onHover { hovering = $0 }
        .task(id: hovering) {
            guard !hovering else { return }
            try? await Task.sleep(for: .seconds(6))
            if !Task.isCancelled, workspace.toast?.id == toast.id { workspace.dismissToast() }
        }
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.updatesFrequently)
        .onAppear { NSAccessibility.post(element: NSApp.mainWindow as Any, notification: .announcementRequested,
                                         userInfo: [.announcement: toast.message, .priority: NSAccessibilityPriorityLevel.medium.rawValue]) }
    }

    private func act() {
        switch toast.action {
        case .undo(let intents): Task { await workspace.undo(intents) }
        case let .restoreComment(issue, comment, revision):
            Task { await workspace.opened(issue)?.restore(comment: comment, revision: revision) }
        case .open(let issue): open(issue)
        case .check(let op): Task { await workspace.check(op) }
        case let .restoreView(ref, definition): Task { await workspace.views.restoreDeleted(ref, definition) }
        case .saveViewCopy(let definition): Task { await workspace.views.keepCopy(definition) }
        case nil: break
        }
        workspace.dismissToast()
    }
}

/// Filter from what you see: this issue's status, priority, person and labels.
struct FilterMenu: View {
    let workspace: WorkspaceModel
    let row: IssueRow

    var body: some View {
        Menu("Filter") {
            choice("status", .string(row.status))
            choice("priority", .string(row.priority))
            choice("assignee", row.assignee.map(Value.string) ?? .null)
            ForEach(row.labels, id: \.self) { label in choice("label", .string(label)) }
        }
    }

    @ViewBuilder private func choice(_ field: String, _ value: Value) -> some View {
        let words = "\(Words.field(field)) \(workspace.valueName(field, value))"
        Button("Only \(words)") { Task { await workspace.views.edit { $0.only(field, value) } } }
        Button("Hide \(words)") { add(Clause(.match(field: field, values: [value]), negated: true)) }
    }

    private func add(_ clause: Clause) {
        Task { await workspace.views.edit { $0.clauses.append(clause) } }
    }
}

/// How a cycle reads in a menu: "Current · Cycle 14 · Dec 9 – 22".
@MainActor
enum CycleWords {
    static func title(_ window: CycleWindow, _ workspace: WorkspaceModel) -> String {
        when(window, workspace).map { "\($0.capitalized) · " + Words.cycle(window) } ?? Words.cycle(window)
    }

    /// "now" for the current cycle, "next" for the one after.
    static func when(_ window: CycleWindow, _ workspace: WorkspaceModel) -> String? {
        let current = workspace.currentCycle
        if window == current { return "now" }
        if let current, window.cycle == current.cycle + 1 { return "next" }
        if current == nil, window == workspace.cycleChoices.first { return "next" }
        return nil
    }
}

/// The cycles to move issues into, as native menu items, then No Cycle.
struct CycleItems: View {
    let workspace: WorkspaceModel
    let ids: [String]
    let current: Int?

    var body: some View {
        ForEach(workspace.cycleChoices) { window in
            Toggle(CycleWords.title(window, workspace), isOn: Binding(
                get: { current == window.cycle },
                set: { _ in Task { await workspace.setCycle(window.cycle, for: ids) } }))
        }
        Divider()
        Toggle("No Cycle", isOn: Binding(get: { current == nil },
                                          set: { _ in Task { await workspace.setCycle(nil, for: ids) } }))
    }
}
