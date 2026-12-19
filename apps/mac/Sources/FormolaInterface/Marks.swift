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

/// Status is the app icon's squircle filling from the bottom as work moves.
struct StatusMark: View {
    let status: IssueStatus?
    var size: CGFloat = 14

    var body: some View {
        Canvas { context, canvas in
            let s = canvas.width / 16
            let color = Palette.status(status)
            let box = Path(roundedRect: CGRect(x: 2.6 * s, y: 2.6 * s, width: 10.8 * s, height: 10.8 * s),
                           cornerRadius: 3.4 * s, style: .continuous)
            switch status {
            case .done:
                let fill = Path(roundedRect: CGRect(x: 2 * s, y: 2 * s, width: 12 * s, height: 12 * s),
                                cornerRadius: 4 * s, style: .continuous)
                context.fill(fill, with: .color(color))
                var check = Path()
                check.move(to: CGPoint(x: 5.4 * s, y: 8.1 * s))
                check.addLine(to: CGPoint(x: 7.2 * s, y: 9.9 * s))
                check.addLine(to: CGPoint(x: 10.7 * s, y: 6.1 * s))
                context.stroke(check, with: .color(Palette.panel),
                               style: StrokeStyle(lineWidth: 1.6 * s, lineCap: .round, lineJoin: .round))
            case .backlog:
                context.stroke(box, with: .color(color), style: StrokeStyle(lineWidth: 1.2 * s, dash: [2.2 * s, 2.2 * s]))
            case .canceled, nil:
                context.stroke(box, with: .color(color), lineWidth: 1.2 * s)
                var cross = Path()
                cross.move(to: CGPoint(x: 5.75 * s, y: 5.75 * s))
                cross.addLine(to: CGPoint(x: 10.25 * s, y: 10.25 * s))
                cross.move(to: CGPoint(x: 10.25 * s, y: 5.75 * s))
                cross.addLine(to: CGPoint(x: 5.75 * s, y: 10.25 * s))
                context.stroke(cross, with: .color(color), style: StrokeStyle(lineWidth: 1.3 * s, lineCap: .round))
            case .todo, .progress, .review:
                context.stroke(box, with: .color(color), lineWidth: 1.2 * s)
                let level: CGFloat = status == .progress ? 8 : status == .review ? 5 : 16
                guard level < 16 else { return }
                var inner = context
                inner.clip(to: Path(CGRect(x: 0, y: level * s, width: canvas.width, height: canvas.height)))
                inner.fill(Path(roundedRect: CGRect(x: 2 * s, y: 2 * s, width: 12 * s, height: 12 * s),
                                cornerRadius: 4 * s, style: .continuous), with: .color(color))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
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
                    context.fill(Path(roundedRect: rect, cornerRadius: s), with: .color(i < lit ? Color(hex: 0xd4d4d4) : Color(hex: 0x3a3a3a)))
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

/// Initials in a small circle. The full name is the accessible label.
struct Avatar: View {
    let person: Person?
    var size: CGFloat = 20

    var body: some View {
        Text(person?.initials ?? "")
            .font(.system(size: size * 0.42, weight: .semibold))
            .foregroundStyle(Palette.ink2)
            .frame(width: size, height: size)
            .background(Circle().fill(Palette.raised))
            .overlay(Circle().strokeBorder(Palette.line3, lineWidth: 1))
            .accessibilityLabel(person.map { "Assigned to \($0.name)" } ?? "Unassigned")
            .opacity(person == nil ? 0 : 1)
    }
}

/// A key cap such as ⌘ or ↵, in the mono face.
struct KeyCap: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text)
            .font(look.mono(10.5))
            .foregroundStyle(Palette.ink2)
            .padding(.horizontal, 5)
            .frame(minWidth: 18, minHeight: 18)
            .background(RoundedRectangle(cornerRadius: 5).fill(Palette.raised))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(Palette.edge, lineWidth: 1))
            .accessibilityHidden(true)
    }
}
