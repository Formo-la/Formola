import Foundation

/// How the view tabs share one line. A view's name shows whole or its tab waits in ⌄;
/// only a name longer than all the room beside All is shortened.
public enum TabLayout {
    public struct Tab: Equatable, Sendable {
        public let ref: ViewRef
        public let width: CGFloat
    }

    /// The tabs that show, in order, with their widths. All and `kept` always show, then
    /// the others while they fit. Together they fill the line.
    public static func arrange(_ refs: [ViewRef], kept: Set<ViewRef>, room: CGFloat, needs: [ViewRef: CGFloat]) -> [Tab] {
        func need(_ ref: ViewRef) -> CGFloat { needs[ref] ?? 0 }
        let all = ViewRef.builtin(.all)
        let staying = refs.filter { $0 != all && kept.contains($0) }
        var left = room - (refs.contains(all) ? need(all) : 0)
        var widths: [ViewRef: CGFloat] = refs.contains(all) ? [all: need(all)] : [:]
        let most = max(0, left) / CGFloat(max(1, staying.count))
        for ref in staying {
            widths[ref] = min(need(ref), most)
            left -= min(need(ref), most)
        }
        for ref in refs where widths[ref] == nil && need(ref) <= left {
            widths[ref] = need(ref)
            left -= need(ref)
        }
        // Equal tabs when every name fits one, otherwise each as wide as its name and an
        // equal part of what is left.
        let count = CGFloat(max(1, widths.count))
        let equal = room / count
        let even = widths.keys.allSatisfy { need($0) <= equal }
        return refs.compactMap { ref in
            widths[ref].map { Tab(ref: ref, width: even ? equal : $0 + max(0, left) / count) }
        }
    }
}
