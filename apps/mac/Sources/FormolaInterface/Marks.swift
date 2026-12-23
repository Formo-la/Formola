import AppKit
import FormolaModel
import SwiftUI

/// The thin ƒ used inside the interface. Drawn from the approved mark, never a glyph.
struct FMark: View {
    var size: CGFloat = 16
    var color: Color = Palette.ink
    var weight: CGFloat = 1.1

    var body: some View {
        Canvas { context, canvas in
            let s = canvas.width / 16
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: (x - 3) * s, y: (y - 3) * s) }
            var path = Path()
            path.move(to: p(16.6, 5.1))
            path.addCurve(to: p(14.4, 4.4), control1: p(16.1, 4.5), control2: p(15.3, 4.2))
            path.addCurve(to: p(12.1, 7.1), control1: p(13.1, 4.7), control2: p(12.4, 5.7))
            path.addLine(to: p(9.8, 16.2))
            path.addCurve(to: p(7.7, 18.4), control1: p(9.5, 17.5), control2: p(8.8, 18.3))
            path.addCurve(to: p(5.7, 17.6), control1: p(6.8, 18.5), control2: p(6.1, 18.2))
            path.move(to: p(8.4, 9.5))
            path.addLine(to: p(14.2, 9.5))
            context.stroke(path, with: .color(color),
                           style: StrokeStyle(lineWidth: weight * s, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Status is the app icon's squircle filling from the bottom as work moves. A change
/// fills or drains (the status token); reduced motion shows the new mark at once.
struct StatusMark: View {
    let status: IssueStatus?
    var size: CGFloat = 14
    @Environment(\.look) private var look

    var body: some View {
        let s = size / 16
        let color = Palette.status(status)
        ZStack {
            RoundedRectangle(cornerRadius: 3.4 * s, style: .continuous)
                .stroke(color, style: StrokeStyle(lineWidth: 1.2 * s, dash: status == .backlog ? [2.2 * s, 2.2 * s] : []))
                .frame(width: 10.8 * s, height: 10.8 * s)
            RoundedRectangle(cornerRadius: 4 * s, style: .continuous)
                .fill(color)
                .frame(width: 12 * s, height: 12 * s)
                .mask(FillLevel(level: Self.level(status)))
            StatusCheck()
                .trim(from: 0, to: status == .done ? 1 : 0)
                .stroke(Palette.panel, style: StrokeStyle(lineWidth: 1.6 * s, lineCap: .round, lineJoin: .round))
                .opacity(status == .done ? 1 : 0)
            StatusCross()
                .trim(from: 0, to: status == .canceled || status == nil ? 1 : 0)
                .stroke(color, style: StrokeStyle(lineWidth: 1.3 * s, lineCap: .round))
                .opacity(status == .canceled || status == nil ? 1 : 0)
        }
        .frame(width: size, height: size)
        .animation(look.move(MoveMs.control), value: status)
        .accessibilityHidden(true)
    }

    /// How full the squircle is: half in progress, three quarters in review, full when done.
    static func level(_ status: IssueStatus?) -> CGFloat {
        switch status {
        case .progress: 0.5
        case .review: 0.75
        case .done: 1
        default: 0
        }
    }
}

/// The filled part of a status mark, from the bottom up.
private struct FillLevel: Shape {
    var level: CGFloat
    var animatableData: CGFloat {
        get { level }
        set { level = newValue }
    }

    func path(in rect: CGRect) -> Path {
        Path(CGRect(x: rect.minX, y: rect.maxY - rect.height * level, width: rect.width, height: rect.height * level))
    }
}

/// The Done check on the 16-unit grid.
private struct StatusCheck: Shape {
    func path(in rect: CGRect) -> Path {
        let s = rect.width / 16
        var path = Path()
        path.move(to: CGPoint(x: 5.4 * s, y: 8.1 * s))
        path.addLine(to: CGPoint(x: 7.2 * s, y: 9.9 * s))
        path.addLine(to: CGPoint(x: 10.7 * s, y: 6.1 * s))
        return path
    }
}

/// The Canceled cross on the 16-unit grid.
private struct StatusCross: Shape {
    func path(in rect: CGRect) -> Path {
        let s = rect.width / 16
        var path = Path()
        path.move(to: CGPoint(x: 5.75 * s, y: 5.75 * s))
        path.addLine(to: CGPoint(x: 10.25 * s, y: 10.25 * s))
        path.move(to: CGPoint(x: 10.25 * s, y: 5.75 * s))
        path.addLine(to: CGPoint(x: 5.75 * s, y: 10.25 * s))
        return path
    }
}

/// Bars for Low to High, a red square with ! for Urgent, nothing for none.
struct PriorityMark: View {
    let priority: Priority?
    var size: CGFloat = 14
    var showNone = false

    var body: some View {
        Canvas { context, canvas in
            let s = canvas.width / 16
            switch priority {
            case .urgent:
                context.fill(Path(roundedRect: CGRect(x: 1.5 * s, y: 1.5 * s, width: 13 * s, height: 13 * s),
                                  cornerRadius: 3.5 * s, style: .continuous), with: .color(Palette.signal))
                var bang = Path()
                bang.move(to: CGPoint(x: 8 * s, y: 4.5 * s))
                bang.addLine(to: CGPoint(x: 8 * s, y: 8.75 * s))
                context.stroke(bang, with: .color(Palette.panel), style: StrokeStyle(lineWidth: 1.8 * s, lineCap: .round))
                context.fill(Path(ellipseIn: CGRect(x: 6.95 * s, y: 10.2 * s, width: 2.1 * s, height: 2.1 * s)),
                             with: .color(Palette.panel))
            case .high, .medium, .low:
                let lit = priority == .high ? 3 : priority == .medium ? 2 : 1
                for i in 0..<3 {
                    let rect = CGRect(x: (2 + CGFloat(i) * 4.5) * s, y: (10 - CGFloat(i) * 3) * s,
                                      width: 3 * s, height: (4.5 + CGFloat(i) * 3) * s)
                    context.fill(Path(roundedRect: rect, cornerRadius: s), with: .color(i < lit ? Palette.priorityOn : Palette.priorityOff))
                }
            case .some(.none), nil:
                guard showNone else { return }
                for x in [2.25, 6.75, 11.25] as [CGFloat] {
                    context.fill(Path(roundedRect: CGRect(x: x * s, y: 7.25 * s, width: 2.5 * s, height: 1.5 * s),
                                      cornerRadius: 0.75 * s), with: .color(Palette.ink3))
                }
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// The agent tool's head. SF Symbols has no equivalent.
struct AgentIcon: View {
    var size: CGFloat = 16
    var color: Color = Palette.ink2

    var body: some View {
        Canvas { context, canvas in
            let s = canvas.width / 16
            let style = StrokeStyle(lineWidth: 1.5 * s, lineCap: .round, lineJoin: .round)
            context.stroke(Path(roundedRect: CGRect(x: 2.75 * s, y: 5.25 * s, width: 10.5 * s, height: 8 * s),
                                cornerRadius: 2.5 * s), with: .color(color), style: style)
            var antenna = Path()
            antenna.move(to: CGPoint(x: 8 * s, y: 2.5 * s))
            antenna.addLine(to: CGPoint(x: 8 * s, y: 5.25 * s))
            context.stroke(antenna, with: .color(color), style: style)
            for x in [6.0, 10.0] as [CGFloat] {
                context.fill(Path(ellipseIn: CGRect(x: (x - 0.95) * s, y: 8.3 * s, width: 1.9 * s, height: 1.9 * s)),
                             with: .color(color))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Initials in a small circle, in the color that person chose for themselves. Until you
/// choose one, yours is a bright disc, so issues assigned to you stand out at a glance.
/// The full name is the accessible label.
struct Avatar: View {
    let person: Person?
    var size: CGFloat = 20
    /// Beside an issue it says who has it. Elsewhere it only says who it is.
    var assigned = true

    private var label: String {
        guard let person else { return assigned ? "Unassigned" : "" }
        guard assigned else { return person.me ? "\(person.name), you" : person.name }
        return person.me ? "Assigned to you" : "Assigned to \(person.name)"
    }

    /// The color they chose. Without one, this person's own is the bright one.
    private var fill: Color {
        if let color = person?.color { return Palette.label(color) }
        return person?.me == true ? Palette.ink : Palette.raised
    }

    var body: some View {
        let plain = person?.color == nil && person?.me != true
        Text(person?.initials ?? "")
            .font(.system(size: size * 0.42, weight: .semibold))
            .foregroundStyle(plain ? Palette.ink2 : Palette.floor)
            .frame(width: size, height: size)
            .background(Circle().fill(fill))
            .overlay(Circle().strokeBorder(plain ? Palette.line3 : Color.clear, lineWidth: 1))
            .help(person == nil ? "" : label)
            .accessibilityLabel(label)
            .opacity(person == nil ? 0 : 1)
    }
}

/// A key cap such as ⌘ or ↵, in the mono face.
struct KeyCap: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text)
            .font(look.mono(TypeSize.key))
            .foregroundStyle(Palette.ink2)
            .padding(.horizontal, 5)
            .frame(minWidth: 18, minHeight: 18)
            .background(RoundedRectangle(cornerRadius: 5).fill(Palette.raised))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(Palette.edge, lineWidth: 1))
            .accessibilityHidden(true)
    }
}

/// A label's color, as a dot. A label is never a status signal: its name always shows too.
struct LabelDot: View {
    let tone: String
    var size: CGFloat = 7

    var body: some View {
        Circle().fill(Palette.label(tone)).frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// The first label with its color, and how many more there are.
struct LabelTag: View {
    let labels: [String]
    let workspace: WorkspaceModel
    @Environment(\.look) private var look

    var body: some View {
        if let first = labels.first {
            HStack(spacing: Gap.tight) {
                LabelDot(tone: workspace.tone(of: first), size: 6)
                Text(labels.count > 1 ? "\(first) +\(labels.count - 1)" : first)
                    .font(look.ui(TypeSize.caption)).foregroundStyle(Palette.ink3).lineLimit(1)
            }
            .help(labels.joined(separator: ", "))
            .accessibilityElement(children: .combine)
            .accessibilityLabel(labels.count == 1 ? "Label \(first)" : "Labels \(labels.joined(separator: ", "))")
        }
    }
}

/// The engine's label colors as a menu. Changing one changes it for everyone in the
/// workspace; only the owner device may, and otherwise the menu says so.
struct LabelColorMenu: View {
    let workspace: WorkspaceModel
    let label: String
    /// Draws as the label's dot, for a row of labels; otherwise as menu items.
    var compact = false

    var body: some View {
        if compact {
            Menu { items } label: { LabelDot(tone: workspace.tone(of: label), size: 9).frame(width: 16, height: 16) }
                .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                .help("Color of \(label)")
                .accessibilityLabel("Color of \(label), \(Words.tone(workspace.tone(of: label)))")
        } else {
            Menu("Color") { items }
        }
    }

    @ViewBuilder private var items: some View {
        let owner = workspace.settings?.owner == true
        ForEach(Words.tones, id: \.self) { tone in
            Button { Task { await workspace.setTone(tone, for: label) } } label: {
                Label { Text(Words.tone(tone)) } icon: { Image(nsImage: LabelSwatch.image(tone)) }
            }
            .disabled(!owner)
        }
        if !owner { Text(Words.labelColorOwnerOnly) }
    }
}

/// Menus draw images, not views: a dot rendered once per color for menu items.
@MainActor
enum LabelSwatch {
    private static var cache: [String: NSImage] = [:]

    static func image(_ tone: String) -> NSImage {
        if let cached = cache[tone] { return cached }
        let renderer = ImageRenderer(content: LabelDot(tone: tone, size: 10).padding(1))
        renderer.scale = NSScreen.main?.backingScaleFactor ?? 2
        let image = renderer.nsImage ?? NSImage()
        cache[tone] = image
        return image
    }
}
