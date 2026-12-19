import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// The small list window: the work at rest, tools on selection.
struct ListWindow: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look
    @Environment(\.build) private var build
    @Environment(\.openWindow) private var openWindow
    @State private var focus: String?
    @State private var anchor: String?
    @State private var draft = ""
    @State private var captureNote: String?
    @FocusState private var listFocused: Bool
    @FocusState private var captureFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            titleRow
            header
            segments
            if ui.capturing { capture }
            list
                .overlay(alignment: .bottom) { menu }
            if !workspace.selection.isEmpty {
                SelectionTools(workspace: workspace, ui: ui, open: open)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
            footer
        }
        .ignoresSafeArea(edges: .top)
        .animation(look.animation(160), value: workspace.selection.isEmpty)
        .overlay(alignment: .bottom) { toast }
        .overlay(alignment: .top) {
            if ui.commands {
                CommandField(app: app, workspace: workspace, ui: ui, open: open)
                    .padding(.top, 34)
                    .padding(.horizontal, 10)
            }
        }
        .sheet(item: Binding(get: { ui.sheet }, set: { ui.sheet = $0 })) { sheet in
            ToolSheetView(sheet: sheet, workspace: workspace, ui: ui)
        }
        .onAppear { listFocused = true }
        .onChange(of: ui.capturing) { _, capturing in
            if capturing { captureFocused = true } else { listFocused = true }
        }
        .onChange(of: ui.commands) { _, showing in if !showing { listFocused = true } }
        .onChange(of: ui.menu) { _, _ in if !ui.commands, !ui.capturing { listFocused = true } }
        .onChange(of: workspace.visibleRows.map(\.issue)) { old, _ in keepFocus(previous: old) }
    }

    // MARK: Header

    private var titleRow: some View {
        ZStack {
            Text("formola").font(look.wordmark(19)).foregroundStyle(Palette.ink)
                .accessibilityAddTraits(.isHeader)
            HStack {
                Spacer()
                Button { startCapture() } label: {
                    Image(systemName: "plus").font(.system(size: 13, weight: .regular)).foregroundStyle(Palette.ink2)
                        .frame(width: 26, height: 26).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("New issue  N")
                .accessibilityLabel("New issue")
                .disabled(!workspace.canWrite)
            }
            .padding(.trailing, 10)
        }
        .frame(height: 30)
    }

    private var header: some View {
        HStack(spacing: 10) {
            FMark(size: 26)
            VStack(alignment: .leading, spacing: 1) {
                Text(workspace.name).font(look.ui(15, .semibold)).foregroundStyle(Palette.ink)
                if let settings = workspace.settings, settings.sample {
                    Text("Sample workspace").font(look.ui(12)).foregroundStyle(Palette.ink3)
                }
            }
            .accessibilityElement(children: .combine)
            Spacer()
            Button { ui.commands = true } label: {
                Image(systemName: "magnifyingglass").font(.system(size: 13)).foregroundStyle(Palette.ink2)
                    .frame(width: 28, height: 28).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Find and commands  ⌘K")
            .accessibilityLabel("Find and commands")
        }
        .padding(.horizontal, 16)
        .padding(.top, 6)
        .padding(.bottom, 12)
    }

    private var segments: some View {
        HStack(spacing: 0) {
            ForEach(WorkspaceModel.Segment.allCases, id: \.self) { segment in
                let selected = workspace.segment == segment
                Button { Task { await workspace.choose(segment) } } label: {
                    Text(segment.title).font(look.ui(12.5, selected ? .medium : .regular))
                        .foregroundStyle(selected ? Palette.ink : Palette.ink3)
                        .frame(maxWidth: .infinity, minHeight: 26)
                        .background {
                            if selected { Color.clear.slab(Palette.raised, radius: 7) }
                        }
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(selected ? .isSelected : [])
            }
        }
        .padding(2)
        .slab(Palette.panel, radius: 9)
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Show")
    }

    // MARK: Capture

    private var capture: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                StatusMark(status: .todo)
                TextField("", text: $draft, prompt: Text("Issue title").foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(look.ui(13))
                    .focused($captureFocused)
                    .onSubmit(create)
                    .onExitCommand { endCapture() }
                    .accessibilityLabel("New issue title")
                Button("Create", action: create)
                    .buttonStyle(.plain).font(look.ui(12, .medium)).foregroundStyle(Palette.ink2)
                    .disabled(draft.trimmingCharacters(in: .whitespaces).isEmpty)
                    .help("Enter to create")
            }
            .padding(.horizontal, 10)
            .frame(height: 34)
            .slab(Palette.raised, radius: 8)
            Text(captureNote ?? "Enter to create · Escape to close")
                .font(look.ui(11.5)).foregroundStyle(captureNote == nil ? Palette.ink3 : Palette.signal)
                .padding(.leading, 10)
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .transition(.opacity)
    }

    private func startCapture() {
        guard workspace.canWrite else { return workspace.show(Words.readOnly) }
        ui.capturing = true
        captureFocused = true
    }

    private func endCapture() {
        draft = ""
        captureNote = nil
        ui.capturing = false
    }

    private func create() {
        let title = draft
        Task {
            switch await workspace.create(title: title) {
            case .visible(let id):
                draft = ""
                captureNote = nil
                focus = id
                anchor = id
            case .outside:
                draft = ""
                captureNote = nil
            case .failed(let message):
                captureNote = message
                captureFocused = true
            }
        }
    }

    // MARK: List

    private var list: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 1, pinnedViews: []) {
                    ForEach(workspace.groups) { group in
                        groupHeader(group)
                        ForEach(group.rows) { row in rowView(row) }
                    }
                    if workspace.hasMore {
                        Quiet(text: "Opening issues").frame(height: 32)
                            .onAppear { Task { await workspace.loadMore() } }
                    }
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 10)
                emptyState
            }
            .scrollContentBackground(.hidden)
            .focusable()
            .focused($listFocused)
            .focusEffectDisabled()
            .onKeyPress(.downArrow) { ui.menu != nil ? menuKey(.move(1)) : move(1, proxy); return .handled }
            .onKeyPress(.upArrow) { ui.menu != nil ? menuKey(.move(-1)) : move(-1, proxy); return .handled }
            .onKeyPress(.space) { if ui.menu == nil { toggleFocused() }; return .handled }
            .onKeyPress(.return) { ui.menu != nil ? menuKey(.choose) : openFocused(); return .handled }
            .onKeyPress(.escape) { return escape() }
            .onKeyPress(characters: .letters, phases: .down) { press in letter(press) }
            .onKeyPress(characters: .decimalDigits, phases: .down) { press in
                guard ui.menu != nil, let number = Int(press.characters) else { return .ignored }
                menuKey(.digit(number))
                return .handled
            }
            .accessibilityLabel("Issues")
        }
    }

    private func groupHeader(_ group: WorkspaceModel.Group) -> some View {
        HStack(spacing: 7) {
            StatusMark(status: group.status, size: 12)
            Text(group.title).font(look.ui(12, .medium)).foregroundStyle(Palette.ink2)
            Text("\(group.count)").font(look.ui(12)).foregroundStyle(Palette.ink3)
        }
        .padding(.horizontal, 10)
        .padding(.top, 10)
        .frame(height: 30, alignment: .bottom)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(group.title), \(group.count)")
        .accessibilityAddTraits(.isHeader)
    }

    private func rowView(_ row: IssueRow) -> some View {
        IssueRowView(row: row, person: workspace.person(row.assignee),
                     selected: workspace.selection.contains(row.issue), focused: focus == row.issue && listFocused,
                     working: workspace.working.contains(row.issue))
            .id(row.issue)
            .contentShape(Rectangle())
            .onTapGesture(count: 2) { open(row.issue) }
            .onTapGesture { click(row) }
            .contextMenu { RowMenu(workspace: workspace, ui: ui, row: row, open: open) }
            .accessibilityAction(named: "Open") { open(row.issue) }
            .accessibilityAction { click(row) }
    }

    @ViewBuilder private var emptyState: some View {
        if workspace.phase == .ready, workspace.rows.isEmpty {
            VStack(spacing: 12) {
                if workspace.segment == .all {
                    Text(Words.emptyWorkspace).multilineTextAlignment(.center)
                    Button("New issue") { startCapture() }.buttonStyle(Secondary())
                } else {
                    Text(Words.noMatches)
                    Text(Words.breathe).foregroundStyle(Palette.ink3)
                    Button("Clear filter") { Task { await workspace.choose(.all) } }.buttonStyle(Secondary())
                }
            }
            .font(look.ui(13)).foregroundStyle(Palette.ink2)
            .padding(.top, 60).padding(.horizontal, 28)
            .frame(maxWidth: .infinity)
        } else if case let .failed(message) = workspace.phase {
            VStack(spacing: 12) {
                Text(message).multilineTextAlignment(.center).foregroundStyle(Palette.ink2)
                Button("Reopen") { Task { await app.reopen() } }.buttonStyle(Secondary())
            }
            .font(look.ui(13)).padding(.top, 60).padding(.horizontal, 28).frame(maxWidth: .infinity)
        }
    }

    // MARK: Footer and feedback

    private var footer: some View {
        HStack(spacing: 7) {
            Circle().fill(workspace.disconnected ? Palette.signal : Palette.ink3).frame(width: 6, height: 6)
            if workspace.disconnected {
                Text("Formola's helper stopped.")
                Button("Reopen") { Task { await app.reopen() } }.buttonStyle(.plain).foregroundStyle(Palette.ink)
            } else {
                // "Saved" only after a confirmed write; before that, just the place.
                Text(workspace.savedOnce ? Words.savedHere : "On this Mac")
            }
            if !workspace.pending.isEmpty {
                Button(workspace.pending.count == 1 ? "1 change to check" : "\(workspace.pending.count) changes to check") {
                    ui.sheet = .pending
                }
                .buttonStyle(.plain).foregroundStyle(Palette.progress)
            }
            Spacer()
            if build.isDevelopment {
                Text("Development build").foregroundStyle(Palette.progress)
                    .help(build.label + ". Unsigned and not notarized. Not a release.")
            }
            if let open = workspace.openCount { Text("\(open) open") }
        }
        .font(look.ui(11.5))
        .foregroundStyle(Palette.ink3)
        .padding(.horizontal, 14)
        .frame(height: 30)
        .overlay(alignment: .top) { Palette.line.frame(height: 1) }
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder private var toast: some View {
        if let toast = workspace.toast {
            ToastView(toast: toast, workspace: workspace, open: open)
                .padding(.horizontal, 12)
                .padding(.bottom, workspace.selection.isEmpty ? 40 : 150)
                .transition(.opacity)
                .id(toast.id)
        }
    }

    /// The open menu sits just above the toolbar, by the tool that opened it.
    @ViewBuilder private var menu: some View {
        if let menu = ui.menu, !workspace.selection.isEmpty {
            ChoiceMenu(title: menu.title, choices: toolChoices(menu, workspace: workspace, ui: ui),
                       command: ui.menuCommand, close: { ui.menu = nil })
                .frame(width: 236)
                .frame(maxWidth: .infinity, alignment: menu == .more ? .trailing : .leading)
                .padding(.horizontal, 12)
                .padding(.bottom, 6)
                .transition(.opacity)
                .id(menu)
        }
    }

    private func menuKey(_ kind: MenuCommand.Kind) { ui.menuCommand = MenuCommand(kind: kind) }

    // MARK: Selection and keys

    private func click(_ row: IssueRow) {
        listFocused = true
        let flags = NSEvent.modifierFlags
        if flags.contains(.command) {
            if workspace.selection.contains(row.issue) { workspace.selection.remove(row.issue) }
            else { workspace.selection.insert(row.issue) }
            anchor = row.issue
        } else if flags.contains(.shift), let anchor, let range = range(from: anchor, to: row.issue) {
            workspace.selection = Set(range)
        } else {
            workspace.selection = workspace.selection == [row.issue] ? [] : [row.issue]
            anchor = row.issue
        }
        focus = row.issue
    }

    private func range(from a: String, to b: String) -> [String]? {
        let ids = workspace.visibleRows.map(\.issue)
        guard let i = ids.firstIndex(of: a), let j = ids.firstIndex(of: b) else { return nil }
        return Array(ids[min(i, j)...max(i, j)])
    }

    private func move(_ step: Int, _ proxy: ScrollViewProxy) {
        let ids = workspace.visibleRows.map(\.issue)
        guard !ids.isEmpty else { return }
        let index = focus.flatMap { ids.firstIndex(of: $0) }.map { $0 + step } ?? (step > 0 ? 0 : ids.count - 1)
        let next = ids[max(0, min(ids.count - 1, index))]
        focus = next
        if NSEvent.modifierFlags.contains(.shift), let anchor, let range = range(from: anchor, to: next) {
            workspace.selection = Set(range)
        }
        proxy.scrollTo(next)
    }

    private func toggleFocused() {
        guard let focus else { return }
        if workspace.selection.contains(focus) { workspace.selection.remove(focus) } else { workspace.selection.insert(focus) }
        anchor = focus
    }

    private func openFocused() {
        if let focus { open(focus) } else if let single = workspace.single { open(single.issue) }
    }

    private func escape() -> KeyPress.Result {
        if ui.menu != nil { ui.menu = nil; return .handled }
        if ui.capturing { endCapture(); return .handled }
        if !workspace.selection.isEmpty { workspace.selection = []; return .handled }
        return .ignored
    }

    /// Printable shortcuts act only here, with no text field or menu holding the key.
    private func letter(_ press: KeyPress) -> KeyPress.Result {
        // Unshifted letters only, and object actions need a selection, not just focus.
        guard press.modifiers.isDisjoint(with: [.command, .control, .option, .shift]) else { return .ignored }
        switch press.characters.lowercased() {
        case "n": startCapture()
        case "s": showMenu(.status)
        case "p": showMenu(.priority)
        case "a": showMenu(.assign)
        case "d": showMenu(.due)
        default: return .ignored
        }
        return .handled
    }

    private func showMenu(_ menu: ToolMenu) {
        guard !workspace.selection.isEmpty else { return }
        ui.menu = menu
    }

    /// When the focused row leaves the list, focus the next row, then the previous one,
    /// then New issue.
    private func keepFocus(previous ids: [String]) {
        guard let focus, !workspace.visibleRows.contains(where: { $0.issue == focus }),
              let index = ids.firstIndex(of: focus) else { return }
        let remaining = Set(workspace.visibleRows.map(\.issue))
        let next = ids[(index + 1)...].first(where: remaining.contains) ?? ids[..<index].last(where: remaining.contains)
        self.focus = next
        if next == nil { startCapture() }
    }

    private func open(_ issue: String) {
        workspace.open(issue)
        openWindow(id: WindowID.issue)
    }
}

/// One issue in the list: status, title and only the signals that matter now.
struct IssueRowView: View {
    let row: IssueRow
    let person: Person?
    let selected: Bool
    let focused: Bool
    let working: Bool
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: 9) {
            StatusMark(status: row.state)
            Text(row.title)
                .font(look.ui(13))
                .foregroundStyle(row.state == .done || row.state == .canceled ? Palette.ink3 : Palette.ink)
                .strikethrough(row.state == .done, color: Palette.ink3)
                .lineLimit(1)
            Spacer(minLength: 6)
            if row.needsReview {
                Text("Review conflict").font(look.ui(11)).foregroundStyle(Palette.progress)
            }
            if let due = row.due, row.state?.isOpen == true, let hint = Words.dueHint(due) {
                Text(hint).font(look.ui(11)).foregroundStyle(hint == "Late" ? Palette.signal : Palette.ink3)
                    .help(Words.shortDate(due))
            }
            if row.level == .urgent || row.level == .high { PriorityMark(priority: row.level) }
            if working { ProgressView().controlSize(.mini) }
            Avatar(person: person)
        }
        .padding(.horizontal, 10)
        .frame(minHeight: look.rowHeight)
        .background {
            if selected { Color.clear.slab(Palette.raised, radius: 8) }
        }
        .overlay {
            if focused {
                RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Color.white, lineWidth: 2).padding(-2)
            }
        }
        .animation(look.animation(100), value: selected)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityAddTraits(selected ? [.isSelected, .isButton] : .isButton)
    }

    private var label: String {
        var parts = [row.key, row.title, Words.status(row.status)]
        if row.level == .urgent || row.level == .high { parts.append(Words.priority(row.priority)) }
        if let person { parts.append("assigned to \(person.name)") }
        if let due = row.due { parts.append("due \(Words.shortDate(due))") }
        if row.needsReview { parts.append("review conflict") }
        return parts.joined(separator: ", ")
    }
}
