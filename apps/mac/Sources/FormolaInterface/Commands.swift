import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Menu bar commands. Each key comes from the approved key map; nothing else has one.
struct FormolaCommands: Commands {
    let app: AppModel
    let ui: ListUI
    let issueUI: ListUI
    @FocusedValue(\.issueTarget) private var issueTarget
    @Environment(\.openWindow) private var openWindow

    private var workspace: WorkspaceModel? { app.workspace }

    /// The open issue when its window is key, otherwise the single selected row.
    private var target: (IssueRow, ListUI)? {
        guard let workspace else { return nil }
        if let issueTarget, let row = workspace.documents.first(where: { $0.id == issueTarget })?.detail?.row {
            return (row, issueUI)
        }
        return workspace.single.map { ($0, ui) }
    }

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button("New Issue") {
                openWindow(id: WindowID.list)
                ui.capturing = true
            }
            .disabled(workspace?.canWrite != true)
        }
        CommandMenu("Issue") {
            Button("Find and Commands…") {
                openWindow(id: WindowID.list)
                ui.commands.toggle()
            }
            .keyboardShortcut("k", modifiers: .command)
            .disabled(workspace == nil)
            Divider()
            Button("Start Work…") { if case let (row, ui)? = target { ui.sheet = .startWork(row) } }
                .keyboardShortcut("b", modifiers: .command)
                .disabled(target == nil)
            Button("Agent availability…") { if case let (row, ui)? = target { ui.sheet = .agent(row) } }
                .keyboardShortcut("r", modifiers: .command)
                .disabled(target == nil)
            Button("Share…") { if case let (row, ui)? = target { ui.sheet = .share(row) } }
                .keyboardShortcut("l", modifiers: .command)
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
            // The tabs in order, ⌘1 to ⌘9: All, Mine, Urgent, then pinned and open views.
            let tabs = Array((workspace?.views.tabs ?? WorkspaceModel.Segment.allCases.map(ViewRef.builtin)).prefix(9))
            ForEach(Array(tabs.enumerated()), id: \.element) { index, ref in
                Button("Show \(workspace?.views.name(ref).nilIfEmpty ?? Words.untitledView)") {
                    openWindow(id: WindowID.list)
                    Task { await workspace?.select(ref) }
                }
                .keyboardShortcut(KeyEquivalent(Character("\(index + 1)")), modifiers: .command)
                .disabled(workspace == nil)
            }
            Button(workspace?.showsClosed == true ? "Hide Done" : "Show Done") {
                guard let workspace else { return }
                Task { await workspace.setShowDone(!workspace.showsClosed) }
            }
            .disabled(workspace == nil)
            Divider()
            Button("Trash") { openWindow(id: WindowID.trash) }.disabled(workspace == nil)
            Divider()
            Menu("Switch Workspace") {
                ForEach(app.registrations, id: \.workspace) { registration in
                    Toggle(registration.name, isOn: Binding(
                        get: { app.workspace?.engine.workspace == registration.workspace },
                        set: { on in if on { openWindow(id: WindowID.list); Task { await app.open(registration) } } }))
                }
            }
            .disabled(app.busy || app.registrations.isEmpty)
            Button("New Workspace…") { openWindow(id: WindowID.list); Task { await app.closeToFirstRun() } }
                .disabled(app.busy)
            Menu("Open a Copy") {
                Button("Formola Export…") { openWindow(id: WindowID.list); CopyPanel.open(app, archive: false) }
                Button("Formola Archive…") { openWindow(id: WindowID.list); CopyPanel.open(app, archive: true) }
            }
            .disabled(app.busy)
        }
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
    @State private var query = ""
    @State private var issues: [IssueRow] = []
    @State private var highlighted = 0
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
            list += [
            ]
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
            list.append(Action(id: "saveView", title: "Save view", key: nil) {
                if views.isFresh(views.selected) {
                    Task { await views.saveFresh(scope: .personal) }
                } else if views.selected.scope != .builtin, views.canWrite(views.selected) {
                    Task { if await views.save() == .stale { ui.viewSheet = .conflict } }
                } else {
                    Task { await views.startNew(from: views.current) }
                }
            })
            if !views.isFresh(views.selected) {
                list.append(Action(id: "saveNewView", title: "Save as new view", key: nil) {
                    Task { await views.startNew(from: views.current) }
                })
            }
            list.append(Action(id: "revertView", title: "Revert view", key: nil) { Task { await views.revert() } })
        }
        let selected = views.selected
        if selected.scope != .builtin, !views.isFresh(selected) {
            list.append(Action(id: "pinView", title: views.isPinned(selected) ? "Unpin view from tabs" : "Pin view to tabs",
                               key: nil) {
                if views.isPinned(selected) { views.unpin(selected) } else { views.pin(selected) }
            })
            if views.canWrite(selected) {
                list.append(Action(id: "renameView", title: "Rename view…", key: nil) { ui.viewSheet = .rename(selected) })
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

    private var count: Int { issues.count + actions.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Gap.control) {
                Image(systemName: "magnifyingglass").font(.system(size: 12)).foregroundStyle(Palette.ink3)
                TextField("", text: $query, prompt: Text("Find issues or do something").foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(look.ui(TypeSize.input))
                    .focused($focused)
                    .onSubmit(invoke)
                    .onKeyPress(.downArrow) { highlighted = min(count - 1, highlighted + 1); return .handled }
                    .onKeyPress(.upArrow) { highlighted = max(0, highlighted - 1); return .handled }
                    .accessibilityLabel("Find and commands")
                KeyCap(text: "esc")
            }
            .padding(.horizontal, 12)
            .frame(height: 40)
            Palette.line2.frame(height: 1)
            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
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
                    if count == 0 {
                        Text(Words.noMatches).font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink3).padding(12)
                    }
                }
                .padding(6)
            }
            .frame(maxHeight: 320)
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
            highlighted = 0
        }
    }

    private func heading(_ text: String) -> some View {
        Text(text).font(look.ui(TypeSize.caption, .medium)).foregroundStyle(Palette.ink3)
            .padding(.horizontal, 8).padding(.top, 8).padding(.bottom, 2)
            .accessibilityAddTraits(.isHeader)
    }

    private func item<Content: View>(_ index: Int, @ViewBuilder content: () -> Content) -> some View {
        Button { highlighted = index; invoke() } label: {
            content()
                .padding(.horizontal, 8)
                .frame(height: 30)
                .background(RoundedRectangle(cornerRadius: 7).fill(index == highlighted ? Palette.raised : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { if $0 { highlighted = index } }
    }

    private func invoke() {
        if highlighted < issues.count {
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
