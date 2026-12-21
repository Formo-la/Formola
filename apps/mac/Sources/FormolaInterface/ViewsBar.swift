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
        HStack(spacing: 4) {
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
            .font(look.ui(12.5, .medium))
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
            .font(look.ui(12.5, selected ? .medium : .regular))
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

// MARK: Filter line

/// What the list shows, read as a sentence: conditions joined by "and", each a chip you
/// can open, + to add one. Unsaved changes get their own row with Revert and Save.
struct ViewFormula: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    @Environment(\.look) private var look
    @FocusState private var focused: Bool
    @State private var highlighted = 0
    @State private var editing: Int?
    @State private var scope: ViewScope = .personal

    private var views: ViewsModel { workspace.views }

    /// Filters need issues to filter: an empty workspace shows only its own screen.
    static func shows(_ workspace: WorkspaceModel, _ ui: ListUI) -> Bool {
        workspace.views.supported && !workspace.hasNoIssues
            && (workspace.views.selected.scope != .builtin || workspace.views.isEdited || ui.adding)
    }

    private enum Token: Identifiable {
        case clause(Int, Clause)
        case text(String)
        case hidden([String])
        case arrangement(String)
        var id: String {
            switch self {
            case .clause(let index, _): "c\(index)"
            case .text: "text"
            case .hidden: "hidden"
            case .arrangement: "arrangement"
            }
        }
        /// Conditions combine with "and"; layout notes don't.
        var condition: Bool {
            switch self {
            case .clause, .text: true
            case .hidden, .arrangement: false
            }
        }
    }

    private var tokens: [Token] {
        guard let definition = views.current else { return [] }
        var list = definition.clauses.enumerated().map { Token.clause($0.offset, $0.element) }
        if !definition.text.isEmpty { list.append(.text(definition.text)) }
        if !definition.hidden.isEmpty { list.append(.hidden(definition.hidden)) }
        var arrangement: [String] = []
        switch definition.grouping {
        case .status: if definition.query["groupBy"] != nil { arrangement.append("Grouped by status") }
        case .priority: arrangement.append("Grouped by priority")
        case .none: arrangement.append("Not grouped")
        }
        if definition.order != ViewDefinition.defaultOrder {
            arrangement.append((arrangement.isEmpty ? "Sorted by " : "sorted by ") + Words.order(definition.order))
        }
        if !arrangement.isEmpty { list.append(.arrangement(arrangement.joined(separator: ", "))) }
        return list
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Flow(spacing: 5) {
                ForEach(Array(tokens.enumerated()), id: \.element.id) { index, token in
                    if index > 0, token.condition, tokens[index - 1].condition {
                        Text("and").font(look.ui(11.5)).foregroundStyle(Palette.ink3).frame(height: 24)
                            .accessibilityHidden(true)
                    }
                    tokenView(token, index: index)
                }
                AddCondition(workspace: workspace, ui: ui, highlighted: focused && highlighted == tokens.count)
            }
            if views.isEdited { unsaved }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onKeyPress(.leftArrow) { highlighted = max(0, highlighted - 1); return .handled }
        .onKeyPress(.rightArrow) { highlighted = min(tokens.count, highlighted + 1); return .handled }
        .onKeyPress(.return) { open(highlighted); return .handled }
        .onKeyPress(.delete) { remove(highlighted); return .handled }
        .onKeyPress(.escape) { focused = false; ui.adding = false; return .handled }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Filters")
    }

    /// Says in words that the view has changes, with both ways out side by side.
    /// Says in words that the view has changes, with the ways out side by side. A new view
    /// chooses who sees it and saves; an edited list becomes a new view, named in its tab.
    @ViewBuilder private var unsaved: some View {
        let isNew = views.isFresh(views.selected)
        HStack(spacing: 8) {
            Circle().fill(Palette.ink).frame(width: 5, height: 5).accessibilityHidden(true)
            Text(views.saveRefusal ?? (isNew ? "New view, not saved yet" : "Changes to \(views.selectedName) aren't saved"))
                .font(look.ui(11.5)).foregroundStyle(Palette.ink2).lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 6)
            if isNew, views.canSave {
                Menu {
                    Button { scope = .personal } label: { Text("Only Me, on This Mac") }
                    Button { scope = .shared } label: { Text("Everyone in \(workspace.name)") }.disabled(!views.canShare)
                    if !views.canShare { Text(Words.viewsShareRefused(workspace.name)) }
                } label: {
                    Text(scope == .shared ? "Everyone" : "Only me").font(look.ui(12)).foregroundStyle(Palette.ink2)
                }
                .menuStyle(.button).buttonStyle(.plain).fixedSize()
                .help("Who sees this view")
            }
            Button(isNew ? "Discard" : "Revert") { Task { await views.revert() } }
                .buttonStyle(Small())
                .help(isNew ? "Drop this new view" : "Back to the saved \(views.name(views.selected))")
            if views.canSave {
                Button(saveTitle) { save() }
                    .buttonStyle(Small(primary: true))
                    .help(saveTitle == "Save" ? "Save the changes to this view" : "Name it in its tab, then save")
            }
        }
        .padding(.leading, 10).padding(.trailing, 5)
        .frame(minHeight: 32)
        .slab(Palette.panel, radius: 9)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Unsaved changes")
    }

    private var saveTitle: String {
        if views.isFresh(views.selected) { return "Save View" }
        return views.selected.scope != .builtin && views.canWrite(views.selected) ? "Save" : "Save as View"
    }

    private func save() {
        if views.isFresh(views.selected) {
            Task { await views.saveFresh(scope: scope) }
        } else if views.selected.scope != .builtin, views.canWrite(views.selected) {
            Task { if await views.save() == .stale { ui.viewSheet = .conflict } }
        } else {
            Task { await views.startNew(from: views.current) }
        }
    }

    @ViewBuilder private func tokenView(_ token: Token, index: Int) -> some View {
        let ring = focused && highlighted == index
        switch token {
        case let .clause(position, clause):
            TokenChip(words: Words.condition(clause, name: workspace.valueName), grouped: isGroup(clause),
                      struck: unresolved(clause), ring: ring) {
                editing = position
            }
            .popover(isPresented: Binding(get: { editing == position }, set: { if !$0 { editing = nil } }), arrowEdge: .bottom) {
                ClauseEditor(workspace: workspace, index: position) { editing = nil }
            }
            .contextMenu { Button("Remove Condition") { remove(index) } }
        case .text(let text):
            TokenChip(words: Words.Condition(field: "title or description", comparison: "has", values: "“\(text)”"),
                      removable: true, ring: ring) {
                Task { await views.edit { $0.text = "" } }
            }
        case .hidden(let buckets):
            TokenChip(words: Words.Condition(field: "", comparison: "", values: "Hiding " + buckets.map(Words.bucket).joined(separator: ", ")),
                      quiet: true, ring: ring) { ui.display = true }
        case .arrangement(let words):
            TokenChip(words: Words.Condition(field: "", comparison: "", values: words), quiet: true, ring: ring) { ui.display = true }
        }
    }

    private func isGroup(_ clause: Clause) -> Bool {
        if case .either = clause.body { return true }
        if case .other = clause.body { return true }
        return false
    }

    /// A person no longer in the workspace: struck through, explained, never replaced.
    private func unresolved(_ clause: Clause) -> Bool {
        guard case let .match("assignee", values) = clause.body else { return false }
        return values.contains { value in
            if case .string(let id) = value, id != "me" { return workspace.person(id) == nil }
            return false
        }
    }

    private func open(_ index: Int) {
        guard index < tokens.count else { return ui.adding = true }
        switch tokens[index] {
        case .clause(let position, _): editing = position
        case .text: Task { await views.edit { $0.text = "" } }
        case .hidden, .arrangement: ui.display = true
        }
    }

    private func remove(_ index: Int) {
        guard index < tokens.count else { return }
        switch tokens[index] {
        case .clause(let position, _):
            Task { await views.edit { $0.clauses.remove(at: position) } }
        case .text: Task { await views.edit { $0.text = "" } }
        case .hidden: Task { await views.edit { $0.hidden = [] } }
        case .arrangement: Task { await views.edit { $0.grouping = .status; $0.order = ViewDefinition.defaultOrder } }
        }
        highlighted = max(0, min(highlighted, tokens.count - 2))
    }
}

/// A small button for the filter rows: plain, or the one filled choice.
struct Small: ButtonStyle {
    var primary = false
    @Environment(\.isEnabled) private var enabled
    @Environment(\.look) private var look

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(look.ui(12, primary ? .medium : .regular))
            .foregroundStyle(primary ? Palette.floor : Palette.ink)
            .padding(.horizontal, 9)
            .frame(height: 24)
            .background(RoundedRectangle(cornerRadius: 6, style: .continuous)
                .fill(primary ? Palette.ink : Palette.raised))
            .opacity(enabled ? (configuration.isPressed ? 0.75 : 1) : 0.45)
            .contentShape(Rectangle())
    }
}

/// One condition as a short phrase: "Status is not Done or Canceled".
struct TokenChip: View {
    let words: Words.Condition
    var grouped = false
    var struck = false
    var quiet = false
    var removable = false
    var ring = false
    let action: () -> Void
    @Environment(\.look) private var look

    private var phrase: [(String, Color)] {
        var parts: [(String, Color)] = []
        if !words.field.isEmpty { parts.append((words.field.prefix(1).uppercased() + words.field.dropFirst(), Palette.ink2)) }
        if !words.comparison.isEmpty { parts.append((words.comparison, Palette.ink3)) }
        parts.append((parts.isEmpty ? words.values.prefix(1).uppercased() + words.values.dropFirst() : words.values,
                      quiet ? Palette.ink2 : Palette.ink))
        return parts
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 4) {
                ForEach(Array(phrase.enumerated()), id: \.offset) { index, part in
                    Text(part.0).foregroundStyle(part.1)
                        .strikethrough(struck && index == phrase.count - 1, color: Palette.ink3)
                }
                if removable { Image(systemName: "xmark").font(.system(size: 8, weight: .bold)).foregroundStyle(Palette.ink3) }
            }
            .font(look.ui(12))
            .lineLimit(1)
            .padding(.horizontal, 8)
            .frame(height: 24)
            .background {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(grouped || quiet ? Color.clear : Palette.raised)
                    .overlay {
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .strokeBorder(ring ? Color(nsColor: .keyboardFocusIndicatorColor) : Palette.line3,
                                          style: StrokeStyle(lineWidth: ring ? 2 : 1, dash: grouped && !ring ? [3, 2] : []))
                            .opacity(quiet && !ring ? 0.6 : 1)
                    }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(struck ? "This person isn't in the workspace now, so this matches nothing until you change it."
              : removable ? "Remove this search" : words.sentence)
        .accessibilityLabel("Filter, \(words.sentence)" + (struck ? ", matches nothing" : ""))
    }
}

/// + : a picker grouped by field, values drawn with the list's own marks. Type to narrow
/// it, or to filter by a new label, a key, a cycle or text.
struct AddCondition: View {
    let workspace: WorkspaceModel
    let ui: ListUI
    var highlighted = false
    /// Adds into an either-or group instead of the filters.
    var into: ((Clause) -> Void)?
    @Environment(\.look) private var look
    @State private var showing = false

    var body: some View {
        Button { present(true) } label: {
            Image(systemName: "plus").font(.system(size: 10, weight: .semibold)).foregroundStyle(Palette.ink2)
                .frame(width: 24, height: 24)
                .background {
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(highlighted ? Color(nsColor: .keyboardFocusIndicatorColor) : Palette.line3,
                                      lineWidth: highlighted ? 2 : 1)
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(into == nil ? "Add a filter" : "Another condition")
        .accessibilityLabel(into == nil ? "Add a filter" : "Another condition")
        .popover(isPresented: Binding(get: { into == nil ? ui.adding || showing : showing }, set: { present($0) }),
                 arrowEdge: .bottom) {
            ChoicePicker(workspace: workspace) { choice in
                present(false)
                if let into, let clause = choice.clause { return into(clause) }
                Task {
                    await workspace.views.edit { definition in
                        if let clause = choice.clause { definition.add(clause) }
                        if let text = choice.text { definition.text = text }
                    }
                }
            }
        }
    }

    private func present(_ show: Bool) {
        showing = show
        if into == nil, !show { ui.adding = false }
    }
}

/// The mark the list uses for a value: status, priority, person; a quiet symbol otherwise.
struct ValueMark: View {
    let workspace: WorkspaceModel
    let field: String?
    let value: Value?

    var body: some View {
        Group {
            switch (field, value) {
            case ("status", .string(let raw)?): StatusMark(status: IssueStatus(rawValue: raw))
            case ("priority", .string(let raw)?): PriorityMark(priority: Priority(rawValue: raw), showNone: true)
            case ("assignee", .string("me")?): Avatar(person: workspace.me, size: 16)
            case ("assignee", .string(let id)?): Avatar(person: workspace.person(id), size: 16)
            case ("assignee", _): Avatar(person: nil, size: 16)
            case ("label", _): Circle().fill(Palette.ink3).frame(width: 7, height: 7)
            case ("cycle", _): symbol("arrow.triangle.2.circlepath")
            case ("parent", _): symbol("arrow.turn.down.right")
            case ("key", _): symbol("number")
            default: symbol("text.magnifyingglass")
            }
        }
        .frame(width: 16, height: 16)
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name).font(.system(size: 11)).foregroundStyle(Palette.ink3)
    }
}

/// A searchable list of filter choices under a heading per field, keyboard first.
struct ChoicePicker: View {
    let workspace: WorkspaceModel
    let choose: (WorkspaceModel.FilterChoice) -> Void
    @Environment(\.look) private var look
    @State private var typed = ""
    @State private var highlighted = 0
    @FocusState private var focused: Bool

    private var choices: [WorkspaceModel.FilterChoice] { Array(workspace.filterChoices(typed).prefix(60)) }

    var body: some View {
        let choices = self.choices
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").font(.system(size: 11)).foregroundStyle(Palette.ink3)
                TextField("", text: $typed, prompt: Text("Filter by status, person, label…").foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain).font(look.ui(13))
                    .focused($focused)
                    .onSubmit { if choices.indices.contains(highlighted) { choose(choices[highlighted]) } }
                    .onKeyPress(.downArrow) { highlighted = min(choices.count - 1, highlighted + 1); return .handled }
                    .onKeyPress(.upArrow) { highlighted = max(0, highlighted - 1); return .handled }
                    .onChange(of: typed) { highlighted = 0 }
                    .accessibilityLabel("Filter by")
            }
            .padding(.horizontal, 12).frame(height: 38)
            Palette.line2.frame(height: 1)
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 1) {
                        ForEach(Array(choices.enumerated()), id: \.element.id) { index, choice in
                            if index == 0 || choices[index - 1].group != choice.group {
                                Text(choice.group).font(look.ui(11, .medium)).foregroundStyle(Palette.ink3)
                                    .padding(.horizontal, 8).padding(.top, index == 0 ? 2 : 8).padding(.bottom, 2)
                                    .accessibilityAddTraits(.isHeader)
                            }
                            Button { choose(choice) } label: {
                                HStack(spacing: 9) {
                                    ValueMark(workspace: workspace, field: choice.field ?? (choice.text == nil ? nil : "text"),
                                              value: choice.value)
                                    Text(choice.label).font(look.ui(13)).foregroundStyle(Palette.ink).lineLimit(1)
                                    Spacer(minLength: 4)
                                }
                                .padding(.horizontal, 8).frame(height: 28)
                                .background(RoundedRectangle(cornerRadius: 7).fill(index == highlighted ? Palette.raised : .clear))
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(Bare())
                            .onHover { if $0 { highlighted = index } }
                            .accessibilityLabel(choice.title)
                            .id(index)
                        }
                    }
                    .padding(5)
                }
                .onChange(of: highlighted) { _, index in proxy.scrollTo(index) }
            }
            .frame(height: 300)
        }
        .frame(width: 270)
        .background(Palette.panel)
        .onAppear { focused = true }
    }
}

/// One condition: is or is not, and its values as the app's own rows with their marks.
/// Changes apply at once. An either-or group lists its parts and can take another.
struct ClauseEditor: View {
    let workspace: WorkspaceModel
    let index: Int
    let done: () -> Void
    @Environment(\.look) private var look
    @State private var typed = ""

    private var views: ViewsModel { workspace.views }
    private var clause: Clause? {
        let clauses = views.current?.clauses ?? []
        return clauses.indices.contains(index) ? clauses[index] : nil
    }

    private var shown: Clause? { clause }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let shown {
                switch shown.body {
                case let .match(field, _) where shown.shown != nil: setEditor(field, shown.shown ?? [])
                case let .match(field, values): matchEditor(shown, field: field, values: values)
                case .from, .upTo:
                    header(Words.field("cycle"), shown)
                    Text(Words.condition(shown, name: workspace.valueName).sentence)
                        .font(look.ui(13)).foregroundStyle(Palette.ink).padding(.horizontal, 8)
                case .either(let children): groupEditor(shown, children)
                case .other:
                    Text(Words.condition(shown, name: workspace.valueName).sentence)
                        .font(look.ui(12.5)).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 8)
                    Text("Made with the command line. It shows whole and can be removed here.")
                        .font(look.ui(11.5)).foregroundStyle(Palette.ink3).padding(.horizontal, 8)
                }
                Palette.line2.frame(height: 1).padding(.vertical, 2)
                Button { removeCondition() } label: {
                    HStack(spacing: 9) {
                        Image(systemName: "trash").font(.system(size: 11)).foregroundStyle(Palette.ink3).frame(width: 16)
                        Text("Remove Condition").font(look.ui(13)).foregroundStyle(Palette.ink)
                        Spacer()
                    }
                    .padding(.horizontal, 8).frame(height: 28).contentShape(Rectangle())
                }
                .buttonStyle(Bare())
            }
        }
        .padding(6)
        .frame(width: 260)
        .background(Palette.panel)
    }

    /// The field's name and is or is not, as two plain choices.
    private func header(_ title: String, _ clause: Clause) -> some View {
        HStack(spacing: 6) {
            Text(title.prefix(1).uppercased() + title.dropFirst()).font(look.ui(12, .medium)).foregroundStyle(Palette.ink2)
            Spacer()
            HStack(spacing: 2) {
                ForEach([false, true], id: \.self) { negated in
                    Button { write(negated: negated) } label: {
                        Text(negated ? "is not" : "is").font(look.ui(12, clause.negated == negated ? .medium : .regular))
                            .foregroundStyle(clause.negated == negated ? Palette.ink : Palette.ink3)
                            .padding(.horizontal, 8).frame(height: 22)
                            .background { if clause.negated == negated { Color.clear.slab(Palette.raised, radius: 6) } }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(clause.negated == negated ? .isSelected : [])
                }
            }
            .padding(2)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Palette.line2))
        }
        .padding(.horizontal, 8).padding(.top, 4).padding(.bottom, 2)
    }

    /// Status and priority: tick what shows. A tick always means "show these issues";
    /// there is no "is not" to read backwards (dev.35).
    @ViewBuilder private func setEditor(_ field: String, _ showing: [String]) -> some View {
        HStack {
            Text(Words.field(field).capitalizedFirst).font(look.ui(12, .medium)).foregroundStyle(Palette.ink2)
            Spacer()
            Text("Shows").font(look.ui(11.5)).foregroundStyle(Palette.ink3)
        }
        .padding(.horizontal, 8).padding(.top, 4).padding(.bottom, 2)
        ForEach(Clause.universe[field] ?? [], id: \.self) { raw in
            let on = showing.contains(raw)
            Button { show(field, raw, !on, showing) } label: {
                HStack(spacing: 9) {
                    ValueMark(workspace: workspace, field: field, value: .string(raw))
                    Text(field == "status" ? Words.status(raw) : Words.priority(raw)).font(look.ui(13)).foregroundStyle(Palette.ink)
                    Spacer(minLength: 8)
                    if on { Image(systemName: "checkmark").font(.system(size: 11)).foregroundStyle(Palette.ink2) }
                }
                .padding(.horizontal, 8).frame(height: 28)
                .contentShape(Rectangle())
            }
            .buttonStyle(Bare())
            .accessibilityLabel(field == "status" ? Words.status(raw) : Words.priority(raw))
            .accessibilityAddTraits(on ? .isSelected : [])
        }
    }

    /// Every value or none needs no condition, so it goes and the editor closes.
    private func show(_ field: String, _ raw: String, _ on: Bool, _ showing: [String]) {
        let next = on ? showing + [raw] : showing.filter { $0 != raw }
        if let condition = Clause.showing(field, next) { replace(condition) } else { removeCondition() }
    }

    @ViewBuilder private func matchEditor(_ clause: Clause, field: String, values: [Value]) -> some View {
        header(Words.field(field), clause)
        ScrollView {
            VStack(alignment: .leading, spacing: 1) {
                ForEach(Array(options(field, values).enumerated()), id: \.offset) { _, value in
                    let chosen = values.contains(value)
                    Button { toggle(value, on: !chosen) } label: {
                        HStack(spacing: 9) {
                            ValueMark(workspace: workspace, field: field, value: value)
                            Text(workspace.valueName(field, value).capitalizedFirst).font(look.ui(13)).foregroundStyle(Palette.ink)
                            Spacer(minLength: 8)
                            if chosen { Image(systemName: "checkmark").font(.system(size: 11)).foregroundStyle(Palette.ink2) }
                        }
                        .padding(.horizontal, 8).frame(height: 28)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(Bare())
                    .accessibilityLabel(workspace.valueName(field, value))
                    .accessibilityAddTraits(chosen ? .isSelected : [])
                }
            }
        }
        .frame(maxHeight: 240)
        if ["label", "key"].contains(field) {
            TextField("", text: $typed, prompt: Text(field == "label" ? "Another label" : "Another key").foregroundStyle(Palette.ink3))
                .textFieldStyle(.plain).font(look.ui(13))
                .padding(.horizontal, 8).frame(height: 28)
                .onSubmit {
                    let value = typed.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !value.isEmpty else { return }
                    toggle(.string(ViewDefinition.limited(value, field == "label" ? 40 : 36)), on: true)
                    typed = ""
                }
        }
    }

    /// The values this field can take here, with any already chosen kept in place.
    private func options(_ field: String, _ chosen: [Value]) -> [Value] {
        var all: [Value]
        switch field {
        case "status": all = IssueStatus.listOrder.map { .string($0.rawValue) }
        case "priority": all = Priority.allCases.map { .string($0.rawValue) }
        case "assignee":
            all = [.string("me")] + workspace.people.filter { !$0.me && $0.active }.map { .string($0.person) } + [.null]
        case "label": all = workspace.labels.map(Value.string)
        case "cycle": all = Set(workspace.rows.compactMap(\.cycle)).sorted().map { .integer(Int64($0)) } + [.null]
        default: all = []
        }
        for value in chosen where !all.contains(value) { all.append(value) }
        return all
    }

    /// Writes the condition as shown; unticking the last value removes it.
    private func toggle(_ value: Value, on: Bool) {
        guard let shown, case let .match(field, values) = shown.body else { return }
        var next = values
        if on, !next.contains(value) { next.append(value) }
        if !on { next.removeAll { $0 == value } }
        if next.isEmpty { return removeCondition() }
        replace(Clause(.match(field: field, values: next), negated: shown.negated))
    }

    private func write(negated: Bool) {
        guard var shown, shown.negated != negated else { return }
        shown.negated = negated
        replace(shown)
    }

    private func replace(_ clause: Clause) {
        change { $0[index] = clause }
    }

    private func removeCondition() {
        done()
        change { $0.remove(at: index) }
    }

    @ViewBuilder private func groupEditor(_ clause: Clause, _ children: [Clause]) -> some View {
        HStack {
            Text(clause.negated ? "None of these" : "Any of these").font(look.ui(12, .medium)).foregroundStyle(Palette.ink2)
            Spacer()
        }
        .padding(.horizontal, 8).padding(.top, 4)
        ForEach(Array(children.enumerated()), id: \.offset) { position, child in
            HStack(spacing: 9) {
                ValueMark(workspace: workspace, field: child.field, value: {
                    if case let .match(_, values) = child.body { return values.first }
                    return nil
                }())
                Text(Words.condition(child, name: workspace.valueName).sentence.capitalizedFirst)
                    .font(look.ui(12.5)).foregroundStyle(Palette.ink).lineLimit(2)
                Spacer()
                Button { removeChild(position) } label: { Image(systemName: "xmark").font(.system(size: 9, weight: .semibold)) }
                    .buttonStyle(.plain).foregroundStyle(Palette.ink3)
                    .accessibilityLabel("Remove \(Words.condition(child, name: workspace.valueName).sentence)")
            }
            .padding(.horizontal, 8).frame(minHeight: 28)
        }
        HStack(spacing: 8) {
            AddCondition(workspace: workspace, ui: ListUI(), into: { addChild($0) })
            Text("Or another condition").font(look.ui(12)).foregroundStyle(Palette.ink3)
        }
        .padding(.horizontal, 8)
    }

    private func addChild(_ child: Clause) {
        change { clauses in
            guard case var .either(children) = clauses[index].body else { return }
            children.append(child)
            clauses[index].body = .either(children)
        }
    }

    private func removeChild(_ position: Int) {
        change { clauses in
            guard case var .either(children) = clauses[index].body else { return }
            children.remove(at: position)
            if children.count == 1 {
                var single = children[0]
                if clauses[index].negated { single.negated.toggle() }
                clauses[index] = single
            } else {
                clauses[index].body = .either(children)
            }
        }
    }

    private func change(_ body: @escaping (inout [Clause]) -> Void) {
        Task {
            await views.edit { definition in
                var clauses = definition.clauses
                guard clauses.indices.contains(index) else { return }
                body(&clauses)
                definition.clauses = clauses
            }
        }
    }
}

extension String {
    var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
    var nilIfEmpty: String? { isEmpty ? nil : self }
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
                    .font(look.ui(11)).foregroundStyle(Palette.ink3).fixedSize(horizontal: false, vertical: true)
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
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(look.ui(11.5, .medium)).foregroundStyle(Palette.ink3)
            Text(formula).font(look.mono(11)).foregroundStyle(Palette.ink).fixedSize(horizontal: false, vertical: true)
        }
    }
}

// MARK: Layout

/// Lays tokens out in rows, wrapping at the window's width.
struct Flow: Layout {
    var spacing: CGFloat = 6

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0, widest: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width { x = 0; y += line + spacing; line = 0 }
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x - spacing)
        }
        return CGSize(width: min(widest, width), height: y + line)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX, y = bounds.minY, line: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.unspecified)
            if x > bounds.minX, x + size.width > bounds.maxX { x = bounds.minX; y += line + spacing; line = 0 }
            view.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(size))
            x += size.width + spacing
            line = max(line, size.height)
        }
    }
}
