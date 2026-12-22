import FormolaModel
import FormolaProcess
import SwiftUI

/// Two devices changed the same thing apart from each other. Every version is here, and
/// keeping one settles it on every device. None is called the newest, because none is.
struct ConflictCard: View {
    let conflict: Conflict
    /// Someone else's comment is theirs to settle.
    var enabled = true
    let keep: (Value) async -> Bool
    @State private var chosen: Int?
    @State private var whole = false
    @State private var saving = false
    @Environment(\.look) private var look

    private var isLife: Bool { conflict.field == "life" }
    private var choice: Conflict.Version? { conflict.versions.first { $0.id == (chosen ?? conflict.versions.first(where: \.shown)?.id) } }
    private var isLong: Bool { conflict.versions.contains { $0.words.count > 400 } }

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.row) {
            HStack(spacing: Gap.control) {
                Circle().fill(Palette.signal).frame(width: 6, height: 6).accessibilityHidden(true)
                Text("Review conflict · \(Words.disputed(conflict.field).replacingOccurrences(of: "the ", with: ""))")
                    .font(look.ui(TypeSize.item, .semibold)).foregroundStyle(Palette.ink)
            }
            .accessibilityAddTraits(.isHeader)
            Note(text: Words.conflictReason(conflict))
            if isLife { decide } else { choose }
        }
        .padding(13)
        .slab(Palette.panel, radius: 12)
        .accessibilityElement(children: .contain)
        .onChange(of: conflict) { chosen = nil }
    }

    private var decide: some View {
        HStack(spacing: Gap.control) {
            ForEach(conflict.versions) { version in
                Button(version.words) { settle(version) }
                    .buttonStyle(Secondary(danger: version.value.string == "deleted"))
            }
        }
        .disabled(!enabled || saving)
    }

    @ViewBuilder private var choose: some View {
        VStack(spacing: Gap.inset) {
            ForEach(conflict.versions) { version in
                ChoiceRow(title: text(version), detail: about(version), on: choice?.id == version.id, enabled: enabled) {
                    chosen = version.id
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Versions of \(Words.disputed(conflict.field))")
        HStack(spacing: Gap.control) {
            if isLong {
                Button(whole ? "Show less" : "Show all of it") { whole.toggle() }
                    .buttonStyle(.plain).font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink3)
            }
            Spacer()
            if enabled {
                Button(conflict.looksAlike ? "Keep this" : "Keep this \(noun)") { if let choice { settle(choice) } }
                    .buttonStyle(Primary()).disabled(saving || choice == nil)
            } else {
                Note(text: "Only the person who wrote it can choose.", color: Palette.ink3)
            }
        }
    }

    private var noun: String { Words.disputed(conflict.field).replacingOccurrences(of: "the ", with: "") }

    private func text(_ version: Conflict.Version) -> String {
        guard isLong, !whole, version.words.count > 400 else { return version.words }
        return version.words.prefix(400) + "…"
    }

    private func about(_ version: Conflict.Version) -> String {
        [version.author, version.shown ? "Shown for now" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    private func settle(_ version: Conflict.Version) {
        saving = true
        Task {
            _ = await keep(version.value)
            saving = false
        }
    }
}
