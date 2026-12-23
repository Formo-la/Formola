import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Menu bar commands. Each key comes from the approved key map; nothing else has one.
/// What the windows' own small controls do is here too, so nothing hides behind a button.
struct FormolaCommands: Commands {
    let app: AppModel
    let ui: ListUI
    let syncUI: SyncUI
    @FocusedValue(\.issueTarget) private var issueTarget
    @FocusedBinding(\.propertiesShown) private var propertiesShown
    @FocusedBinding(\.addingSubIssue) private var addingSubIssue
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings

    private var workspace: WorkspaceModel? { app.workspace }

    /// The open issue when its window is key, otherwise the selected rows, with the state
    /// of the window that shows them.
    private var targets: (rows: [IssueRow], ui: ListUI) {
        guard let workspace else { return ([], ui) }
        if let issueTarget, let row = workspace.opened(issueTarget.issue)?.detail?.row {
            return ([row], issueTarget.ui)
        }
        return (workspace.selectedRows, ui)
    }

    private var target: (IssueRow, ListUI)? {
        let (rows, ui) = targets
        return rows.count == 1 ? (rows[0], ui) : nil
    }

    private func reveal() { openWindow(id: WindowID.list) }

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button("New Issue") {
                reveal()
                ui.capturing = true
            }
            .disabled(workspace?.canWrite != true)
        }
        CommandGroup(before: .toolbar) {
            ViewCommands(workspace: workspace, ui: ui, reveal: reveal)
            Divider()
            Button(propertiesShown == true ? "Hide Properties" : "Show Properties") {
                if let shown = propertiesShown { propertiesShown = !shown }
            }
            .disabled(propertiesShown == nil)
            Divider()
        }
        CommandMenu("Issue") {
            Button("Find and Commands…") {
                reveal()
                ui.commands.toggle()
            }
            .keyboardShortcut("k", modifiers: .command)
            .disabled(workspace == nil)
            Divider()
            Button("Open") {
                guard let workspace, let row = target?.0 else { return }
                workspace.open(row.issue)
                openWindow(id: WindowID.issue)
            }
            .disabled(target == nil || issueTarget != nil)
            Button("Open in New Window") { if let row = target?.0 { openWindow(id: WindowID.single, value: row.issue) } }
                .disabled(target == nil)
            Divider()
            if let workspace {
                IssueFields(workspace: workspace, ui: targets.ui, rows: targets.rows)
                    .disabled(targets.rows.isEmpty || !workspace.canWrite)
                Button("Add Sub-issue") { addingSubIssue = true }
                    .disabled(addingSubIssue == nil || !workspace.canWrite)
                Divider()
            }
            Button("Start Work…") { if case let (row, ui)? = target { ui.sheet = .startWork(row) } }
                .keyboardShortcut("b", modifiers: .command)
                .disabled(target == nil)
            Button("Agent Availability…") { if case let (row, ui)? = target { ui.sheet = .agent(row) } }
                .keyboardShortcut("r", modifiers: .command)
                .disabled(target == nil)
            Button("Share…") { if case let (row, ui)? = target { ui.sheet = .share(row) } }
                .keyboardShortcut("l", modifiers: .command)
                .disabled(target == nil)
            Button("Copy Key") { if let row = target?.0 { Pasteboard.copy(row.key) } }
                .disabled(target == nil)
            Button("Copy Link") { if let workspace, let row = target?.0 { Pasteboard.copy(workspace.link(row)) } }
                .disabled(target == nil)
            Divider()
            Button("Delete…") {
                // In text, Command-Delete keeps its editing meaning.
                if NSApp.keyWindow?.firstResponder is NSText {
                    NSApp.sendAction(#selector(NSResponder.deleteToBeginningOfLine(_:)), to: nil, from: nil)
                    return
                }
                guard let workspace, case let (row, ui)? = target else { return }
                Task { await confirmDelete(row, workspace: workspace, ui: ui) }
            }
            .keyboardShortcut(.delete, modifiers: .command)
            .disabled(target == nil || workspace?.canWrite != true)
        }
        CommandMenu("Workspace") {
            Button("Changes to Check…") {
                reveal()
                ui.sheet = .pending
            }
            .disabled(workspace?.pending.isEmpty != false)
            Button("Trash") { openWindow(id: WindowID.trash) }.disabled(workspace == nil)
            Divider()
            Button(workspace?.sync.isSetUp == true ? "Sync and Devices…" : "Sync…") {
                syncUI.page = .overview
                openWindow(id: WindowID.sync)
            }
            .disabled(workspace == nil || !app.canSync)
            Button("Account…") {
                syncUI.settingsTab = "account"
                openSettings()
            }
            Button("Invite Someone…") {
                syncUI.addPerson()
                openWindow(id: WindowID.sync)
            }.disabled(workspace?.sync.canInvite != true)
            Button("Add a Device…") {
                if let me = workspace?.me { syncUI.addDevice(for: me); openWindow(id: WindowID.sync) }
            }.disabled(workspace?.sync.canInvite != true || workspace?.me == nil)
            Button("Sync Now") { workspace?.sync.syncNow() }.disabled(workspace?.sync.isConnected != true)
            Button(workspace?.sync.status?.paused == true ? "Resume Sync" : "Pause Sync") {
                guard let sync = workspace?.sync, let paused = sync.status?.paused else { return }
                Task { await sync.setPaused(!paused) }
            }
            .disabled(workspace?.sync.canPause != true)
            Divider()
            Menu("Switch Workspace") {
                ForEach(app.registrations, id: \.workspace) { registration in
                    Toggle(registration.name, isOn: Binding(
                        get: { app.workspace?.engine.workspace == registration.workspace },
                        set: { on in if on { reveal(); Task { await app.open(registration) } } }))
                }
            }
            .disabled(app.busy || app.registrations.isEmpty)
            Button("New Workspace…") { reveal(); Task { await app.closeToFirstRun() } }
                .disabled(app.busy)
            Button("Join a Workspace…") { openWindow(id: WindowID.join) }.disabled(app.busy || !app.canSync)
            Menu("Open a Copy") {
                Button("Formola Export…") { reveal(); CopyPanel.open(app, archive: false) }
                Button("Formola Archive…") { reveal(); CopyPanel.open(app, archive: true) }
            }
            .disabled(app.busy)
        }
    }
}

/// The View menu: the tabs in order with ⌘1 to ⌘9, then everything the view controls in
/// the window do, for the view shown. While a workspace is open, what doesn't apply is
/// dimmed, never missing.
struct ViewCommands: View {
    let workspace: WorkspaceModel?
    let ui: ListUI
    /// Brings the list window forward, where every one of these acts.
    let reveal: @MainActor () -> Void

    private var views: ViewsModel? { workspace?.views }
    /// As in the window: views need the helper's support and issues to show.
    private var ready: Bool { views?.supported == true && workspace?.hasNoIssues == false }

    var body: some View {
        let edited = ready && views?.isEdited == true
        let fresh = views.map { $0.isFresh($0.selected) } == true
        let savable = views?.canSave == true
        let tabs = Array((views?.tabs ?? WorkspaceModel.Segment.allCases.map(ViewRef.builtin)).prefix(9))
        ForEach(Array(tabs.enumerated()), id: \.element) { index, ref in
            Toggle(name(ref), isOn: Binding(get: { views?.selected == ref }, set: { _ in
                reveal()
                Task { await workspace?.select(ref) }
            }))
            .keyboardShortcut(KeyEquivalent(Character("\(index + 1)")), modifiers: .command)
            .disabled(workspace == nil)
        }
        Menu("Saved Views") { if let workspace { SavedViews(workspace: workspace, reveal: reveal) } }.disabled(!ready)
        Divider()
        Button("Filter…") { reveal(); ui.adding = true }.disabled(!ready)
        Menu("Group By") {
            ForEach(ViewDefinition.Grouping.allCases, id: \.self) { grouping in
                choice(Words.grouping(grouping), on: views?.current?.grouping == grouping) { $0.grouping = grouping }
            }
        }
        .disabled(!ready)
        Menu("Layout") {
            choice("List", on: views?.current?.layout != "board") { $0.layout = $0.layout == nil ? nil : "list" }
            choice("Board", on: views?.current?.layout == "board") { $0.layout = "board" }
        }
        .disabled(!ready)
        Button(workspace?.showsClosed == true ? "Hide Done" : "Show Done") {
            guard let workspace else { return }
            reveal()
            Task { await workspace.setShowDone(!workspace.showsClosed) }
        }
        .disabled(workspace == nil)
        Button("Display…") { reveal(); ui.display = true }.disabled(!ready)
        Divider()
        Button("New View") { reveal(); Task { await views?.startNew() } }.disabled(!ready || !savable)
        Button("Save View") { reveal(); if let views { ui.save(views) } }.disabled(!edited || !savable)
        Button("Save as New View") { reveal(); Task { await views?.startNew(from: views?.current) } }
            .disabled(!edited || fresh || !savable)
        Button(fresh ? "Discard New View" : "Revert View") { reveal(); Task { await views?.revert() } }.disabled(!edited)
        if let workspace {
            Divider()
            ViewActions(workspace: workspace, ui: ui, ref: workspace.views.selected, reveal: reveal).disabled(!ready)
            Divider()
            ResetTabs(views: workspace.views).disabled(!ready)
        }
    }

    private func name(_ ref: ViewRef) -> String { views?.name(ref).nilIfEmpty ?? ref.segment?.title ?? Words.untitledView }

    private func choice(_ title: String, on: Bool, _ change: @escaping @MainActor (inout ViewDefinition) -> Void) -> some View {
        Toggle(title, isOn: Binding(get: { on }, set: { _ in
            reveal()
            Task { await views?.edit { change(&$0) } }
        }))
    }
}

/// One field for finding issues and doing things, scoped to this workspace and selection.
struct CommandField: View {
    let app: AppModel
    let workspace: WorkspaceModel
    let ui: ListUI
    let open: (String) -> Void
    @Environment(\.look) private var look
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings
    @Environment(SyncUI.self) private var syncUI: SyncUI?
    @State private var query = ""
    @State private var issues: [IssueRow] = []
    @State private var highlighted = 0
    /// The words `issues` answers, and the height while newer ones are still being looked up.
    @State private var answered: String?
    @State private var held: CGFloat = 0
    /// The row the arrow keys moved to, kept in sight.
    @State private var followed: String?
    @FocusState private var focused: Bool

    private struct Action: Identifiable {
        let id: String
        let title: String
        let key: String?
        let run: () -> Void
    }

    private var actions: [Action] {
        var list: [Action] = [
            Action(id: "new", title: "New issue", key: nil) { ui.capturing = true },
            Action(id: "all", title: "Show all", key: nil) { Task { await workspace.choose(.all) } },
            Action(id: "mine", title: "Show mine", key: nil) { Task { await workspace.choose(.mine) } },
            Action(id: "urgent", title: "Show urgent", key: nil) { Task { await workspace.choose(.urgent) } },
            Action(id: "done", title: workspace.showsClosed ? "Hide done" : "Show done", key: nil) {
                Task { await workspace.setShowDone(!workspace.showsClosed) }
            },
            Action(id: "trash", title: "Trash", key: nil) { openWindow(id: WindowID.trash) },
        ]
        if app.canSync {
            list += [
                Action(id: "sync", title: workspace.sync.isSetUp ? "Sync and devices…" : "Turn on sync…", key: nil) {
                    openWindow(id: WindowID.sync)
                },
                Action(id: "join", title: "Join a workspace…", key: nil) { openWindow(id: WindowID.join) },
            ]
        }
        if let syncUI {
            list.append(Action(id: "account", title: "Account settings…", key: nil) {
                syncUI.settingsTab = "account"
                openSettings()
            })
        }
        if let syncUI, workspace.sync.canInvite {
            list.append(Action(id: "invite", title: "Invite someone…", key: nil) {
                syncUI.addPerson()
                openWindow(id: WindowID.sync)
            })
            if let me = workspace.me {
                list.append(Action(id: "device", title: "Add a device…", key: nil) {
                    syncUI.addDevice(for: me)
                    openWindow(id: WindowID.sync)
                })
            }
        }
        if workspace.sync.isConnected {
            list.append(Action(id: "syncNow", title: "Sync now", key: nil) { workspace.sync.syncNow() })
        }
        if workspace.sync.canPause, let paused = workspace.sync.status?.paused {
            list.append(Action(id: "pause", title: paused ? "Resume sync" : "Pause sync", key: nil) {
                Task { await workspace.sync.setPaused(!paused) }
            })
        }
        list += viewActions
        // Workspaces are things to do here too, so switching never needs the menu bar.
        for registration in app.registrations where registration.workspace != workspace.engine.workspace {
            list.append(Action(id: "switch/" + registration.workspace, title: "Switch to \(registration.name)", key: nil) {
                Task { await app.open(registration) }
            })
        }
        list += [
            Action(id: "newWorkspace", title: "New workspace…", key: nil) { Task { await app.closeToFirstRun() } },
            Action(id: "copyExport", title: "Open a copy of an export…", key: nil) { CopyPanel.open(app, archive: false) },
            Action(id: "copyArchive", title: "Open a copy of an archive…", key: nil) { CopyPanel.open(app, archive: true) },
        ]
        if !workspace.selection.isEmpty {
            list += [
                // Single-letter keys work in the list, not here, so none are shown.
                Action(id: "status", title: "Status…", key: nil) { ui.menu = .status },
                Action(id: "priority", title: "Priority…", key: nil) { ui.menu = .priority },
                Action(id: "assign", title: "Assign…", key: nil) { ui.menu = .assign },
                Action(id: "due", title: "Due…", key: nil) { ui.menu = .due },
            ]
            if workspace.settings?.cycles.enabled == true {
                list.append(Action(id: "cycle", title: "Move to cycle…", key: nil) { ui.menu = .cycle })
            }
        }
        if let row = workspace.single {
            list += [
                Action(id: "start", title: "Start work…", key: "⌘B") { ui.sheet = .startWork(row) },
                Action(id: "agent", title: "Agent availability…", key: "⌘R") { ui.sheet = .agent(row) },
                Action(id: "share", title: "Share…", key: "⌘L") { ui.sheet = .share(row) },
                Action(id: "delete", title: "Delete…", key: "⌘⌫") { Task { await confirmDelete(row, workspace: workspace, ui: ui) } },
            ]
        }
        let needle = query.trimmingCharacters(in: .whitespaces).lowercased()
        return needle.isEmpty ? list : list.filter { $0.title.lowercased().contains(needle) }
    }

    /// Every view by name, and Filter, Group by, Display, Save, Revert (decision 49).
    private var viewActions: [Action] {
        let views = workspace.views
        guard views.supported, !workspace.hasNoIssues else { return [] }
        var list: [Action] = []
        // Recent views first, then the rest by name.
        var listed = Set<ViewRef>()
        let named = [ViewScope.personal, .shared].flatMap { views.catalog?.sorted($0).map(\.ref) ?? [] }
        for ref in views.recentViews + named where ref != views.selected && listed.insert(ref).inserted {
            let index = views.tabs.firstIndex(of: ref)
            list.append(Action(id: "view/" + ref.reference, title: "View: \(views.name(ref))",
                               key: index.flatMap { $0 < 9 ? "⌘\($0 + 1)" : nil }) {
                Task { await workspace.select(ref) }
            })
        }
        list += [
            Action(id: "filter", title: "Filter…", key: nil) { ui.adding = true },
            Action(id: "groupStatus", title: "Group by status", key: nil) { Task { await views.edit { $0.grouping = .status } } },
            Action(id: "groupPriority", title: "Group by priority", key: nil) { Task { await views.edit { $0.grouping = .priority } } },
            Action(id: "groupNone", title: "No grouping", key: nil) { Task { await views.edit { $0.grouping = .none } } },
            Action(id: "display", title: "Display…", key: nil) { ui.display = true },
            Action(id: "newView", title: "New view", key: nil) { Task { await views.startNew() } },
        ]
        if views.isEdited {
            list.append(Action(id: "saveView", title: "Save view", key: nil) { ui.save(views) })
            if !views.isFresh(views.selected) {
                list.append(Action(id: "saveNewView", title: "Save as new view", key: nil) {
                    Task { await views.startNew(from: views.current) }
                })
            }
            list.append(Action(id: "revertView", title: "Revert view", key: nil) { Task { await views.revert() } })
        }
        let selected = views.selected
        if views.canUnpin(selected) {
            list.append(Action(id: "pinView", title: "Unpin \(views.name(selected)) from tabs", key: nil) {
                Task { await views.unpin(selected) }
            })
        } else if !views.isPinned(selected), !views.isFresh(selected) {
            list.append(Action(id: "pinView", title: "Pin \(views.name(selected)) to tabs", key: nil) { views.pin(selected) })
        }
        if views.canResetTabs {
            list.append(Action(id: "resetTabs", title: "Reset tabs", key: nil) { views.resetTabs() })
        }
        if selected.scope != .builtin, !views.isFresh(selected) {
            if views.canWrite(selected) {
                list.append(Action(id: "renameView", title: "Rename view", key: nil) { ui.rename(selected, in: workspace) })
                list.append(Action(id: "deleteView", title: "Delete view…", key: nil) { ui.viewSheet = .delete(selected) })
            }
            if selected.scope == .personal, views.canShare {
                list.append(Action(id: "shareView", title: "Share view with \(workspace.name)", key: nil) {
                    Task { await views.copy(selected, to: .shared) }
                })
            }
            if views.canSave {
                list.append(Action(id: "duplicateView", title: "Duplicate view", key: nil) {
                    Task { await views.copy(selected, to: .personal) }
                })
            }
        }
        return list
    }

    // MARK: Height

    private static let rowHeight: CGFloat = 30
    private static let headingHeight: CGFloat = 24
    private static let emptyHeight: CGFloat = 40
    private static let inset: CGFloat = 6
    private static let gap: CGFloat = 1
    static let tallest: CGFloat = 320

    /// What the results need, up to the tallest. Rows and headings are fixed, so the panel
    /// knows its height as soon as it knows its results.
    static func height(issues: Int, actions: Int) -> CGFloat {
        let headings = [issues, actions].filter { $0 > 0 }.count
        guard headings > 0 else { return emptyHeight + inset * 2 }
        let rows = issues + actions
        let content = CGFloat(rows) * rowHeight + CGFloat(headings) * headingHeight + CGFloat(rows + headings - 1) * gap
        return min(tallest, content + inset * 2)
    }

    var body: some View {
        let actions = self.actions
        // Until the issues for the typed words arrive the panel can grow but not shrink, so
        // it settles once instead of twice.
        let needed = Self.height(issues: issues.count, actions: actions.count)
        let height = answered == query ? needed : max(held, needed)
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Gap.control) {
                Image(systemName: "magnifyingglass").font(.system(size: 12)).foregroundStyle(Palette.ink3)
                TextField("", text: $query, prompt: Text("Find issues or do something").foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(look.ui(TypeSize.input))
                    .focused($focused)
                    .onSubmit(invoke)
                    .onKeyPress(.downArrow) { move(1); return .handled }
                    .onKeyPress(.upArrow) { move(-1); return .handled }
                    .accessibilityLabel("Find and commands")
                KeyCap(text: "esc")
            }
            .padding(.horizontal, 12)
            .frame(height: 40)
            Palette.line2.frame(height: 1)
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: Self.gap) {
                        if !issues.isEmpty { heading("Issues") }
                        ForEach(Array(issues.enumerated()), id: \.element.id) { index, row in
                            item(index) {
                                HStack(spacing: Gap.row) {
                                    StatusMark(status: row.state)
                                    Text(row.title).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink).lineLimit(1)
                                    Spacer()
                                    Text(row.key).font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink3)
                                }
                            }
                        }
                        if !actions.isEmpty { heading("Do something") }
                        ForEach(Array(actions.enumerated()), id: \.element.id) { offset, action in
                            item(issues.count + offset) {
                                HStack {
                                    Text(action.title).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink)
                                    Spacer()
                                    if let key = action.key { Text(key).font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink3) }
                                }
                            }
                        }
                        if issues.isEmpty, actions.isEmpty, answered == query {
                            Text(Words.noMatches).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink3)
                                .padding(.horizontal, 12).frame(height: Self.emptyHeight)
                        }
                    }
                    .padding(Self.inset)
                    // Only the panel's edge moves; the rows answer at once.
                    .transaction { $0.animation = nil }
                }
                .onChange(of: followed) { _, id in if let id { proxy.scrollTo(id) } }
            }
            // The panel is as tall as its results and eases to the next height as they change.
            .frame(height: height)
            .animation(look.move(MoveMs.control), value: height)
            .onChange(of: height, initial: true) { held = height }
        }
        .slab(Palette.panel, radius: 12)
        .shadow(color: .black.opacity(0.7), radius: 24, y: 10)
        // Escape closes wherever focus is in the panel, as its esc key cap says.
        .onExitCommand { ui.commands = false }
        .onKeyPress(.escape) { ui.commands = false; return .handled }
        .onAppear { focused = true }
        .task {
            // The list can take focus back as the panel appears; the field gets it last.
            try? await Task.sleep(for: .milliseconds(60))
            focused = true
        }
        .task(id: query) {
            try? await Task.sleep(for: .milliseconds(120))
            guard !Task.isCancelled else { return }
            let found = await workspace.find(query)
            guard !Task.isCancelled else { return }
            issues = found
            answered = query
            highlighted = 0
            followed = nil
        }
    }

    private func heading(_ text: String) -> some View {
        Text(text).font(look.ui(TypeSize.caption, .medium)).foregroundStyle(Palette.ink3)
            .padding(.horizontal, 8).padding(.bottom, 2)
            .frame(height: Self.headingHeight, alignment: .bottom)
            .accessibilityAddTraits(.isHeader)
    }

    private func item<Content: View>(_ index: Int, @ViewBuilder content: () -> Content) -> some View {
        Button { highlighted = index; invoke() } label: {
            content()
                .padding(.horizontal, 8)
                .frame(height: Self.rowHeight)
                .background(RoundedRectangle(cornerRadius: 7).fill(index == highlighted ? Palette.raised : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { if $0 { highlighted = index } }
    }

    private func move(_ step: Int) {
        let ids = issues.map(\.id) + actions.map(\.id)
        guard !ids.isEmpty else { return }
        highlighted = max(0, min(ids.count - 1, highlighted + step))
        followed = ids[highlighted]
    }

    private func invoke() {
        if issues.indices.contains(highlighted) {
            let row = issues[highlighted]
            ui.commands = false
            open(row.issue)
        } else if actions.indices.contains(highlighted - issues.count) {
            let action = actions[highlighted - issues.count]
            ui.commands = false
            action.run()
        }
    }
}
