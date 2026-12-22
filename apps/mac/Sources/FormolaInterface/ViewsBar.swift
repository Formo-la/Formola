import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Sheets for views: deleting one and settling a stale save.
enum ViewSheet: Identifiable {
    case delete(ViewRef)
    case conflict

    var id: String {
        switch self {
        case .delete(let ref): "delete" + ref.id
        case .conflict: "conflict"
        }
    }
}

extension ListUI {
    /// Shows a saved view and edits its name in its tab.
    func rename(_ ref: ViewRef, in workspace: WorkspaceModel) {
        renaming = ref
        Task { await workspace.select(ref) }
    }

    /// Save, wherever it is chosen: a new view goes to the people picked beside Save View,
    /// changes go back to a view you can write, and anything else becomes a new view.
    func save(_ views: ViewsModel) {
        let audience = self.audience
        Task {
            if views.isFresh(views.selected) {
                await views.saveFresh(scope: audience)
            } else if views.canWrite(views.selected) {
                if await views.save() == .stale { viewSheet = .conflict }
            } else {
                await views.startNew(from: views.current)
            }
        }
    }
}

// MARK: Segment

/// All, then Mine and Urgent until they are taken out, pinned views, new ones and the view
/// shown; ⌘1 to ⌘9 follow this order. A view's name is always whole: tabs that don't fit
/// wait at the top of ⌄. A dot marks unsaved changes, as on an edited document. A new view
/// is named right in its tab, and a double-click names a saved one there too.
struct ViewSegments: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look
    @FocusState private var focused: Bool
    @FocusState private var naming: ViewRef?
    /// The ring shows while the keyboard moves through the segment, not after a click.
    @State private var keyed = false
    /// The name typed over a saved view's, until Return or a click elsewhere saves it.
    @State private var name = ""
    @State private var saving = false
    @State private var room = WindowSize.list.width - 24
    /// The last tab clicked, where and when. The first click can move the tabs, so a second
    /// one in the same place means the view the first one chose.
    @State private var lastClick: (ref: ViewRef, place: NSPoint, time: Date)?

    private var views: ViewsModel { workspace.views }
    private var slots: [ViewRef] { views.tabs }

    private static let menuWidth: CGFloat = 26
    private static let fieldWidth: CGFloat = 112

    var body: some View {
        let tabs = self.tabs
        HStack(spacing: Gap.tight) {
            HStack(spacing: 0) {
                ForEach(tabs, id: \.ref) { tab in slot(tab.ref, width: tab.width).transition(.opacity) }
            }
            .background(alignment: .leading) { highlight(tabs) }
            .animation(look.move(MoveMs.control), value: Row(tabs: tabs.map(\.ref), selected: views.selected,
                                                             edited: Set(slots.filter(views.isEdited))))
            .padding(2)
            .slab(Palette.panel, radius: 9)
            .overlay {
                if focused, keyed {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .strokeBorder(Color(nsColor: .keyboardFocusIndicatorColor), lineWidth: 2)
                }
            }
            .focusable()
            .focused($focused)
            .focusEffectDisabled()
            // Arrows move between tabs, except while a view's name is being typed.
            .onKeyPress(.leftArrow) { guard naming == nil else { return .ignored }; keyed = true; step(-1); return .handled }
            .onKeyPress(.rightArrow) { guard naming == nil else { return .ignored }; keyed = true; step(1); return .handled }
            .onKeyPress(.tab) { keyed = true; return .ignored }
            .onChange(of: focused) { _, now in if !now { keyed = false } }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Views")
            if views.supported {
                ViewMenu(workspace: workspace, ui: ui, others: slots.filter { ref in !tabs.contains { $0.ref == ref } })
                    .frame(width: Self.menuWidth)
            }
        }
        // No minimum, so the line can measure less room than the tabs take now.
        .frame(minWidth: 0, maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { room = $0 }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .onChange(of: ui.renaming, initial: true) { old, ref in
            guard let ref else { return }
            // Another view is being named: this one keeps what was typed.
            if let old, old != ref, !saving { let typed = name; Task { await views.rename(old, to: typed) } }
            name = views.name(ref)
        }
        .onChange(of: views.selected) { _, shown in if let ref = ui.renaming, ref != shown { rename(ref) } }
        .onChange(of: naming) { old, now in
            ui.naming = now != nil
            // A click elsewhere keeps the typed name, as in Finder.
            if let old, old != now, old == ui.renaming { rename(old) }
        }
        .onChange(of: slots) { if let ref = ui.renaming, !slots.contains(ref) { rename(ref) } }
    }

    // MARK: Room

    private var tabs: [TabLayout.Tab] {
        var needs: [ViewRef: CGFloat] = [:]
        for ref in slots {
            let text = look.width(ui.renaming == ref ? name : title(ref), TypeSize.item, .medium) + 18
            needs[ref] = isField(ref) ? max(Self.fieldWidth, text) : text + (views.isEdited(ref) ? 10 : 0)
        }
        let more = views.supported ? Self.menuWidth + Gap.tight : 0
        return TabLayout.arrange(slots, kept: Set([views.selected] + (ui.renaming.map { [$0] } ?? [])),
                                 room: room - more - 4, needs: needs)
    }

    private func title(_ ref: ViewRef) -> String { views.name(ref).nilIfEmpty ?? Words.untitledView }

    private func isField(_ ref: ViewRef) -> Bool {
        ui.renaming == ref || views.isFresh(ref) && views.selected == ref
    }

    // MARK: Tabs

    /// What makes the row move. The room isn't here, so tabs follow the window's edge at
    /// once while it is dragged.
    private struct Row: Equatable {
        let tabs: [ViewRef]
        let selected: ViewRef
        let edited: Set<ViewRef>
    }

    /// One plate behind the tab shown. It slides to the next tab instead of blinking there.
    @ViewBuilder private func highlight(_ tabs: [TabLayout.Tab]) -> some View {
        if let index = tabs.firstIndex(where: { $0.ref == views.selected }) {
            Color.clear.slab(Palette.raised, radius: 7)
                .frame(width: tabs[index].width, height: 28)
                .offset(x: tabs[..<index].reduce(0) { $0 + $1.width })
        }
    }

    @ViewBuilder private func slot(_ ref: ViewRef, width: CGFloat) -> some View {
        if ui.renaming == ref {
            field($name, ref, label: "View name", width: width)
                .onSubmit { rename(ref) }
                .onExitCommand { ui.renaming = nil }
        } else if isField(ref) {
            // The new view's name. Return goes on to add a filter.
            field(Binding(get: { views.name(ref) }, set: { views.setName($0) }), ref, label: "New view name", width: width)
                .onSubmit { naming = nil; ui.adding = true }
        } else {
            tab(ref, width: width)
        }
    }

    /// A view's name, typed in its tab.
    private func field(_ text: Binding<String>, _ ref: ViewRef, label: String, width: CGFloat) -> some View {
        TextField("", text: text, prompt: Text(title(ref)).foregroundStyle(Palette.ink3))
            .textFieldStyle(.plain)
            .font(look.ui(TypeSize.item, .medium))
            .foregroundStyle(Palette.ink)
            .focused($naming, equals: ref)
            .padding(.horizontal, 8)
            .frame(width: width, height: 28)
            .background {
                RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.raised)
                    .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(naming == ref ? Palette.ink3 : Color.clear, lineWidth: 1))
            }
            .accessibilityLabel(label)
            // After the click or menu that opened it has settled where focus goes.
            .task { naming = ref }
    }

    private func tab(_ ref: ViewRef, width: CGFloat) -> some View {
        let selected = views.selected == ref
        let edited = views.isEdited(ref)
        let title = self.title(ref)
        let index = slots.firstIndex(of: ref)
        return Button { click(ref) } label: {
            HStack(spacing: 5) {
                Text(title).lineLimit(1).truncationMode(.tail)
                if edited { Circle().fill(Palette.ink).frame(width: 5, height: 5).accessibilityHidden(true) }
            }
            .font(look.ui(TypeSize.item, selected ? .medium : .regular))
            .foregroundStyle(selected ? Palette.ink : Palette.ink3)
            .padding(.horizontal, 8)
            .frame(width: width, height: 28)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(index.map { $0 < 9 ? "\(title)  ⌘\($0 + 1)" : title } ?? title)
        .contextMenu {
            if views.isFresh(ref) {
                Button("Discard New View") { Task { await workspace.select(ref); await views.discardFresh() } }
            } else if ref.scope != .builtin {
                ViewActions(workspace: workspace, ui: ui, ref: ref)
            } else if ViewsModel.starters.contains(ref) {
                PinChoice(views: views, ref: ref)
            }
        }
        .accessibilityLabel(edited ? "\(title), edited" : title)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    /// One click shows a view at once; a second in the same place edits its name.
    private func click(_ ref: ViewRef) {
        keyed = false
        let now = Date(), place = NSEvent.mouseLocation
        if let last = lastClick, now.timeIntervalSince(last.time) <= NSEvent.doubleClickInterval,
           hypot(place.x - last.place.x, place.y - last.place.y) < 4 {
            lastClick = nil
            if !views.isFresh(last.ref), views.canWrite(last.ref) { ui.rename(last.ref, in: workspace) }
            return
        }
        lastClick = (ref, place, now)
        Task { await workspace.select(ref) }
    }

    /// Saves the typed name. An empty or unchanged one leaves the view as it was. If the
    /// save is refused, the message says why and the typed name stays to try again.
    private func rename(_ ref: ViewRef) {
        guard ui.renaming == ref, !saving else { return }
        let typed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !typed.isEmpty, typed != views.name(ref) else { return ui.renaming = nil }
        saving = true
        Task {
            let result = await views.rename(ref, to: typed)
            saving = false
            // Another view may be being named by now; its field stays.
            guard ui.renaming == ref else { return }
            switch result {
            case .saved, .uncertain: ui.renaming = nil
            case .stale, .failed: if slots.contains(ref) { naming = ref } else { ui.renaming = nil }
            }
        }
    }

    private func step(_ offset: Int) {
        guard let index = slots.firstIndex(of: views.selected) else { return }
        let next = slots[(index + offset + slots.count) % slots.count]
        Task { await workspace.select(next) }
    }
}

/// ⌄: tabs that didn't fit, recent views, the starters, then yours and shared with the
/// engine's counts; then New View and Display, what the view shown can do, and Reset Tabs.
struct ViewMenu: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    var others: [ViewRef] = []
    @Environment(\.look) private var look

    private var views: ViewsModel { workspace.views }

    var body: some View {
        Menu {
            if !others.isEmpty {
                Section("More tabs") {
                    ForEach(others, id: \.self) { ref in ViewChoice(workspace: workspace, ref: ref) }
                }
            }
            if !views.recentViews.isEmpty {
                Section("Recent") {
                    ForEach(views.recentViews, id: \.self) { ref in ViewChoice(workspace: workspace, ref: ref) }
                }
            }
            SavedViews(workspace: workspace)
            Divider()
            Button("New View") { Task { await views.startNew() } }.disabled(!views.canSave)
            Button("Display…") { ui.display = true }
            if views.isEdited, !views.isFresh(views.selected) {
                Button("Save as New View") { Task { await views.startNew(from: views.current) } }.disabled(!views.canSave)
            }
            if views.selected.scope != .builtin, !views.isFresh(views.selected) {
                Divider()
                ViewActions(workspace: workspace, ui: ui, ref: views.selected)
            } else if ViewsModel.starters.contains(views.selected) {
                Divider()
                PinChoice(views: views, ref: views.selected)
            }
            Divider()
            ResetTabs(views: views)
        } label: {
            Image(systemName: "chevron.down")
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(Palette.ink2)
                .frame(width: 26, height: 32)
                .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Views")
        .accessibilityLabel("More views")
        .popover(isPresented: Binding(get: { ui.display }, set: { ui.display = $0 }), arrowEdge: .bottom) {
            DisplayPanel(workspace: workspace)
        }
    }
}

/// Mine and Urgent, your views, then the shared ones, as in ⌄ and the menu bar.
struct SavedViews: View {
    let workspace: WorkspaceModel
    var reveal: @MainActor () -> Void = {}

    var body: some View {
        let mine = workspace.views.catalog?.sorted(.personal) ?? []
        let shared = workspace.views.catalog?.sorted(.shared) ?? []
        Section("Starter Views") {
            ForEach(ViewsModel.starters, id: \.self) { ViewChoice(workspace: workspace, ref: $0, reveal: reveal) }
        }
        Section("Yours") {
            if mine.isEmpty { Text(Words.noViewsYet) }
            ForEach(mine, id: \.ref) { ViewChoice(workspace: workspace, ref: $0.ref, reveal: reveal) }
        }
        Section("Shared in \(workspace.name)") {
            if shared.isEmpty { Text("None yet.") }
            ForEach(shared, id: \.ref) { ViewChoice(workspace: workspace, ref: $0.ref, reveal: reveal) }
        }
    }
}

/// One view in a menu: checked while it shows, with its count and a dot for unsaved changes.
struct ViewChoice: View {
    let workspace: WorkspaceModel
    let ref: ViewRef
    var reveal: @MainActor () -> Void = {}

    var body: some View {
        let views = workspace.views
        let name = views.name(ref).nilIfEmpty ?? Words.untitledView
        Toggle(views.isEdited(ref) ? "\(name) •" : name, isOn: Binding(get: { views.selected == ref }, set: { _ in
            reveal()
            Task { await workspace.select(ref) }
        }))
        .badge(views.counts[ref] ?? 0)
    }
}

/// In the tabs or not. Only a view that can join them offers Pin; All never leaves.
struct PinChoice: View {
    let views: ViewsModel
    let ref: ViewRef

    var body: some View {
        if views.isPinned(ref) {
            Button("Unpin from Tabs") { Task { await views.unpin(ref) } }
                .disabled(!views.canUnpin(ref))
                .help(views.canUnpin(ref) ? "" : "All always stays in the tabs")
        } else {
            Button("Pin to Tabs") { views.pin(ref) }
                .disabled(views.isFresh(ref))
                .help(views.isFresh(ref) ? "Save this view first"
                      : ref.scope != .builtin && views.pinned.count >= ViewsModel.pinLimit
                      ? "Up to \(ViewsModel.pinLimit) of your own; the oldest pin makes room" : "")
        }
    }
}

/// Mine and Urgent back in the tabs, dimmed while both are there.
struct ResetTabs: View {
    let views: ViewsModel

    var body: some View {
        Button("Reset Tabs") { views.resetTabs() }
            .disabled(!views.canResetTabs)
            .help(views.canResetTabs ? "Mine and Urgent back in the tabs" : "Mine and Urgent are in the tabs")
    }
}

/// What can be done to one view, in its tab, ⌄ and the menu bar. What doesn't apply stays
/// visible and dimmed, with the reason where there is one.
struct ViewActions: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    let ref: ViewRef
    /// Brings the list window forward first, from the menu bar.
    var reveal: @MainActor () -> Void = {}

    private var views: ViewsModel { workspace.views }

    var body: some View {
        let saved = ref.scope != .builtin && !views.isFresh(ref)
        let writable = saved && views.canWrite(ref)
        PinChoice(views: views, ref: ref)
        Button("Rename") { reveal(); ui.rename(ref, in: workspace) }.disabled(!writable)
        Button("Duplicate") { reveal(); Task { await views.copy(ref, to: .personal) } }.disabled(!saved || !views.canSave)
        Button("Share with \(workspace.name)") { reveal(); Task { await views.copy(ref, to: .shared) } }
            .disabled(!saved || ref.scope != .personal || !views.canShare)
        if saved, views.canSave, !views.canShare { Text(Words.viewsShareRefused(workspace.name)) }
        Divider()
        Button("Delete…", role: .destructive) { reveal(); ui.viewSheet = .delete(ref) }.disabled(!writable)
        if saved, !views.canSave, let reason = views.saveRefusal { Text(reason) }
    }
}

// MARK: Display

/// Layout, grouping, order, what each issue shows, density and Done. All belong to the
/// view: a change marks it edited until saved (decision 49 keeps no per-person copy).
struct DisplayPanel: View {
    let workspace: WorkspaceModel
    @Environment(\.look) private var look

    private var views: ViewsModel { workspace.views }
    private var definition: ViewDefinition? { views.current }

    static let standardProperties = ["priority", "assignee", "due"]
    static let offered = ["priority", "assignee", "due", "key", "labels", "cycle", "parent"]

    var body: some View {
        if let definition {
            Form {
                Picker("Layout", selection: binding(definition.layout ?? "list") { $0.layout = $1 == "list" && definition.layout == nil ? nil : $1 }) {
                    Text("List").tag("list")
                    Text("Board").tag("board")
                }
                .pickerStyle(.segmented)
                Picker("Group by", selection: binding(definition.grouping) { $0.grouping = $1 }) {
                    ForEach(ViewDefinition.Grouping.allCases, id: \.self) { Text(Words.grouping($0)).tag($0) }
                }
                ForEach(0..<3, id: \.self) { position in orderRow(position, definition.order) }
                Section("Show on each issue") {
                    let shown = definition.properties ?? Self.standardProperties
                    ForEach(Self.offered, id: \.self) { property in
                        Toggle(Words.property(property), isOn: Binding(
                            get: { shown.contains(property) },
                            set: { on in edit { definition in
                                var list = definition.properties ?? Self.standardProperties
                                if on, !list.contains(property) { list.append(property) }
                                if !on { list.removeAll { $0 == property } }
                                definition.properties = list
                            } }))
                    }
                }
                Picker("Density", selection: binding(definition.density == "compact" ? "compact" : "standard") { definition, value in
                    definition.density = value
                }) {
                    Text("Default").tag("standard")
                    Text("Compact").tag("compact")
                }
                .pickerStyle(.segmented)
                Picker("Done and Canceled", selection: binding(!definition.hidesClosed) { $0.showClosed($1) }) {
                    Text("Hide").tag(false)
                    Text("Show").tag(true)
                }
                .pickerStyle(.segmented)
                Text(views.selected.scope == .builtin
                     ? "Changes here belong to the view. Save View keeps them as a view of yours."
                     : "Changes here belong to the view and show the dot until you save or revert.")
                    .font(look.ui(TypeSize.caption)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
            }
            .formStyle(.grouped)
            .frame(width: 320)
            .frame(maxHeight: 560)
        } else {
            Text(Words.viewsUnsupported).padding(16)
        }
    }

    @ViewBuilder private func orderRow(_ position: Int, _ order: [String]) -> some View {
        if position <= order.count {
            let term = position < order.count ? order[position] : nil
            let field = term.map { $0.hasPrefix("-") ? String($0.dropFirst()) : $0 }
            HStack {
                Picker(position == 0 ? "Order by" : "Then by", selection: Binding(get: { field ?? "" }, set: { value in
                    edit { definition in
                        var terms = definition.order
                        if value.isEmpty { terms = Array(terms.prefix(position)) }
                        else if position < terms.count { terms[position] = (term?.hasPrefix("-") == true ? "-" : "") + value }
                        else { terms.append(value) }
                        var seen = Set<String>()
                        definition.order = terms.filter { seen.insert($0.hasPrefix("-") ? String($0.dropFirst()) : $0).inserted }
                    }
                })) {
                    if position > 0 { Text("Nothing").tag("") }
                    ForEach(Words.orderTerms, id: \.self) { Text(Words.orderTerm($0)).tag($0) }
                }
                if let term {
                    Button {
                        edit { definition in
                            var terms = definition.order
                            terms[position] = term.hasPrefix("-") ? String(term.dropFirst()) : "-" + term
                            definition.order = terms
                        }
                    } label: {
                        Image(systemName: term.hasPrefix("-") ? "arrow.down" : "arrow.up").font(.system(size: 11))
                    }
                    .buttonStyle(.plain)
                    .help(term.hasPrefix("-") ? "Descending" : "Ascending")
                    .accessibilityLabel(term.hasPrefix("-") ? "Descending" : "Ascending")
                }
            }
        }
    }

    private func binding<T: Equatable>(_ value: T, _ apply: @escaping (inout ViewDefinition, T) -> Void) -> Binding<T> {
        Binding(get: { value }, set: { new in edit { apply(&$0, new) } })
    }

    private func edit(_ change: @escaping (inout ViewDefinition) -> Void) {
        Task { await views.edit(change) }
    }
}

// MARK: Sheets

struct ViewSheetView: View {
    let sheet: ViewSheet
    let workspace: WorkspaceModel
    let ui: ListUI

    var body: some View {
        Group {
            switch sheet {
            case .delete(let ref): DeleteViewSheet(workspace: workspace, ref: ref, done: dismiss)
            case .conflict: ConflictSheet(workspace: workspace, done: dismiss)
            }
        }
        .padding(20)
        .frame(width: 360)
        .background(Palette.panel)
    }

    private func dismiss() { ui.viewSheet = nil }
}

struct DeleteViewSheet: View {
    let workspace: WorkspaceModel
    let ref: ViewRef
    let done: () -> Void

    var body: some View {
        let name = workspace.views.name(ref)
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Delete \(name)?")
            Note(text: ref.scope == .personal
                 ? "It's only yours, so only you lose it. No issue changes."
                 : "Everyone in \(workspace.name) loses it. No issue changes. Copies already on other devices can't be recalled.")
            Note(text: "Undo stays in the message for a moment.", color: Palette.ink3)
            HStack {
                Spacer()
                Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button("Delete View") {
                    done()
                    Task { await workspace.views.delete(ref) }
                }
                .buttonStyle(Secondary(danger: true))
                .keyboardShortcut(.defaultAction)
            }
        }
    }
}

/// A save refused because the view changed elsewhere. The engine's revision decides; the
/// person chooses what to keep. Nothing is retried on its own.
struct ConflictSheet: View {
    let workspace: WorkspaceModel
    let done: () -> Void
    @Environment(\.look) private var look

    var body: some View {
        let views = workspace.views
        VStack(alignment: .leading, spacing: 14) {
            if let conflict = views.conflict {
                SheetTitle(text: "\(conflict.mine.name) changed while you edited")
                compare("Yours", Words.formula(conflict.mine, name: workspace.valueName))
                if let theirs = conflict.theirs {
                    compare("Now saved", Words.formula(theirs, name: workspace.valueName))
                } else {
                    Note(text: "It was deleted.", color: Palette.ink3)
                }
                HStack {
                    Spacer()
                    Button(conflict.theirs == nil ? "Discard Mine" : "Use Theirs") {
                        done()
                        Task { await views.resolve(keepMine: false) }
                    }
                    .buttonStyle(Secondary())
                    Button("Keep Mine as New") {
                        done()
                        Task { await views.resolve(keepMine: true) }
                    }
                    .buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                    .disabled(!views.canSave)
                }
            } else {
                Note(text: "Nothing to settle.")
                HStack { Spacer(); Button("Close", action: done).buttonStyle(Secondary()) }
            }
        }
    }

    private func compare(_ title: String, _ formula: String) -> some View {
        VStack(alignment: .leading, spacing: Gap.tight) {
            Text(title).font(look.ui(TypeSize.metadata, .medium)).foregroundStyle(Palette.ink3)
            Text(formula).font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
        }
    }
}
