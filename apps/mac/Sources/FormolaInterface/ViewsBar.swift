import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Sheets for views: naming a new one, renaming, deleting and settling a stale save.
enum ViewSheet: Identifiable {
    case save
    case rename(ViewRef)
    case delete(ViewRef)
    case conflict

    var id: String {
        switch self {
        case .save: "save"
        case .rename(let ref): "rename" + ref.id
        case .delete(let ref): "delete" + ref.id
        case .conflict: "conflict"
        }
    }
}

// MARK: Segment

/// All, Mine and Urgent keep their place. A saved view takes one slot after them, and ⌄
/// holds the rest (decision 49). A dot marks unsaved changes, as on an edited document.
struct ViewSegments: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look
    @FocusState private var focused: Bool
    /// The ring shows while the keyboard moves through the segment, not after a click.
    @State private var keyed = false

    private var views: ViewsModel { workspace.views }

    private var slots: [ViewRef] {
        var refs = WorkspaceModel.Segment.allCases.map(ViewRef.builtin)
        if views.selected.scope != .builtin { refs.append(views.selected) }
        return refs
    }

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
            .onKeyPress(.leftArrow) { keyed = true; step(-1); return .handled }
            .onKeyPress(.rightArrow) { keyed = true; step(1); return .handled }
            .onKeyPress(.tab) { keyed = true; return .ignored }
            .onChange(of: focused) { _, now in if !now { keyed = false } }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Views")
            if views.supported { ViewMenu(workspace: workspace, ui: ui) }
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
    }

    private func slot(_ ref: ViewRef) -> some View {
        let selected = views.selected == ref
        let edited = views.isEdited(ref)
        let title = ref.segment?.title ?? views.selectedName
        return Button { keyed = false; Task { await workspace.select(ref) } } label: {
            HStack(spacing: 5) {
                Text(title).lineLimit(1).truncationMode(.tail)
                if edited { Circle().fill(Palette.ink).frame(width: 5, height: 5).accessibilityHidden(true) }
            }
            .font(look.ui(TypeSize.item, selected ? .medium : .regular))
            .foregroundStyle(selected ? Palette.ink : Palette.ink3)
            .padding(.horizontal, 8)
            .frame(maxWidth: ref.scope == .builtin ? .infinity : 150)
            .frame(height: 28)
            .background { if selected { Color.clear.slab(Palette.raised, radius: 7) } }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(ref.scope == .builtin ? title : views.selectedName)
        .contextMenu { if ref.scope != .builtin { ViewActions(workspace: workspace, ui: ui, ref: ref) } }
        .accessibilityLabel(edited ? "\(title), edited" : title)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func step(_ offset: Int) {
        guard let index = slots.firstIndex(of: views.selected) else { return }
        let next = slots[(index + offset + slots.count) % slots.count]
        Task { await workspace.select(next) }
    }
}

/// ⌄: yours, then shared, each with the engine's count; then New View and Display.
struct ViewMenu: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look

    private var views: ViewsModel { workspace.views }

    var body: some View {
        Menu {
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
            Button("New View…") { startNew() }
            Button("Display…") { ui.display = true }
            if views.isEdited {
                Button("Save as New View…") { ui.viewSheet = .save }
            }
            if views.selected.scope != .builtin {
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

    /// A new view starts from All with the add field open: filter, then Save View.
    private func startNew() {
        Task {
            await workspace.select(.builtin(.all))
            ui.adding = true
        }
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
            case .save: SaveViewSheet(workspace: workspace, done: dismiss)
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

/// Only me, on this Mac, or everyone in the workspace: chosen before anything is written.
struct SaveViewSheet: View {
    let workspace: WorkspaceModel
    let done: () -> Void
    @Environment(\.look) private var look
    @State private var name = ""
    @State private var scope: ViewScope = .personal
    @State private var problem: String?

    private var views: ViewsModel { workspace.views }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SheetTitle(text: "Save as a view")
            TextField("Name", text: $name, prompt: Text("Name").foregroundStyle(Palette.ink3))
                .textFieldStyle(.roundedBorder)
                .onSubmit(save)
            VStack(alignment: .leading, spacing: Gap.control) {
                choice(.personal, "Only me", Words.viewsMeaning)
                choice(.shared, "Everyone in \(workspace.name)",
                       views.canShare ? "Others see it under Shared. Earlier copies can't be recalled."
                                      : Words.viewsShareRefused(workspace.name))
                    .disabled(!views.canShare)
            }
            if let current = views.current {
                Text(Words.formula(current, name: workspace.valueName))
                    .font(look.mono(TypeSize.caption)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
            }
            if let problem { Note(text: problem, color: Palette.signal) }
            HStack {
                Spacer()
                Button("Cancel", action: done).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button("Save View", action: save).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || !views.canSave)
            }
        }
        .onAppear {
            let current = views.selected.scope == .builtin ? "" : views.selectedName
            name = current
        }
    }

    private func choice(_ value: ViewScope, _ title: String, _ detail: String) -> some View {
        Button { scope = value } label: {
            HStack(alignment: .top, spacing: Gap.control) {
                Image(systemName: scope == value ? "largecircle.fill.circle" : "circle")
                    .foregroundStyle(scope == value ? Palette.ink : Palette.ink3)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                    Text(detail).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(scope == value ? .isSelected : [])
    }

    private func save() {
        Task {
            switch await views.saveNew(name: name, scope: scope) {
            case .saved, .uncertain: done()
            case .stale: problem = Words.viewChangedElsewhere(name)
            case .failed(let message): problem = message
            }
        }
    }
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
