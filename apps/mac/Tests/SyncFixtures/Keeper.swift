import Foundation
@testable import FormolaProcess

/// The real helper, except for what it answers about text that lost its issue. An owner's
/// device deletes one for good after thirty days, and no test waits for that.
struct Keeper {
    /// Use this in place of the helper.
    let helper: String
    private let file: URL

    init(_ real: String, in folder: URL) throws {
        // Formola starts its helper without a PATH.
        guard let python = (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":")
            .map({ "\($0)/python3" }).first(where: FileManager.default.isExecutableFile) else { throw CustodyFailure.unavailable }
        file = folder.appendingPathComponent("kept.json")
        let script = folder.appendingPathComponent("keeper")
        helper = script.path
        try keep([])
        try Data(#"""
        #!\#(python) -I
        import json, os, subprocess, sys, threading
        real, file = \#(Self.quoted(real)), \#(Self.quoted(file.path))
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
}
