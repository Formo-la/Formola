import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Title and description use AppKit's text view directly: spelling, text services,
/// undo and marked text behave as on any Mac, and the draft knows when an input
/// method is still composing.
struct NativeText: NSViewRepresentable {
    @Binding var text: String
    var font: NSFont
    var color: NSColor = NSColor(Palette.ink)
    var placeholder = ""
    var singleLine = false
    var label: String
    var editable = true
    var onEdit: (_ composing: Bool) -> Void = { _ in }
    var onCommit: (DraftTrigger) -> Void = { _ in }
    var onEscape: () -> Void = {}
    /// Command-Return in this field only, for example Send in the reply composer.
    var onCommandReturn: (() -> Void)?

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> PlaceholderTextView {
        let view = PlaceholderTextView(usingTextLayoutManager: false)
        view.delegate = context.coordinator
        view.isRichText = false
        view.importsGraphics = false
        view.allowsUndo = true
        view.isContinuousSpellCheckingEnabled = true
        view.drawsBackground = false
        view.textContainerInset = .zero
        view.textContainer?.lineFragmentPadding = 0
        view.textContainer?.widthTracksTextView = true
        view.isVerticallyResizable = true
        view.isHorizontallyResizable = false
        view.string = text
        apply(view)
        return view
    }

    func updateNSView(_ view: PlaceholderTextView, context: Context) {
        context.coordinator.parent = self
        if view.string != text, !view.hasMarkedText() {
            view.string = text
            view.needsDisplay = true
        }
        apply(view)
    }

    private func apply(_ view: PlaceholderTextView) {
        view.font = font
        view.textColor = color
        view.insertionPointColor = color
        view.isEditable = editable
        view.placeholder = placeholder
        view.commandReturn = onCommandReturn
        view.setAccessibilityLabel(label)
    }

    /// Measures the text for the offered width without touching the live layout, so the
    /// view wraps to its frame and grows with its lines.
    func sizeThatFits(_ proposal: ProposedViewSize, nsView: PlaceholderTextView, context: Context) -> CGSize? {
        let width = max(proposal.width ?? 480, 40)
        let sample = nsView.string.isEmpty ? " " : nsView.string + (nsView.string.hasSuffix("\n") ? " " : "")
        let bounds = NSAttributedString(string: sample, attributes: [.font: font])
            .boundingRect(with: NSSize(width: width, height: .greatestFiniteMagnitude),
                          options: [.usesLineFragmentOrigin, .usesFontLeading])
        return CGSize(width: width, height: ceil(bounds.height) + 2)
    }

    @MainActor final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: NativeText

        init(_ parent: NativeText) { self.parent = parent }

        func textDidChange(_ notification: Notification) {
            guard let view = notification.object as? NSTextView else { return }
            parent.text = view.string
            parent.onEdit(view.hasMarkedText())
            view.invalidateIntrinsicContentSize()
        }

        func textDidEndEditing(_ notification: Notification) {
            parent.onCommit(.blur)
        }

        func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            switch selector {
            case #selector(NSResponder.insertNewline(_:)) where parent.singleLine:
                parent.onCommit(.enter)
                return true
            case #selector(NSResponder.cancelOperation(_:)):
                parent.onEscape()
                return true
            default:
                return false
            }
        }
    }
}

final class PlaceholderTextView: NSTextView {
    var placeholder = "" { didSet { if placeholder != oldValue { needsDisplay = true } } }
    var commandReturn: (() -> Void)?

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if let commandReturn, window?.firstResponder === self, event.keyCode == 36,
           event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command {
            commandReturn()
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard string.isEmpty, !hasMarkedText(), !placeholder.isEmpty else { return }
        let attributes: [NSAttributedString.Key: Any] = [.font: font ?? .systemFont(ofSize: 13),
                                                         .foregroundColor: NSColor(Palette.ink3)]
        placeholder.draw(at: NSPoint(x: textContainerInset.width, y: textContainerInset.height), withAttributes: attributes)
    }

    override func becomeFirstResponder() -> Bool {
        needsDisplay = true
        return super.becomeFirstResponder()
    }
}

extension Look {
    /// AppKit fonts for the text views, matching the SwiftUI faces.
    func nsFont(_ size: CGFloat, _ weight: NSFont.Weight = .regular) -> NSFont {
        guard !systemFace else { return .systemFont(ofSize: size, weight: weight) }
        let descriptor = NSFontDescriptor(fontAttributes: [.family: "Inter", .traits: [NSFontDescriptor.TraitKey.weight: weight.rawValue]])
        return NSFont(descriptor: descriptor, size: size).flatMap { $0.familyName == "Inter" ? $0 : nil }
            ?? .systemFont(ofSize: size, weight: weight)
    }
}
