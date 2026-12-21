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
    /// The focus ring shows only while the keyboard moves through the list. A click
    /// selects without it, and Escape puts it away.
    @State private var keyboardFocus = false
    /// The last row clicked and when, so a second click on it opens without delaying the first.
    @State private var lastClick: (issue: String, time: Date)?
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
            if ui.capturing && !captureInPlace { capture }
            list
                .overlayPreferenceValue(StatusAnchors.self) { anchors in
                    GeometryReader { geometry in menu(anchors, geometry) }
                        .animation(look.animation(100), value: ui.menu)
                        .animation(look.animation(100), value: ui.menuAnchor)
                }
            if !workspace.selection.isEmpty {
                SelectionTools(workspace: workspace, ui: ui, open: open)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
            footer
        }
        .ignoresSafeArea(edges: .top)
        .animation(look.animation(160), value: workspace.selection.isEmpty)
        .animation(look.animation(120), value: ui.capturing)
        .overlay(alignment: .bottom) {
            ZStack(alignment: .bottom) { toast }
                .animation(look.animation(120), value: visibleToast?.id)
        }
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
                WorkspaceMenu(app: app, workspace: workspace)
                if let settings = workspace.settings, settings.sample {
                    Text("Sample workspace").font(look.ui(12)).foregroundStyle(Palette.ink3)
                }
            }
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
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(captureFocused ? Palette.ink3 : Color.clear, lineWidth: 1))
            Text(captureNote ?? "Enter to create · Escape to close")
                .font(look.ui(11.5)).foregroundStyle(captureNote == nil ? Palette.ink3 : Palette.signal)
                .padding(.leading, 10)
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .transition(.opacity)
    }

    /// With no issues yet, the title field opens where New issue was, not at the top.
    private var captureInPlace: Bool {
        workspace.phase == .ready && workspace.rows.isEmpty && workspace.segment == .all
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

    /// Enter empties the field at once, so a second Enter can't make a second copy. The
    /// text comes back if the engine didn't save it.
    private func create() {
        let title = draft
        let blank = title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if !blank { draft = "" }
        captureNote = nil
        Task {
            switch await workspace.create(title: title) {
            case .visible(let id):
                focus = id
                anchor = id
                // The field moves from the empty state to the top; keep typing in it.
                Task { captureFocused = true }
            case .outside:
                break
            case .failed(let message):
                if draft.isEmpty { draft = title }
                captureNote = message
                captureFocused = true
            }
        }
    }

    // MARK: List

    private var list: some View {
        GeometryReader { visible in
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(spacing: 0) {
                        // One ForEach, one identity per row: a row that changes group moves instead
                        // of leaving a stale copy behind in its old group.
                        LazyVStack(alignment: .leading, spacing: 1, pinnedViews: []) {
                            ForEach(lines) { line in
                                switch line {
                                case .header(let group): groupHeader(group)
                                case .row(let row): rowView(row)
                                }
                            }
                            if workspace.hasMore {
                                Quiet(text: "Opening issues").frame(height: 32)
                                    .onAppear { Task { await workspace.loadMore() } }
                            }
                        }
                        .padding(.horizontal, 8)
                        .padding(.bottom, 10)
                        .animation(look.animation(180), value: lines.map(\.id))
                        emptyState
                    }
                    // Empty space behind the rows takes the clicks the rows don't, to clear the
                    // selection. Each row keeps its own single click.
                    .frame(minHeight: visible.size.height, alignment: .top)
                    .background {
                        Button(action: clearSelection) { Color.clear.contentShape(Rectangle()) }
                            .buttonStyle(Bare())
                            .accessibilityHidden(true)
                    }
                }
                .scrollContentBackground(.hidden)
                .focusable()
                .focused($listFocused)
                .focusEffectDisabled()
                // The title field can sit inside the list (an empty workspace). While it has
                // focus every key is the field's: letters, space, arrows and Return (dev.25).
                .onKeyPress(.downArrow) {
                    guard !captureFocused else { return .ignored }
                    ui.menu != nil ? menuKey(.move(1)) : move(1, proxy); return .handled
                }
                .onKeyPress(.upArrow) {
                    guard !captureFocused else { return .ignored }
                    ui.menu != nil ? menuKey(.move(-1)) : move(-1, proxy); return .handled
                }
                .onKeyPress(.space) {
                    guard !captureFocused else { return .ignored }
                    if ui.menu == nil { keyboardFocus = true; toggleFocused() }; return .handled
                }
                .onKeyPress(.return) {
                    guard !captureFocused else { return .ignored }
                    ui.menu != nil ? menuKey(.choose) : openFocused(); return .handled
                }
                .onKeyPress(.escape) { return escape() }
                .onKeyPress(characters: .letters, phases: .down) { press in captureFocused ? .ignored : letter(press) }
                .onKeyPress(characters: .decimalDigits, phases: .down) { press in
                    guard !captureFocused, ui.menu != nil, let number = Int(press.characters) else { return .ignored }
                    menuKey(.digit(number))
                    return .handled
                }
                .accessibilityLabel("Issues")
            }
        }
    }

    private enum Line: Identifiable {
        case header(WorkspaceModel.Group)
        case row(IssueRow)
        var id: String {
            switch self {
            case .header(let group): "group/" + group.id
            case .row(let row): row.issue
            }
        }
    }

    private var lines: [Line] { workspace.groups.flatMap { [Line.header($0)] + $0.rows.map(Line.row) } }

    private func groupHeader(_ group: WorkspaceModel.Group) -> some View {
        HStack(spacing: 7) {
            StatusMark(status: group.status, size: 12).help(group.title)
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

    /// Each row is a button: a click acts on mouse-up with no double-click wait, and a
    /// second click on the same row opens it. The status mark inside is its own button.
    private func rowView(_ row: IssueRow) -> some View {
        Button { tap(row) } label: {
            IssueRowView(row: row, person: workspace.person(row.assignee),
                         selected: workspace.selection.contains(row.issue),
                         ring: keyboardFocus && focus == row.issue && listFocused,
                         working: workspace.working.contains(row.issue),
                         changeStatus: { changeStatus(row) })
                .contentShape(Rectangle())
        }
        .buttonStyle(Bare())
        .contextMenu { RowMenu(workspace: workspace, ui: ui, row: row, open: open) }
        .accessibilityAction(named: "Open") { open(row.issue) }
        .accessibilityAction(named: "Change status") { changeStatus(row) }
    }

    @ViewBuilder private var emptyState: some View {
        if workspace.phase == .ready, workspace.rows.isEmpty {
            VStack(spacing: 12) {
                if workspace.segment == .all {
                    Text(Words.emptyWorkspace).multilineTextAlignment(.center)
                    if ui.capturing {
                        capture.padding(.horizontal, -12)
                    } else {
                        Button("New issue") { startCapture() }.buttonStyle(Secondary())
                    }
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

    /// One popup at a time: the toast steps aside while a menu or the command field is open
    /// and comes back when it closes.
    private var visibleToast: WorkspaceModel.Toast? {
        ui.menu == nil && !ui.commands ? workspace.toast : nil
    }

    @ViewBuilder private var toast: some View {
        if let toast = visibleToast {
            ToastView(toast: toast, workspace: workspace, open: open)
                .padding(.horizontal, 12)
                .padding(.bottom, workspace.selection.isEmpty ? 40 : 150)
                .transition(.opacity.combined(with: .offset(y: 8)))
                .id(toast.id)
        }
    }

    /// The open menu sits just above the toolbar, by the tool that opened it. A Status menu
    /// opened from a row's mark sits beside that mark, below it or above when there's no room.
    @ViewBuilder private func menu(_ anchors: [String: Anchor<CGRect>], _ geometry: GeometryProxy) -> some View {
        if let menu = ui.menu, !workspace.selection.isEmpty {
            let choices = toolChoices(menu, workspace: workspace, ui: ui)
            let view = ChoiceMenu(title: menu.title, choices: choices, command: ui.menuCommand, close: { ui.menu = nil })
                .frame(width: 236)
            if menu == .status, let id = ui.menuAnchor, let anchor = anchors[id] {
                let mark = geometry[anchor]
                let height = CGFloat(choices.count) * 29 + 9
                let below = mark.maxY + 4 + height <= geometry.size.height
                view
                    .offset(x: max(8, mark.minX - 6), y: below ? mark.maxY + 4 : max(0, mark.minY - 4 - height))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .transition(.opacity.combined(with: .scale(scale: 0.97, anchor: below ? .top : .bottom)))
                    .id("anchored-" + id)
            } else {
                view
                    .frame(maxWidth: .infinity, alignment: menu == .more ? .trailing : .leading)
                    .padding(.horizontal, 12)
                    .padding(.bottom, 6)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                    .transition(.opacity.combined(with: .scale(scale: 0.97, anchor: .bottom)))
                    .id(menu)
            }
        }
    }

    private func menuKey(_ kind: MenuCommand.Kind) { ui.menuCommand = MenuCommand(kind: kind) }

    // MARK: Selection and keys

    /// A second click on the same row within the system's double-click time opens it.
    private func tap(_ row: IssueRow) {
        let now = Date()
        if let lastClick, lastClick.issue == row.issue, now.timeIntervalSince(lastClick.time) <= NSEvent.doubleClickInterval {
            self.lastClick = nil
            workspace.selection = [row.issue]
            anchor = row.issue
            focus = row.issue
            open(row.issue)
            return
        }
        lastClick = (row.issue, now)
        click(row)
    }

    /// Clicking the status mark selects that issue and opens Status beside the mark.
    private func changeStatus(_ row: IssueRow) {
        if ui.menu == .status, ui.menuAnchor == row.issue { ui.menu = nil; return }
        listFocused = true
        keyboardFocus = false
        workspace.selection = [row.issue]
        anchor = row.issue
        focus = row.issue
        ui.menu = .status
        ui.menuAnchor = row.issue
    }

    /// A click outside the rows clears the selection and closes an open menu.
    private func clearSelection() {
        listFocused = true
        ui.menu = nil
        keyboardFocus = false
        workspace.selection = []
    }

    private func click(_ row: IssueRow) {
        listFocused = true
        keyboardFocus = false
        ui.menu = nil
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
        keyboardFocus = true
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
        if !workspace.selection.isEmpty || keyboardFocus {
            workspace.selection = []
            keyboardFocus = false
            return .handled
        }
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
    /// The keyboard focus ring, separate from selection.
    let ring: Bool
    let working: Bool
    var changeStatus: () -> Void = {}
    @Environment(\.look) private var look
    @State private var hoveringMark = false
    /// A write that takes longer than 300 ms shows a spinner; ordinary local saves never do.
    @State private var slow = false

    var body: some View {
        HStack(spacing: 9) {
            Button(action: changeStatus) {
                StatusMark(status: row.state)
                    .frame(width: 24, height: 24)
                    .background {
                        if hoveringMark { RoundedRectangle(cornerRadius: 6, style: .continuous).fill(Palette.line2) }
                    }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { hoveringMark = $0 }
            .help("\(Words.status(row.status)). Change status  S")
            .anchorPreference(key: StatusAnchors.self, value: .bounds) { [row.issue: $0] }
            .padding(.horizontal, -5)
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
            if let level = row.level, level != Priority.none { PriorityMark(priority: level).help(Words.priority(row.priority)) }
            if working, slow { ProgressView().controlSize(.mini) }
            Avatar(person: person)
        }
        .padding(.horizontal, 10)
        .frame(minHeight: look.rowHeight)
        .background {
            if selected { Color.clear.slab(Palette.raised, radius: 8) }
        }
        .overlay {
            // Inside the row, in the system focus color, so it covers nothing around it.
            if ring {
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(Color(nsColor: .keyboardFocusIndicatorColor), lineWidth: 2)
            }
        }
        .animation(look.animation(100), value: selected)
        .animation(look.animation(100), value: ring)
        .task(id: working) {
            slow = false
            guard working else { return }
            try? await Task.sleep(for: .milliseconds(300))
            if !Task.isCancelled { slow = true }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityAddTraits(selected ? [.isSelected, .isButton] : .isButton)
    }

    private var label: String {
        var parts = [row.key, row.title, Words.status(row.status)]
        if let level = row.level, level != Priority.none { parts.append(Words.priority(row.priority)) }
        if let person { parts.append(person.me ? "assigned to you" : "assigned to \(person.name)") }
        if let due = row.due { parts.append("due \(Words.shortDate(due))") }
        if row.needsReview { parts.append("review conflict") }
        if working { parts.append("saving") }
        return parts.joined(separator: ", ")
    }
}

/// A button that draws only its label: rows and empty space show their own states.
struct Bare: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { configuration.label }
}

/// Where each visible row's status mark is, so its Status menu can open beside it.
struct StatusAnchors: PreferenceKey {
    static var defaultValue: [String: Anchor<CGRect>] { [:] }
    static func reduce(value: inout [String: Anchor<CGRect>], nextValue: () -> [String: Anchor<CGRect>]) {
        value.merge(nextValue()) { $1 }
    }
}

/// The workspace name is a menu: every workspace, the open one checked, then New
/// Workspace and Open a Copy. It shows with one workspace too (decision 48).
struct WorkspaceMenu: View {
    let app: AppModel
    let workspace: WorkspaceModel
    @Environment(\.look) private var look

    var body: some View {
        Menu {
            WorkspaceChoices(app: app)
        } label: {
            HStack(spacing: 5) {
                Text(workspace.name).font(look.ui(15, .semibold)).foregroundStyle(Palette.ink).lineLimit(1)
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold)).foregroundStyle(Palette.ink3)
            }
            .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .disabled(app.busy)
        .help("Switch workspace")
        .accessibilityLabel("Workspace, \(workspace.name)")
        .accessibilityHint("Switch to another workspace, make a new one or open a copy")
    }
}

/// The same choices in the header menu and in the menu bar's Switch Workspace.
struct WorkspaceChoices: View {
    let app: AppModel

    var body: some View {
        ForEach(app.registrations, id: \.workspace) { registration in
            Toggle(registration.name, isOn: Binding(
                get: { app.workspace?.engine.workspace == registration.workspace },
                set: { on in if on { Task { await app.open(registration) } } }))
        }
        Divider()
        Button("New Workspace…") { Task { await app.closeToFirstRun() } }
        Menu("Open a Copy") {
            Button("Formola Export…") { CopyPanel.open(app, archive: false) }
            Button("Formola Archive…") { CopyPanel.open(app, archive: true) }
        }
    }
}
