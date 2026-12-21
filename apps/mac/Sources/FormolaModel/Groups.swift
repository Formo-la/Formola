/// Presentation of one ordered engine result for both list and board.
/// The engine has already applied the predicate, hidden buckets and order.
public extension WorkspaceModel {
    /// One group of rows in the engine's order: a status, a priority or, ungrouped, all
    /// of them. The count is the engine's total for the whole selection, or nil while pending.
    struct Group: Identifiable {
        public enum Kind: Equatable { case status, priority, flat }
        public let kind: Kind
        /// The bucket's engine name: a status, a priority or "all".
        public let bucket: String
        public let count: Int?
        public let rows: [IssueRow]

        public var status: IssueStatus? { kind == .status ? IssueStatus(rawValue: bucket) : nil }
        public var priority: Priority? { kind == .priority ? Priority(rawValue: bucket) : nil }
        public var byPriority: Bool { kind == .priority }
        public var closed: Bool { status?.isOpen == false }
        public var id: String { "\(kind)/\(bucket)" }
        public var title: String {
            switch kind {
            case .status: status.map { Words.status($0.rawValue) } ?? "Unknown status"
            case .priority: Words.priority(bucket)
            case .flat: "Issues"
            }
        }
    }

    var groups: [Group] { groups(includingEmptyColumns: false) }
    var boardColumns: [Group] { groups(includingEmptyColumns: true) }

    private func groups(includingEmptyColumns board: Bool) -> [Group] {
        let definition = views.current
        let grouping = definition?.grouping ?? .status
        guard grouping != .none else {
            return rows.isEmpty ? [] : [Group(kind: .flat, bucket: "all", count: counts?.total, rows: rows)]
        }
        let priority = grouping == .priority
        let kind: Group.Kind = priority ? .priority : .status
        let totals = priority ? counts?.byPriority : counts?.byStatus
        var ordered: [String] = []
        var buckets: [String: [IssueRow]] = [:]
        for row in rows {
            let key = priority ? row.priority : row.status
            if buckets[key] == nil { ordered.append(key) }
            buckets[key, default: []].append(row)
        }
        // A board keeps drop targets for empty columns. Preset lists
        // keep headings with matches on later pages.
        if board || !views.executesQuery {
            let keys = priority ? Priority.allCases.map(\.rawValue) : IssueStatus.listOrder.map(\.rawValue)
            let hidden = definition?.hidden ?? []
            let openOnly = definition?.hidesClosed == true
            let unknown = ordered.filter { !keys.contains($0) }
            ordered = keys.filter { key in
                if board {
                    return !hidden.contains(key) && !(openOnly && IssueStatus(rawValue: key)?.isOpen == false)
                }
                return buckets[key] != nil || (totals?[key] ?? 0) > 0
            } + unknown
        }
        return ordered.map { Group(kind: kind, bucket: $0, count: totals?[$0], rows: buckets[$0] ?? []) }
    }
}
