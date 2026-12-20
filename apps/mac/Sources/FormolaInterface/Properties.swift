import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Every field of one issue, opened on demand beside the document. Each change goes
/// through the same engine commands as the toolbar.
struct PropertiesView: View {
    let detail: IssueDetail
    let workspace: WorkspaceModel
    @Environment(\.look) private var look
    @State private var label = ""

    private var ids: [String] { [detail.issue] }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text("Properties").font(look.ui(13, .semibold)).foregroundStyle(Palette.ink).accessibilityAddTraits(.isHeader)
                field("Status") {
                    Picker("Status", selection: Binding(get: { detail.status },
                                                        set: { value in Task { await set(status: value) } })) {
                        ForEach(IssueStatus.allCases, id: \.rawValue) { Text(Words.status($0.rawValue)).tag($0.rawValue) }
                    }
                }
                field("Priority") {
                    Picker("Priority", selection: Binding(get: { detail.priority },
                                                          set: { value in Task { await set(priority: value) } })) {
                        ForEach(Priority.allCases, id: \.rawValue) { Text(Words.priority($0.rawValue)).tag($0.rawValue) }
                    }
                }
                field("Assignee") {
                    Picker("Assignee", selection: Binding(get: { detail.assignee ?? "" },
                                                          set: { value in Task { await workspace.assign(workspace.person(value), for: ids) } })) {
                        Text("Unassigned").tag("")
                        ForEach(workspace.people) { Text($0.me ? "\($0.name) (you)" : $0.name).tag($0.person) }
                    }
                }
                field("Due") {
                    // No due date reads as none, never as today's date.
                    if let due = detail.due.flatMap(Words.civil) {
                        HStack {
                            DatePicker("Due", selection: Binding(get: { due },
                                                                 set: { date in Task { await workspace.setDue(date, for: ids) } }),
                                       displayedComponents: .date)
                                .labelsHidden()
                            Button("Remove") { Task { await workspace.setDue(nil, for: ids) } }.buttonStyle(.plain)
                                .foregroundStyle(Palette.ink3)
                        }
                    } else {
                        Menu("No due date") {
                            Button("Today") { due(inDays: 0) }
                            Button("Tomorrow") { due(inDays: 1) }
                            Button("In a week") { due(inDays: 7) }
                        }
                        .fixedSize()
                    }
                }
                field("Labels") {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(detail.labels, id: \.self) { name in
                            HStack {
                                Text("#\(name)").font(look.mono(12)).foregroundStyle(Palette.ink2)
                                Spacer()
                                Button { Task { await workspace.toggleLabel(name, for: detail.row) } } label: {
                                    Image(systemName: "xmark").font(.system(size: 9, weight: .semibold))
                                }
                                .buttonStyle(.plain).foregroundStyle(Palette.ink3)
                                .accessibilityLabel("Remove label \(name)")
                            }
                        }
                        TextField("Add a label", text: $label)
                            .textFieldStyle(.roundedBorder)
                            .onSubmit {
                                let name = label.trimmingCharacters(in: .whitespaces)
                                guard !name.isEmpty, !detail.labels.contains(name) else { return }
                                label = ""
                                Task { await workspace.toggleLabel(name, for: detail.row) }
                            }
                    }
                }
                field("Cycle") {
                    Text(workspace.settings?.cycles.enabled == true
                         ? "Moving between cycles isn't available in this build yet." : "Cycles are off.")
                        .foregroundStyle(Palette.ink3)
                }
                field("Parent") {
                    if let parent = detail.parent {
                        Button("Open parent") { workspace.open(parent) }.buttonStyle(.plain).foregroundStyle(Palette.ink2)
                    } else {
                        Text("None").foregroundStyle(Palette.ink3)
                    }
                }
                field("Key") {
                    Text(detail.key).font(look.mono(12)).foregroundStyle(Palette.ink2).textSelection(.enabled)
                }
            }
            .font(look.ui(12.5))
            .padding(16)
            .disabled(!workspace.canWrite)
        }
        .background(Palette.panel)
    }

    private func due(inDays days: Int) {
        let calendar = Calendar.current
        let today = calendar.startOfDay(for: Date())
        let date = calendar.date(byAdding: .day, value: days, to: today) ?? today
        Task { await workspace.setDue(date, for: ids) }
    }

    private func field<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(look.ui(11, .medium)).foregroundStyle(Palette.ink3)
            content().labelsHidden()
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    private func set(status raw: String) async {
        guard let status = IssueStatus(rawValue: raw), raw != detail.status else { return }
        await workspace.setStatus(status, for: ids)
    }

    private func set(priority raw: String) async {
        guard let priority = Priority(rawValue: raw), raw != detail.priority else { return }
        await workspace.setPriority(priority, for: ids)
    }
}

/// One issue in its own window, sharing the document with its tab.
struct SingleIssueWindow: View {
    let app: AppModel
    let issue: String?
    @Environment(\.look) private var look
    @State private var properties = false
    @State private var ui = ListUI()
    @State private var document: IssueDocument?

    var body: some View {
        Group {
            if let workspace = app.workspace, let document {
                VStack(spacing: 0) {
                    Text(document.key).font(look.mono(12)).foregroundStyle(Palette.ink2).frame(height: 30)
                    DocumentView(document: document, workspace: workspace, properties: $properties)
                }
                .inspector(isPresented: $properties) {
                    if let detail = document.detail { PropertiesView(detail: detail, workspace: workspace) }
                }
                .navigationTitle(document.key)
                .focusedSceneValue(\.issueTarget, document.id)
                .sheet(item: Binding(get: { ui.sheet }, set: { ui.sheet = $0 })) { sheet in
                    ToolSheetView(sheet: sheet, workspace: workspace, ui: ui)
                }
                .onDisappear { Task { _ = await document.finish() } }
            } else {
                Quiet(text: "This issue isn't open in a workspace.")
            }
        }
        .frame(width: WindowSize.single.width, height: WindowSize.single.height)
        .task(id: issue) { document = issue.flatMap { app.workspace?.document($0) } }
        .ignoresSafeArea(edges: .top)
        .background(Palette.floor)
    }
}
