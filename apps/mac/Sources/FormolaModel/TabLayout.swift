import Foundation

/// How the view tabs share one line. A view's name shows whole or its tab waits in ⌄;
/// only a name longer than all the room the presets leave is shortened.
public enum TabLayout {
    public struct Tab: Equatable, Sendable {
        public let ref: ViewRef
        public let width: CGFloat
    }

    /// The tabs that show, in order, with their widths. The presets and `kept` always
    /// show, then the others while they fit. What is left over goes to the presets.
    public static func arrange(_ refs: [ViewRef], kept: Set<ViewRef>, room: CGFloat, needs: [ViewRef: CGFloat]) -> [Tab] {
        func need(_ ref: ViewRef) -> CGFloat { needs[ref] ?? 0 }
        let presets = refs.filter { $0.scope == .builtin }
        let staying = refs.filter { $0.scope != .builtin && kept.contains($0) }
        let free = max(0, room - presets.reduce(0) { $0 + need($1) })
        var widths: [ViewRef: CGFloat] = [:]
        for ref in staying { widths[ref] = min(need(ref), free / CGFloat(staying.count)) }
        var left = free - widths.values.reduce(0, +)
        for ref in refs where ref.scope != .builtin && widths[ref] == nil && need(ref) <= left {
            widths[ref] = need(ref)
            left -= need(ref)
        }
        // Equal presets when the room allows, otherwise each as wide as its name and an
        // equal part of the rest.
        let share = CGFloat(max(1, presets.count))
        let equal = (left + presets.reduce(0) { $0 + need($1) }) / share
        let even = presets.allSatisfy { need($0) <= equal }
        for ref in presets { widths[ref] = even ? equal : need(ref) + left / share }
        return refs.compactMap { ref in widths[ref].map { Tab(ref: ref, width: $0) } }
    }
}
