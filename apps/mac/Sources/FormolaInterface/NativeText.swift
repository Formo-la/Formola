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
    /// Gets the keyboard once it shows.
    var takesKeyboard = false
    var onEdit: (_ composing: Bool) -> Void = { _ in }
    var onCommit: (DraftTrigger) -> Void = { _ in }
    var onEscape: () -> Void = {}
    /// Command-Return in this field only, for example Send in the reply composer.
    var onCommandReturn: (() -> Void)?

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> PlaceholderTextView {
        let view = PlaceholderTextView(usingTextLayoutManager: false)
        (view.delegate, view.coordinator) = (context.coordinator, context.coordinator)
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
        view.takesKeyboard = takesKeyboard
        apply(view)
        return view
    }

    func updateNSView(_ view: PlaceholderTextView, context: Context) {
        context.coordinator.parent = self
        if view.string != text { context.coordinator.replace(view, with: text) }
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
        // A row asks how wide its fields could be, without an end. Text can't be measured in that.
        let width = min(max(proposal.width ?? 480, 40), 10_000)
        let sample = nsView.string.isEmpty ? " " : nsView.string + (nsView.string.hasSuffix("\n") ? " " : "")
        let bounds = NSAttributedString(string: sample, attributes: [.font: font])
            .boundingRect(with: NSSize(width: width, height: .greatestFiniteMagnitude),
                          options: [.usesLineFragmentOrigin, .usesFontLeading])
        return CGSize(width: width, height: ceil(bounds.height) + 2)
    }

    @MainActor final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: NativeText
        /// Each field takes back only what was typed in it.
        let undo = UndoManager()
        private var composing = false
        private var replacing = false

        init(_ parent: NativeText) { self.parent = parent }

        func undoManager(for view: NSTextView) -> UndoManager? { undo }

        func textDidChange(_ notification: Notification) {
            guard let view = notification.object as? NSTextView else { return }
            take(view, composing: view.hasMarkedText())
            view.invalidateIntrinsicContentSize()
        }

        /// The text became another one by itself: it was sent, or someone chose a different one.
        /// What an input method was still putting together belongs to the text before.
        func replace(_ view: PlaceholderTextView, with text: String) {
            replacing = true
            defer { replacing = false }
            view.endComposing()
            composing = false
            view.string = text
            // The steps back lead through a text that isn't there any more.
            undo.removeAllActions()
            view.needsDisplay = true
        }

        /// What comes from elsewhere loses the characters that would keep it from being saved.
        func textView(_ view: NSTextView, shouldChangeTextIn range: NSRange, replacementString text: String?) -> Bool {
            guard let text, !replacing, !view.hasMarkedText() else { return true }
            let kept = pasted(text, oneLine: parent.singleLine)
            guard kept != text else { return true }
            view.insertText(kept, replacementRange: range)
            return false
        }

        /// The letters an input method is still putting together. AppKit tells its delegate
        /// only once they are done.
        func compose(_ view: NSTextView) {
            take(view, composing: view.hasMarkedText())
        }

        func textDidEndEditing(_ notification: Notification) {
            // What an input method was still putting together stands as it is now.
            if let view = notification.object as? NSTextView {
                if view.hasMarkedText() { view.unmarkText() }
                if composing { take(view, composing: false) }
            }
            parent.onCommit(.blur)
        }

        private func take(_ view: NSTextView, composing: Bool) {
            guard !replacing else { return }
            self.composing = composing
            parent.text = view.string
            parent.onEdit(composing)
        }

        func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            switch selector {
            case #selector(NSResponder.insertNewline(_:)) where parent.singleLine,
                 #selector(NSResponder.insertLineBreak(_:)) where parent.singleLine,
                 #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)) where parent.singleLine:
                parent.onCommit(.enter)
                return true
            // Tab leaves a field of one line, as anywhere on a Mac.
            case #selector(NSResponder.insertTab(_:)) where parent.singleLine:
                textView.window?.selectNextKeyView(textView)
                return true
            case #selector(NSResponder.insertBacktab(_:)) where parent.singleLine:
                textView.window?.selectPreviousKeyView(textView)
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
    /// SwiftUI lets go of it before this view leaves its window. The last letters still
    /// belong to the document then.
    var coordinator: NativeText.Coordinator?
    var placeholder = "" { didSet { if placeholder != oldValue { needsDisplay = true } } }
    var commandReturn: (() -> Void)?
    var takesKeyboard = false

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if let commandReturn, window?.firstResponder === self, event.keyCode == 36,
           event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command {
            commandReturn()
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    override func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        super.setMarkedText(string, selectedRange: selectedRange, replacementRange: replacementRange)
        coordinator?.compose(self)
    }

    /// What an input method is still putting together stands as it is now. Its own window with
    /// the choices for these letters has to hear of that.
    func endComposing() {
        guard hasMarkedText() else { return }
        unmarkText()
        inputContext?.discardMarkedText()
        coordinator?.compose(self)
    }

    /// The same wherever someone types. An input method composes in one field at a time. Once
    /// they are `leaving` the field, it gives up the keyboard as well.
    static func finishComposing(leaving: Bool = false) {
        for window in NSApp.windows {
            guard let field = window.firstResponder as? PlaceholderTextView, field.hasMarkedText() else { continue }
            if leaving { window.makeFirstResponder(nil) } else { field.endComposing() }
        }
    }

    /// What they type goes on behind the text that stands there. A field of AppKit's own would
    /// select all of it, and the next letter would take its place.
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard takesKeyboard, let window else { return }
        setSelectedRange(NSRange(location: string.utf16.count, length: 0))
        // The views around it aren't all there yet.
        Task { if self.window === window { window.makeFirstResponder(self) } }
    }

    /// Its tab or its window goes away. That ends the typing like leaving the field does.
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil, let window, window.firstResponder === self { window.makeFirstResponder(nil) }
        super.viewWillMove(toWindow: newWindow)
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

/// Does what a button or a key is for with the text as it stands. A click leaves the cursor in
/// its field, where an input method may still be putting letters together. The button is done
/// before the field changes. Otherwise VoiceOver hears that the press failed.
@MainActor func asItStands(_ work: @escaping @MainActor () async -> Void) {
    Task {
        PlaceholderTextView.finishComposing()
        await work()
    }
}

extension Look {
    /// AppKit fonts for the text views, matching the SwiftUI faces.
    func nsFont(_ size: CGFloat, _ weight: NSFont.Weight = .regular) -> NSFont {
        guard !systemFace else { return .systemFont(ofSize: size, weight: weight) }
        return Typeface.resolve(Faces.ui, size: size, weight: weight)
            ?? .systemFont(ofSize: size, weight: weight)
    }
}
