import Foundation
import FormolaProcess

/// Visible words from the language profile. Every surface reads them from here so a
/// state has one name.
public enum Words {
    public static func status(_ raw: String) -> String {
        switch IssueStatus(rawValue: raw) {
        case .backlog: "Backlog"
        case .todo: "Todo"
        case .progress: "In progress"
        case .review: "In review"
        case .done: "Done"
        case .canceled: "Canceled"
        case nil: "Unknown status"
        }
    }

    public static func priority(_ raw: String) -> String {
        switch Priority(rawValue: raw) {
        case .urgent: "Urgent"
        case .high: "High"
        case .medium: "Medium"
        case .low: "Low"
        case .some(.none): "No priority"
        case nil: "Unknown priority"
        }
    }

    /// The label colors the engine offers, in its order.
    public static let tones = ["neutral", "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"]
    public static func tone(_ token: String) -> String { token == "neutral" ? "No color" : token.capitalized }
    public static func labelColored(_ label: String, _ token: String) -> String {
        token == "neutral" ? "\(label) has no color" : "\(label) is \(token)"
    }
    public static let labelColorOwnerOnly = "Only the workspace owner can change label colors."

    public static let needsReview = "This issue needs review before it can change."
    public static let cycleDatesFixed = "Cycle dates can't change while issues are in cycles. Move them out first."

    /// "Cycle 14 · Dec 9 – 22", or across months "Dec 23 – Jan 5".
    public static func cycle(_ window: CycleWindow) -> String {
        "Cycle \(window.cycle) · " + dateRange(window.start, window.end)
    }

    public static func dateRange(_ start: String, _ end: String) -> String {
        let first = shortDate(start)
        let last = shortDate(end)
        if start.prefix(7) == end.prefix(7), let day = Int(end.suffix(2)) { return "\(first) – \(day)" }
        return "\(first) – \(last)"
    }

    public static let savedHere = "Saved on this Mac"
    public static let saving = "Saving"
    public static let unsaved = "Unsaved changes"
    public static let emptyWorkspace = "No issues yet. Write down the first thing that needs doing."
    public static let noMatches = "No matching issues"
    public static let breathe = "Nothing here. Breathe."
    public static let blankTitle = "Enter a title. Your draft is open."
    public static let refusedText = "Formola can't save this text. It may be too long."
    static let refusedTitle = "A title can't hold line breaks, tabs or characters nobody can see. Remove them to save it."
    static let refusedCharacters = "Formola can't save this text. It holds characters nobody can see, such as from a terminal."
    static let refusedKept = "Formola can't use this text as it is. It may be too long. Copy it, then throw it away here."
    /// All that is typed on one issue waits in one place, which has its limit.
    static let crowded = "Formola can't keep this, because your reply is too long. Shorten the reply first."
    public static let commentChanged = "This comment changed while you were editing."
    static let refusedValue = "Formola couldn't accept that value."
    public static let readOnly = "Read-only. Changes are unavailable here."
    public static let stale = "This issue changed while you were editing."
    public static let inTrash = "This issue is in Trash."
    static let sendInTrash = "This issue is in Trash. Restore it, then send your comment."
    public static let discussionUnread = "Formola couldn't read the discussion."
    public static let lostReply = "Could not confirm the save."
    public static let rolledBack = "Could not save this issue. Your draft is open."
    public static let createdOutside = "Created outside this filter."
    public static let selectOne = "Select one issue"
    public static let gone = "That issue isn't here anymore."

    /// A sentence for a failed request. The engine's code decides the meaning.
    public static func failure(_ error: Error) -> String {
        switch error {
        case let failure as Failure:
            switch failure.kind {
            case .stale: return stale
            case .denied: return "You don't have permission to do that here."
            case .readOnly: return readOnly
            case .busy: return "Formola is busy with another change. Try again in a moment."
            case .timeout, .cancelled:
                return failure.outcome == "unknown" ? lostReply : "That took too long. Nothing changed. Try again."
            case .absent: return gone
            case .conflict: return needsReview
            case .limit: return "That's more than Formola can do at once."
            case .storage: return "Storage is full. Copy your draft before closing."
            case .keyExhausted: return "No issue keys are available. Your draft is open."
            case .unsupported, .incompatible: return "This version of Formola can't do that with this workspace."
            case .unavailable: return "Formola's helper stopped. Reopen the workspace to continue."
            case .invalid: return refusedValue
            case .internal, .opReused, .cursorReset: return failure.outcome == "unknown" ? lostReply : "Something went wrong. Nothing changed."
            }
        case let failure as SyncFailure:
            return SyncWords.failure(failure)
        case is Journal.WriteError:
            return "Formola couldn't record the change safely. Nothing changed."
        case ProcessFailure.unknown:
            return lostReply
        case ProcessFailure.untrusted:
            return "Formola can't verify its helper, so it won't open your workspaces."
        case ProcessFailure.incompatible:
            return "This version of Formola can't do that with this workspace."
        case ProcessFailure.unavailable:
            return "Formola's helper stopped. Reopen the workspace to continue."
        default:
            return "Something went wrong. Nothing changed."
        }
    }

    /// The same for something that was only read. Nothing was to be saved.
    static func unread(_ error: Error) -> String {
        if case ProcessFailure.unknown = error { return failure(ProcessFailure.unavailable) }
        if let reason = error as? Failure, reason.outcome == "unknown" { return failure(ProcessFailure.unavailable) }
        return failure(error)
    }

    /// One history event in words. History records which fields changed, not their
    /// values or times.
    public static func change(_ changed: [String]) -> String {
        if isCreation(changed) { return "created the issue" }
        if Set(changed) == ["life"] { return "updated it" }
        return changedFields(changed).map { "changed " + $0 } ?? "changed the issue"
    }

    /// A run of changes by one person: every field once, in the order first changed.
    public static func changes(_ events: [HistoryEvent]) -> String {
        guard events.count > 1 else { return events.first.map { change($0.changed) } ?? "" }
        var seen: [String] = []
        for field in events.flatMap(\.changed) where !seen.contains(field) { seen.append(field) }
        return changedFields(seen).map { "changed " + $0 } ?? "changed the issue"
    }

    static func isCreation(_ changed: [String]) -> Bool {
        let fields = Set(changed)
        return fields.contains("title") && fields.contains("life") && fields.count >= 5
    }

    private static func changedFields(_ changed: [String]) -> String? {
        let names: [String: String] = ["status": "the status", "priority": "the priority", "title": "the title",
                                       "body": "the description", "assignee": "the assignee", "due": "the due date",
                                       "labels": "the labels", "cycle": "the cycle", "placement": "the sub-issues"]
        let words = changed.compactMap { names[$0] }
        guard !words.isEmpty else { return nil }
        return words.count == 1 ? words[0] : words.dropLast().joined(separator: ", ") + " and " + words.last!
    }

    /// What the Start work sheet promises, matching what will actually change.
    public static func startWork(_ key: String, _ change: WorkspaceModel.StartWork) -> String {
        switch change {
        case .moveAndAssign: "Moves \(key) to In progress and assigns it to you."
        case .move: "Moves \(key) to In progress. It's already assigned to you."
        case .assign: "Assigns \(key) to you. It's already in progress."
        case .nothing: "\(key) is already in progress and assigned to you."
        }
    }

    /// "1 sub-issue, none done" for a plan row with its own plan.
    public static func childPlan(_ progress: Progress) -> String {
        let issues = progress.total == 1 ? "1 sub-issue" : "\(progress.total) sub-issues"
        let done = progress.done == 0 ? "none done" : progress.done == progress.total ? "all done" : "\(progress.done) done"
        return "\(issues), \(done)"
    }

    /// "Dec 18" in the person's calendar for an ISO civil date.
    public static func shortDate(_ iso: String) -> String {
        guard let date = civil(iso) else { return iso }
        return date.formatted(.dateTime.month(.abbreviated).day())
    }

    /// Relative help for a due date, shown only when late, today or within seven days.
    public static func dueHint(_ iso: String, today: Date = Date()) -> String? {
        guard let date = civil(iso) else { return nil }
        let calendar = Calendar.current
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: today), to: date).day ?? 0
        switch days {
        case ..<0: return "Late"
        case 0: return "Today"
        case 1: return "Tomorrow"
        case 2...7: return "In \(days) days"
        default: return nil
        }
    }

    public static func civil(_ iso: String) -> Date? {
        let parts = iso.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 3 else { return nil }
        return Calendar.current.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2]))
    }

    public static func iso(_ date: Date) -> String {
        let c = Calendar.current.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }
}
