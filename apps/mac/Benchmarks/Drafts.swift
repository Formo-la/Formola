// Compile with the host sources to use the internal Linux test launcher only.
// Each run owns a disposable home. Only pass a store_perf synthetic copy.
import Foundation

@main
enum Drafts {
    static func main() throws {
        let root = FileManager.default.temporaryDirectory.resolvingSymlinksInPath()
            .appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false,
                                              attributes: [.posixPermissions: 0o700])
        defer { try? FileManager.default.removeItem(at: root) }
        let app = Installation(executable: URL(fileURLWithPath: CommandLine.arguments[1]), home: root)
        let record = try CommandLine.arguments.count == 3
            ? app.openCopy(.backup, from: URL(fileURLWithPath: CommandLine.arguments[2]))
            : app.create(name: "Synthetic")
        let session = try app.connect(workspace: record.workspace, expectedIncarnation: record.incarnation)
        defer { session.close() }
        let issue = UUID().uuidString.lowercased()
        let initial = try session.request("issue.create", ["op": .string(UUID().uuidString.lowercased()),
            "incarnation": .string(record.incarnation), "issue": .string(issue),
            "fields": .object(["title": .string("Initial")])], as: Receipt.self)
        var generation: String?
        var (revision, title) = (initial.revision, "Initial")
        func us() -> UInt64 { DispatchTime.now().uptimeNanoseconds / 1000 }
        print("input_us,commit_us,preview_us,read_us")
        for i in 0..<210 {
            let text = "Synthetic edit \(i)"
            let a = us()
            let first = try session.draft(issue: issue, .input(generation: generation, over: DraftSeen(title),
                field: .title, text: text, composing: false, editedAt: UInt64(i * 2 + 1)))
            let b = us()
            guard let next = first.generation else { throw ProcessFailure.invalid }
            let result = try session.commitDraft(issue: issue, generation: next, field: .title,
                                                 trigger: .enter, now: UInt64(i * 2 + 2))
            let c = us()
            guard let row = result.draft, row.settled, row.title == text, row.base != revision,
                  row.pending == nil, result.generation != next else { throw ProcessFailure.invalid }
            generation = result.generation
            (revision, title) = (row.base, text)
            let head = try session.status().head
            let d = us()
            let preview = try session.copyPreview(issue: issue, expected: revision, viewSequence: head)
            let e = us()
            let stored = try session.draft(issue: issue)
            let f = us()
            guard preview.text.contains(text), stored.generation == generation, stored.draft?.base == revision
            else { throw ProcessFailure.invalid }
            if i >= 10 { print("\(b-a),\(c-b),\(e-d),\(f-e)") }
        }
        session.close()
        let reopened = try app.connect(workspace: record.workspace, expectedIncarnation: record.incarnation)
        defer { reopened.close() }
        let recovered = try reopened.reconcileDraft(issue: issue)
        let actual = try reopened.request("issue.get", ["issue": .string(issue)], as: Value.self)
        guard actual["title"] == .string("Synthetic edit 209"), actual["revision"] == .string(revision),
              recovered.generation == generation, recovered.draft?.settled == true
        else { throw ProcessFailure.invalid }
    }
}
