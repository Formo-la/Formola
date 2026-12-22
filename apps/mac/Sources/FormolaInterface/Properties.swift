import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Every field of one issue, opened on demand beside the document. Each value is a quiet
/// Formola row that opens its choices, like the formula line; every change goes through
/// the same engine commands as the toolbar.
struct PropertiesView: View {
    let detail: IssueDetail
    let workspace: WorkspaceModel
    @Environment(\.look) private var look
    @Environment(\.openWindow) private var openWindow
    @State private var label = ""
    @State private var pickingDate = false

    private var ids: [String] { [detail.issue] }
    private var assignee: Person? { workspace.person(detail.assignee) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text("Properties").font(look.ui(TypeSize.control, .semibold)).foregroundStyle(Palette.ink).accessibilityAddTraits(.isHeader)
                field("Status") {
                    choice(Words.status(detail.status), label: "Status") { StatusMark(status: detail.state) } items: {
                        ForEach(IssueStatus.allCases, id: \.self) { status in
                            Button(Words.status(status.rawValue)) { Task { await set(status: status) } }
                        }
                    }
                }
                field("Priority") {
                    choice(Words.priority(detail.priority), label: "Priority") {
                        PriorityMark(priority: detail.level, showNone: true)
                    } items: {
                        ForEach(Priority.allCases, id: \.self) { priority in
                            Button(Words.priority(priority.rawValue)) { Task { await set(priority: priority) } }
                        }
                    }
                }
                field("Assignee") {
                    choice(assignee.map { $0.me ? "You" : $0.name } ?? "Unassigned", label: "Assignee") {
                        if let assignee { Avatar(person: assignee, size: 16) } else {
                            Image(systemName: "person").font(.system(size: 11)).foregroundStyle(Palette.ink3)
                        }
                    } items: {
                        if let me = workspace.me { Button("Assign to me") { Task { await workspace.assign(me, for: ids) } } }
                        ForEach(workspace.people.filter { !$0.me }) { person in
                            Button(person.name) { Task { await workspace.assign(person, for: ids) } }
                        }
                        Divider()
                        Button("Unassigned") { Task { await workspace.assign(nil, for: ids) } }
                    }
                }
                field("Due") {
                    // No due date reads as none, never as today's date.
                    choice(detail.due.map { Words.shortDate($0) } ?? "No due date", label: "Due",
                           color: detail.due.flatMap { Words.dueHint($0) } == "Late" ? Palette.signal : Palette.ink) {
                        Image(systemName: "calendar").font(.system(size: 11)).foregroundStyle(Palette.ink3)
                    } items: {
                        Button("Today") { due(inDays: 0) }
                        Button("Tomorrow") { due(inDays: 1) }
                        Button("In a week") { due(inDays: 7) }
                        Button("Pick a date…") { pickingDate = true }
                        if detail.due != nil {
                            Divider()
                            Button("Remove due date") { Task { await workspace.setDue(nil, for: ids) } }
                        }
                    }
                    .popover(isPresented: $pickingDate, arrowEdge: .leading) {
                        DatePicker("Due", selection: Binding(get: { detail.due.flatMap(Words.civil) ?? Date() },
                                                             set: { date in
                                                                 pickingDate = false
                                                                 Task { await workspace.setDue(date, for: ids) }
                                                             }),
                                   displayedComponents: .date)
                            .datePickerStyle(.graphical)
                            .labelsHidden()
                            .padding(12)
                    }
                }
                field("Labels") {
                    VStack(alignment: .leading, spacing: Gap.inset) {
                        ForEach(detail.labels, id: \.self) { name in
                            HStack(spacing: Gap.inset) {
                                LabelColorMenu(workspace: workspace, label: name, compact: true)
                                Text("#\(name)").font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink2)
                                Spacer()
                                Button { Task { await workspace.toggleLabel(name, for: detail.row) } } label: {
                                    Image(systemName: "xmark").font(.system(size: 8.5, weight: .semibold))
                                        .frame(width: 18, height: 18).contentShape(Rectangle())
                                }
                                .buttonStyle(.plain).foregroundStyle(Palette.ink3)
                                .accessibilityLabel("Remove label \(name)")
                            }
                            .padding(.leading, 10).padding(.trailing, 4)
                            .frame(height: 28)
                            .slab(Palette.raised, radius: 8)
                        }
                        TextField("", text: $label, prompt: Text("Add a label").foregroundStyle(Palette.ink3))
                            .textFieldStyle(.plain)
                            .font(look.ui(TypeSize.item))
                            .padding(.horizontal, 10)
                            .frame(height: 30)
                            .slab(Palette.raised, radius: 8)
                            .onSubmit {
                                let name = label.trimmingCharacters(in: .whitespaces)
                                guard !name.isEmpty, !detail.labels.contains(name) else { return }
                                label = ""
                                Task { await workspace.toggleLabel(name, for: detail.row) }
                            }
                            .accessibilityLabel("Add a label")
                    }
                }
                field("Cycle") {
                    if workspace.settings?.cycles.enabled == true {
                        choice(workspace.window(detail.cycle).map(Words.cycle) ?? detail.cycle.map { "Cycle \($0)" } ?? "No cycle",
                               label: "Cycle") {
                            Image(systemName: "arrow.triangle.2.circlepath").font(.system(size: 11)).foregroundStyle(Palette.ink3)
                        } items: {
                            CycleItems(workspace: workspace, ids: [detail.issue], current: detail.cycle)
                        }
                    } else {
                        Text("Cycles are off. Turn them on in Settings.")
                            .font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink3)
                    }
                }
                field("Parent") {
                    if let parent = detail.parent {
                        Button { workspace.open(parent); openWindow(id: WindowID.issue) } label: {
                            HStack(spacing: Gap.inset) {
                                Image(systemName: "arrow.turn.left.up").font(.system(size: 10.5, weight: .medium))
                                Text("Open parent").font(look.ui(TypeSize.item))
                                Spacer()
                            }
                            .foregroundStyle(Palette.ink2)
                            .padding(.horizontal, 10).frame(height: 30)
                            .slab(Palette.raised, radius: 8)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    } else {
                        Text("None, it's a top-level issue").font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink3)
                    }
                }
                field("Key") {
                    Text(detail.key).font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink2).textSelection(.enabled)
                }
            }
            .padding(16)
            .disabled(!workspace.canWrite)
        }
        .background(Palette.panel)
    }

    private func field<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(look.ui(TypeSize.caption, .medium)).foregroundStyle(Palette.ink3)
            content()
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    /// A value row: its mark, its name and a quiet chevron; a native menu holds the choices.
    private func choice<Icon: View, Items: View>(_ value: String, label: String, color: Color = Palette.ink,
                                                 @ViewBuilder icon: () -> Icon,
                                                 @ViewBuilder items: () -> Items) -> some View {
        Menu { items() } label: {
            HStack(spacing: Gap.control) {
                icon().frame(width: 16)
                Text(value).font(look.ui(TypeSize.item)).foregroundStyle(color).lineLimit(1)
                Spacer(minLength: 6)
                Image(systemName: "chevron.up.chevron.down").font(.system(size: 8.5, weight: .semibold))
                    .foregroundStyle(Palette.ink3)
            }
            .padding(.horizontal, 10)
            .frame(height: 30)
            .slab(Palette.raised, radius: 8)
            .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .accessibilityLabel(label)
        .accessibilityValue(value)
    }

    private func due(inDays days: Int) {
        let calendar = Calendar.current
        let today = calendar.startOfDay(for: Date())
        let date = calendar.date(byAdding: .day, value: days, to: today) ?? today
        Task { await workspace.setDue(date, for: ids) }
    }

    private func set(status: IssueStatus) async {
        guard status.rawValue != detail.status else { return }
        await workspace.mark(status, for: ids)
    }

    private func set(priority: Priority) async {
        guard priority.rawValue != detail.priority else { return }
        await workspace.setPriority(priority, for: ids)
    }
}

/// One issue in a window of its own. It shares every letter with the issue's tab.
struct SingleIssueWindow: View {
    let app: AppModel
    let issue: String?
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @State private var properties = false
    @State private var ui = ListUI()
    /// The workspace this issue is in. macOS can bring the window back before it is open.
    @State private var home: WorkspaceModel?

    private var document: IssueDocument? { issue.flatMap { home?.held($0) } }

    var body: some View {
        Group {
            if let workspace = home, let document {
                VStack(spacing: 0) {
                    Text(document.key).font(look.mono(TypeSize.label)).foregroundStyle(Palette.ink2).frame(height: 30)
                    DocumentView(app: app, document: document, workspace: workspace, properties: $properties)
                }
                .inspector(isPresented: $properties) {
                    if let detail = document.detail { PropertiesView(detail: detail, workspace: workspace) }
                }
                .navigationTitle(document.key)
                .focusedSceneValue(\.issueTarget, IssueTarget(issue: document.id, ui: ui))
                .focusedSceneValue(\.propertiesShown, $properties.animation(look.move(MoveMs.panel)))
                .sheet(item: Binding(get: { ui.sheet }, set: { ui.sheet = $0 })) { sheet in
                    ToolSheetView(sheet: sheet, workspace: workspace, ui: ui)
                }
            } else {
                Quiet(text: "This issue isn't open in a workspace.")
            }
        }
        .workspaceFrame(WindowSize.single, minimumHeight: 460)
        .onAppear(perform: enter)
        .onChange(of: app.workspace.map(ObjectIdentifier.init)) { enter() }
        // Its workspace closed, or the issue was deleted for good.
        .onChange(of: document == nil) { _, gone in if gone, home != nil { dismiss() } }
        .onDisappear(perform: leave)
        .ignoresSafeArea(edges: .top)
        .background(Palette.floor)
    }

    private func enter() {
        guard home == nil, let issue, let workspace = app.workspace else { return }
        home = workspace
        workspace.hold(issue)
    }

    private func leave() {
        guard let issue, let left = home else { return }
        home = nil
        Task { await left.release(issue) }
    }
}
