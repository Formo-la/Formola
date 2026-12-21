import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Sheets for views: naming a new one, renaming, deleting and settling a stale save.
enum ViewSheet: Identifiable {
    case rename(ViewRef)
    case delete(ViewRef)
    case conflict

    var id: String {
        switch self {
        case .rename(let ref): "rename" + ref.id
        case .delete(let ref): "delete" + ref.id
        case .conflict: "conflict"
        }
    }
}

// MARK: Segment

/// All, Mine and Urgent, then pinned views, new ones and the view shown; ⌘1 to ⌘9 follow
/// this order. ⌄ holds the rest. A dot marks unsaved changes, as on an edited document.
/// A new view is named right in its tab.
struct ViewSegments: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look
    @FocusState private var focused: Bool
    @FocusState private var naming: Bool
    /// The ring shows while the keyboard moves through the segment, not after a click.
    @State private var keyed = false

    private var views: ViewsModel { workspace.views }
    private var slots: [ViewRef] { views.tabs }

    var body: some View {
        HStack(spacing: Gap.tight) {
            HStack(spacing: 0) {
                ForEach(slots, id: \.self) { ref in slot(ref) }
            }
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
            // Arrows move between tabs, except while a new view's name is being typed.
            .onKeyPress(.leftArrow) { guard !naming else { return .ignored }; keyed = true; step(-1); return .handled }
            .onKeyPress(.rightArrow) { guard !naming else { return .ignored }; keyed = true; step(1); return .handled }
            .onKeyPress(.tab) { keyed = true; return .ignored }
            .onChange(of: focused) { _, now in if !now { keyed = false } }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Views")
            if views.supported { ViewMenu(workspace: workspace, ui: ui) }
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .onChange(of: naming) { _, now in ui.naming = now }
        .onChange(of: views.selected) { _, ref in if views.isFresh(ref) { naming = true } }
        .onAppear { if views.isFresh(views.selected) { naming = true } }
    }

    @ViewBuilder private func slot(_ ref: ViewRef) -> some View {
        if views.isFresh(ref), views.selected == ref {
            nameField(ref)
        } else {
            tab(ref)
        }
    }

    /// The new view's name, typed in place. Return goes on to add a filter.
    private func nameField(_ ref: ViewRef) -> some View {
        TextField("", text: Binding(get: { views.name(ref) }, set: { views.setName($0) }),
                  prompt: Text(Words.untitledView).foregroundStyle(Palette.ink3))
            .textFieldStyle(.plain)
            .font(look.ui(TypeSize.item, .medium))
            .foregroundStyle(Palette.ink)
            .focused($naming)
            .onSubmit { naming = false; ui.adding = true }
            .padding(.horizontal, 8)
            .frame(minWidth: 112, maxWidth: 170)
            .frame(height: 28)
            .background {
                RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.raised)
                    .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(naming ? Palette.ink3 : Color.clear, lineWidth: 1))
            }
            .accessibilityLabel("New view name")
    }

    private func tab(_ ref: ViewRef) -> some View {
        let selected = views.selected == ref
        let edited = views.isEdited(ref)
        let title = views.name(ref).isEmpty ? Words.untitledView : views.name(ref)
        let index = slots.firstIndex(of: ref)
        return Button { keyed = false; Task { await workspace.select(ref) } } label: {
            HStack(spacing: 5) {
                Text(title).lineLimit(1).truncationMode(.tail)
                if edited { Circle().fill(Palette.ink).frame(width: 5, height: 5).accessibilityHidden(true) }
            }
            .font(look.ui(TypeSize.item, selected ? .medium : .regular))
            .foregroundStyle(selected ? Palette.ink : Palette.ink3)
            .padding(.horizontal, 8)
            .frame(maxWidth: ref.scope == .builtin ? .infinity : 140)
            .frame(height: 28)
            .background { if selected { Color.clear.slab(Palette.raised, radius: 7) } }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(index.map { $0 < 9 ? "\(title)  ⌘\($0 + 1)" : title } ?? title)
        .contextMenu {
            if views.isFresh(ref) {
                Button("Discard New View") { Task { await workspace.select(ref); await views.discardFresh() } }
            } else if ref.scope != .builtin {
                ViewActions(workspace: workspace, ui: ui, ref: ref)
            }
        }
        .accessibilityLabel(edited ? "\(title), edited" : title)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func step(_ offset: Int) {
        guard let index = slots.firstIndex(of: views.selected) else { return }
        let next = slots[(index + offset + slots.count) % slots.count]
        Task { await workspace.select(next) }
    }
}

/// ⌄: recent views first, then yours and shared, each with the engine's count; then New
/// View and Display.
struct ViewMenu: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look

    private var views: ViewsModel { workspace.views }

    var body: some View {
        Menu {
            if !views.recentViews.isEmpty {
                Section("Recent") {
                    ForEach(views.recentViews, id: \.self) { ref in item(ref, views.name(ref)) }
                }
            }
            Section("Yours") {
                let mine = views.catalog?.sorted(.personal) ?? []
                if mine.isEmpty { Text(Words.noViewsYet) }
                ForEach(mine, id: \.ref) { entry in item(entry.ref, entry.definition.name) }
            }
            Section("Shared in \(workspace.name)") {
                let shared = views.catalog?.sorted(.shared) ?? []
                if shared.isEmpty { Text("None yet.") }
                ForEach(shared, id: \.ref) { entry in item(entry.ref, entry.definition.name) }
            }
            Divider()
            Button("New View") { Task { await views.startNew() } }.disabled(!views.canSave)
            Button("Display…") { ui.display = true }
            if views.isEdited, !views.isFresh(views.selected) {
                Button("Save as New View") { Task { await views.startNew(from: views.current) } }.disabled(!views.canSave)
            }
            if views.selected.scope != .builtin, !views.isFresh(views.selected) {
                Divider()
                ViewActions(workspace: workspace, ui: ui, ref: views.selected)
            }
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

    private func item(_ ref: ViewRef, _ name: String) -> some View {
        Toggle(isOn: Binding(get: { views.selected == ref }, set: { on in if on { Task { await workspace.select(ref) } } })) {
            Text(views.isEdited(ref) ? "\(name) •" : name)
        }
        .badge(views.counts[ref] ?? 0)
    }
}

/// What can be done to one saved view. Unavailable actions stay visible with the reason.
struct ViewActions: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    let ref: ViewRef

    private var views: ViewsModel { workspace.views }

    var body: some View {
        let writable = views.canWrite(ref)
        if views.isPinned(ref) {
            Button("Unpin from Tabs") { views.unpin(ref) }
        } else {
            Button("Pin to Tabs") { views.pin(ref) }
                .help(views.pinned.count >= ViewsModel.pinLimit ? "Up to \(ViewsModel.pinLimit) tabs; the oldest pin makes room" : "")
        }
        Divider()
        Button("Rename…") { ui.viewSheet = .rename(ref) }.disabled(!writable)
        Button("Duplicate") { Task { await views.copy(ref, to: .personal) } }.disabled(!views.canSave)
        if ref.scope == .personal {
            Button("Share with \(workspace.name)…") { Task { await views.copy(ref, to: .shared) } }
                .disabled(!views.canShare)
            if views.canSave, !views.canShare { Text(Words.viewsShareRefused(workspace.name)) }
        }
        Divider()
        Button("Delete…", role: .destructive) { ui.viewSheet = .delete(ref) }.disabled(!writable)
        if !views.canSave, let reason = views.saveRefusal { Text(reason) }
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
            case .rename(let ref): RenameViewSheet(workspace: workspace, ref: ref, done: dismiss)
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

struct RenameViewSheet: View {
    let workspace: WorkspaceModel
    let ref: ViewRef
    let done: () -> Void
    @State private var name = ""
    @State private var problem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Rename view")
            TextField("Name", text: $name).textFieldStyle(.roundedBorder).onSubmit(rename)
            if let problem { Note(text: problem, color: Palette.signal) }
            HStack {
                Spacer()
                Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button("Rename", action: rename).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .onAppear { name = workspace.views.name(ref) }
    }

    private func rename() {
        Task {
            switch await workspace.views.rename(ref, to: name) {
            case .saved, .uncertain: done()
            case .stale: problem = Words.viewChangedElsewhere(workspace.views.name(ref))
            case .failed(let message): problem = message
            }
        }
    }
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
