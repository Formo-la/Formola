import AppKit
import CoreImage.CIFilterBuiltins
import FormolaModel
import FormolaProcess
import SwiftUI

/// Says what came up or changed in place to someone who hears the screen.
@MainActor func announce(_ text: String) { Announcer.say(text) }

/// Where that goes. Tests listen here.
@MainActor enum Announcer {
    static var say: @MainActor (String) -> Void = { AccessibilityNotification.Announcement($0).post() }
}

/// One page of a guided flow: what this is, what someone needs for it, and the choice at
/// its foot, which stays in place while the rest scrolls.
struct FlowPage<Content: View, Actions: View>: View {
    let title: String
    let detail: String
    /// What nobody may miss when the page comes up, such as why the last answer didn't do.
    var news: String?
    @ViewBuilder let content: () -> Content
    @ViewBuilder let actions: () -> Actions
    @Environment(\.look) private var look

    var body: some View {
        VStack(spacing: 0) {
            Scroll {
                VStack(alignment: .leading, spacing: 14) {
                    VStack(alignment: .leading, spacing: Gap.tight) {
                        Text(title).font(look.ui(TypeSize.body, .semibold)).foregroundStyle(Palette.ink)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityAddTraits(.isHeader)
                        Note(text: detail)
                    }
                    content()
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 22).padding(.vertical, 18)
            }
            HStack(spacing: Gap.control) {
                Spacer(minLength: 0)
                actions()
            }
            .padding(.horizontal, 22).padding(.bottom, 18).padding(.top, Gap.control)
        }
        // A page replaces another in place, so say which one is there now.
        .onAppear { announce([title, news].compactMap { $0 }.joined(separator: ". ")) }
        .onChange(of: news) { if let news { announce(news) } }
    }
}

/// How far a guided set-up is. The page itself says what this step is.
struct StepBar: View {
    let step: Int
    let steps: Int
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.tight) {
            ForEach(1...steps, id: \.self) { index in
                Capsule().fill(index <= step ? Palette.ink : Palette.line2).frame(height: 3)
            }
        }
        .animation(look.fade(FadeMs.feedback), value: step)
        .accessibilityElement()
        .accessibilityLabel("Step \(step) of \(steps)")
        .accessibilityAddTraits(.isStaticText)
    }
}

/// Work in progress whose length nobody knows.
struct Working: View {
    let text: String
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: Gap.row) {
            ProgressView().controlSize(.small).accessibilityHidden(true)
            Text(text).font(look.ui(TypeSize.item)).foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.updatesFrequently)
        .onChange(of: text) { announce(text) }
    }
}

/// How long an invitation, code or comparison lasts. The system draws the countdown, so
/// nothing here wakes up for it.
struct Countdown: View {
    let end: Date
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: "clock").font(.system(size: 10.5, weight: .medium)).accessibilityHidden(true)
            Text("Expires in \(Text(timerInterval: Date()...max(end, Date()), countsDown: true).monospacedDigit())")
        }
        .font(look.ui(TypeSize.label)).foregroundStyle(Palette.ink)
        .padding(.horizontal, 10)
        .frame(height: 26)
        // The border of a continuous capsule sticks out at both ends.
        .background(Capsule(style: .circular).fill(Palette.raised))
        .overlay(Capsule(style: .circular).strokeBorder(Palette.line2, lineWidth: 1))
    }
}

/// Text to take along, whole and selectable, with a button that copies it.
struct CopyBox: View {
    let label: String
    let text: String
    /// A code, shown in groups of four and read out one character at a time.
    var isCode = false
    @Environment(\.look) private var look

    var body: some View {
        HStack(alignment: .top, spacing: Gap.control) {
            Text(isCode ? SyncWords.grouped(text) : text).font(look.mono(TypeSize.item)).foregroundStyle(Palette.ink)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 5)
                .accessibilityLabel(label)
                .accessibilityValue(isCode ? SyncWords.spelled(text) : text)
            CopyButton(title: "Copy", text: text)
                .accessibilityLabel("Copy \(label.lowercased())")
        }
        .padding(.leading, 11).padding([.trailing, .vertical], 5)
        .slab(Palette.floor, radius: 9)
        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(Palette.line2, lineWidth: 1))
    }
}

/// Copies text and says so until there is other text to copy.
struct CopyButton: View {
    let title: String
    let text: String
    /// Clipboard managers are asked not to keep it.
    var secret = false
    @State private var copied: String?

    var body: some View {
        Button(copied == text ? "Copied" : title) {
            Pasteboard.copy(text, secret: secret)
            copied = text
            announce("Copied")
        }
        .buttonStyle(Secondary())
    }
}

/// An invitation as a code to scan. Always dark on light, which is what cameras read.
struct QRCode: View {
    let text: String
    var size: CGFloat = 164

    var body: some View {
        if let image = Self.image(text) {
            Image(decorative: image, scale: 1).interpolation(.none).resizable()
                .frame(width: size, height: size)
                .padding(10)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(.white))
                .accessibilityElement()
                .accessibilityLabel("Invitation as a code to scan")
                .accessibilityAddTraits(.isImage)
        }
    }

    static func image(_ text: String) -> CGImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        return CIContext().createCGImage(output, from: output.extent)
    }
}
