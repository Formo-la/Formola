import AppKit
import FormolaModel
import SwiftUI

/// A settings page in the canvas style: quiet headings over flat panels.
struct Pane<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) { content() }
                .padding(20)
        }
        .frame(minHeight: 320)
        .background(Palette.floor)
    }
}

struct PaneSection<Content: View>: View {
    @Environment(\.look) private var look
    let title: String
    var footer: String?
    @ViewBuilder let content: () -> Content

    init(_ title: String, footer: String? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.title = title
        self.footer = footer
        self.content = content
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.control) {
            Text(title.uppercased()).font(look.ui(TypeSize.caption, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
                .accessibilityAddTraits(.isHeader)
            VStack(alignment: .leading, spacing: Gap.section) { content() }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .slab(Palette.panel, radius: 12)
            if let footer {
                Text(footer).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .font(look.ui(TypeSize.control))
        .foregroundStyle(Palette.ink)
    }
}

/// One thing to set: what it is, how it stands, and what can be done about it.
struct SettingRow<Trailing: View>: View {
    let icon: String
    let title: String
    let detail: String
    var tone: SyncGlance.Tone?
    @ViewBuilder let trailing: () -> Trailing
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.section) {
            Image(systemName: icon).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.ink2)
                .frame(width: 30, height: 30)
                .slab(Palette.raised, radius: 8)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                HStack(spacing: Gap.inset) {
                    if let tone { SyncDot(tone: tone) }
                    Text(detail).font(look.ui(TypeSize.metadata)).foregroundStyle(tone == nil ? Palette.ink3 : Palette.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            trailing()
        }
    }
}

extension SettingRow where Trailing == EmptyView {
    init(icon: String, title: String, detail: String, tone: SyncGlance.Tone? = nil) {
        self.init(icon: icon, title: title, detail: detail, tone: tone) { EmptyView() }
    }
}

/// Asks once more before something that can't simply be undone, right where it was asked for.
struct ConfirmCard: View {
    let title: String
    let detail: String
    let keep: String
    let act: String
    var option: (title: String, isOn: Binding<Bool>)?
    let cancel: () -> Void
    let confirm: () -> Void
    @Environment(\.look) private var look

    var body: some View {
        VStack(alignment: .leading, spacing: Gap.row) {
            Text(title).font(look.ui(TypeSize.control, .semibold)).foregroundStyle(Palette.ink)
                .accessibilityAddTraits(.isHeader)
            Note(text: detail)
            if let option {
                Toggle(option.title, isOn: option.isOn).toggleStyle(.checkbox)
                    .font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink)
            }
            HStack(spacing: Gap.control) {
                Spacer()
                Button(keep, action: cancel).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
                Button(act, action: confirm).buttonStyle(Secondary(danger: true))
            }
        }
        .padding(13)
        .slab(Palette.raised, radius: 11)
        .transition(.opacity)
    }
}

/// A text field in the canvas style, for the windows and settings that ask for something.
struct Field: View {
    let label: String
    @Binding var text: String
    var prompt = ""
    var mono = false
    /// The first thing to fill in on its page.
    var first = false
    var submit: () -> Void = {}
    @Environment(\.look) private var look
    @FocusState private var focused: Bool

    var body: some View {
        TextField("", text: $text, prompt: Text(prompt).foregroundStyle(Palette.ink3))
            .textFieldStyle(.plain)
            .font(mono ? look.mono(TypeSize.item) : look.ui(TypeSize.control))
            .foregroundStyle(Palette.ink)
            .padding(.horizontal, 10)
            .frame(height: 32)
            .slab(Palette.floor, radius: 8)
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(focused ? Palette.line3 : Palette.line2, lineWidth: 1))
            .focused($focused)
            .onAppear { if first { focused = true } }
            .onSubmit(submit)
            .accessibilityLabel(label)
    }
}
