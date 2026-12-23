import FormolaModel
import SwiftUI

/// Who can read the open workspace, and what opens it when every device is gone.
struct PrivacyPane: View {
    let app: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Pane {
            if let workspace = app.workspace {
                PaneSection(workspace.name) {
                    row("key", "Recovery key", SyncWords.keeper(workspace.sync.state), workspace.sync)
                    row("laptopcomputer", "Devices", SyncWords.readers(workspace.sync.state), workspace.sync)
                }
            }
            PaneSection("Sharing") {
                Unavailable(title: "Published copies",
                            reason: "Let Share publish a read-only copy of an issue. Publishing isn't available in this build yet.")
            }
            Note(text: "When sync is on, issues are encrypted on this Mac before they leave. Formola doesn't encrypt what stays on this Mac. FileVault does, for the whole disk.")
            if app.canSync { PreviewNote() }
        }
    }

    private func row(_ icon: String, _ title: String, _ detail: String, _ sync: SyncModel) -> some View {
        SettingRow(icon: icon, title: title, detail: detail) {
            if sync.isSetUp {
                Button("Manage") { openWindow(id: WindowID.sync) }.buttonStyle(Secondary())
                    .accessibilityLabel("Manage \(title.lowercased())")
            }
        }
    }
}
