import AppKit
import FormolaModel
import SwiftUI

/// A page that scrolls when it has to. What opens on it can bring itself into sight.
struct Scroll<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        ScrollViewReader { page in
            ScrollView { content().environment(\.page, page) }.scrollBounceBehavior(.basedOnSize)
        }
    }
}

private struct PageKey: EnvironmentKey {
    static var defaultValue: ScrollViewProxy? { nil }
}

extension EnvironmentValues {
    var page: ScrollViewProxy? {
        get { self[PageKey.self] }
        set { self[PageKey.self] = newValue }
    }
}

/// A settings page in the canvas style: quiet headings over flat panels.
struct Pane<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        Scroll {
            VStack(alignment: .leading, spacing: 18) { content() }
                .frame(maxWidth: .infinity, alignment: .leading)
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
    var icon: String?
    let title: String
    var detail: String?
    var tone: SyncGlance.Tone?
    @ViewBuilder let trailing: () -> Trailing
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.section) {
            if let icon {
                Image(systemName: icon).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.ink2)
                    .frame(width: 30, height: 30)
                    .slab(Palette.raised, radius: 8)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                if let detail {
                    HStack(spacing: Gap.inset) {
                        if let tone { SyncDot(tone: tone) }
                        Text(detail).font(look.ui(TypeSize.metadata)).foregroundStyle(tone == nil ? Palette.ink3 : Palette.ink2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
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

/// A setting that is on or off. VoiceOver doesn't connect the switch with the text beside
/// it, so the switch has the name too.
struct SettingSwitch: View {
    let title: String
    var detail: String?
    let isOn: Binding<Bool>

    var body: some View {
        SettingRow(title: title, detail: detail) {
            Toggle(title, isOn: isOn).labelsHidden().toggleStyle(.switch).accessibilityLabel(title)
        }
    }
}

/// A setting with a few fixed answers.
struct SettingPicker<Value: Hashable, Choices: View>: View {
    let title: String
    let selection: Binding<Value>
    @ViewBuilder let choices: () -> Choices

    var body: some View {
        SettingRow(title: title) {
            Picker(title, selection: selection, content: choices).labelsHidden().fixedSize()
        }
    }
}

/// A small picture to click, with room around it to hit.
struct IconButton: View {
    let icon: String
    let label: String
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            Image(systemName: icon).font(.system(size: 12)).frame(width: 28, height: 28).contentShape(Rectangle())
        }
        .buttonStyle(.plain).foregroundStyle(Palette.ink3)
        .help(label).accessibilityLabel(label)
    }
}

/// A way out that few people need, in words under everything else.
struct Aside: ButtonStyle {
    @Environment(\.look) private var look
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.underline().font(look.ui(TypeSize.label))
            .foregroundStyle(configuration.isPressed ? Palette.ink2 : Palette.ink3)
            .padding(.vertical, 5).contentShape(Rectangle())
            .opacity(enabled ? 1 : 0.4)
    }
}

/// Asks once more before something that can't simply be undone, right where it was asked for.
/// On a long page that place can be out of sight, so it comes into view by itself.
struct ConfirmCard: View {
    let title: String
    let detail: String
    let keep: String
    let act: String
    var option: (title: String, isOn: Binding<Bool>)?
    let cancel: () -> Void
    let confirm: () -> Void
    @State private var mark = UUID()
    @Environment(\.look) private var look
    @Environment(\.page) private var page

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
        .id(mark)
        .transition(.opacity)
        .onAppear { announce(title) }
        .task {
            // The page has room to scroll once it was laid out with this card, and all of it
            // once it stops growing.
            for milliseconds in [30, 220] {
                guard (try? await Task.sleep(for: .milliseconds(milliseconds))) != nil else { return }
                withAnimation(look.move(MoveMs.control)) { page?.scrollTo(mark) }
            }
        }
    }
}

/// What the others call this Mac. Only what someone typed here is a decision, so a page that
/// stays open never puts an earlier name back.
struct DeviceNameField: View {
    let app: AppModel
    /// Nil until someone types.
    @Binding var typed: String?
    let submit: () -> Void

    var body: some View {
        // Emptied, it goes back to what the system calls this Mac.
        Field(label: "Name of this Mac", text: Binding(get: { typed ?? app.deviceName }, set: { typed = $0 == app.deviceName ? nil : $0 }),
              prompt: app.computer, submit: submit)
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
