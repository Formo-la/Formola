import Foundation
@testable import FormolaProcess

/// The real helper, except for what it answers about issues that were deleted for good and
/// the text they left. That takes thirty days, and no test waits for them.
struct Keeper {
    /// Use this in place of the helper.
    let helper: String
    private let file, lost: URL

    init(_ real: String, in folder: URL) throws {
        // Formola starts its helper without a PATH.
        guard let python = (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":")
            .map({ "\($0)/python3" }).first(where: FileManager.default.isExecutableFile) else { throw CustodyFailure.unavailable }
        file = folder.appendingPathComponent("kept.json")
        lost = folder.appendingPathComponent("lost.json")
        let script = folder.appendingPathComponent("keeper")
        helper = script.path
        try keep([])
        try lose([])
        try Data(#"""
        #!\#(python) -I
        import json, os, subprocess, sys, threading
        real, file, lost = \#(Self.quoted(real)), \#(Self.quoted(file.path)), \#(Self.quoted(lost.path))
        if sys.argv[1:2] != ["serve"]:
            os.execv(real, [real, *sys.argv[1:]])
        child = subprocess.Popen([real, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        lock = threading.Lock()
        def tell(line):
            with lock:
                sys.stdout.buffer.write(line)
                sys.stdout.buffer.flush()
        def back():
            for line in child.stdout:
                tell(line)
        threading.Thread(target=back, daemon=True).start()
        for line in sys.stdin.buffer:
            ask = json.loads(line)
            if ask.get("method") == "issue.get" and ask["params"].get("issue") in json.load(open(lost)):
                error = {"code": "absent", "outcome": "unchanged", "retryable": False, "recovery": "reread"}
                tell(json.dumps({"v": 2, "id": ask["id"], "error": error}).encode() + b"\n")
                continue
            if ask.get("action") != "kept":
                child.stdin.write(line)
                child.stdin.flush()
                continue
            rows = json.load(open(file))
            if "discard" in ask["input"]:
                rows = [row for row in rows if row["issue"] != ask["input"]["discard"]]
                json.dump(rows, open(file, "w"))
            start = ask["input"].get("from", 0)
            # Two at a time, as when they fill a frame.
            end = min(start + 2, len(rows))
            page = {"items": rows[start:end], "next": end if end < len(rows) else None}
            tell(json.dumps({"v": 2, "id": ask["id"], "result": page}).encode() + b"\n")
        child.stdin.close()
        child.wait()
        """#.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
    }

    private static func quoted(_ text: String) -> String { "\"\(text)\"" }

    /// What waits on this Mac from now on.
    func keep(_ rows: [[String: Value]]) throws { try JSONEncoder().encode(rows).write(to: file) }
    /// Issues nobody can open any more.
    func lose(_ issues: [String]) throws { try JSONEncoder().encode(issues).write(to: lost) }
}
