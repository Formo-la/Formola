import Foundation
@testable import FormolaProcess

/// The real helper, except for what it answers about issues that were deleted for good and
/// the text they left. That takes thirty days, and no test waits for them. It can also fail
/// at one command, as it does once in a while.
struct Keeper {
    /// What becomes of a command.
    enum Fate {
        /// The helper says why it didn't do it.
        case refused(String)
        /// It stops before it hears of the command, or before it can answer.
        case stopped, unanswered
    }

    /// Use this in place of the helper.
    let helper: String
    private let file, lost, fate: URL

    init(_ real: String, in folder: URL) throws {
        // Formola starts its helper without a PATH.
        guard let python = (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":")
            .map({ "\($0)/python3" }).first(where: FileManager.default.isExecutableFile) else { throw CustodyFailure.unavailable }
        file = folder.appendingPathComponent("kept.json")
        lost = folder.appendingPathComponent("lost.json")
        fate = folder.appendingPathComponent("fate.json")
        let script = folder.appendingPathComponent("keeper")
        helper = script.path
        try keep([])
        try lose([])
        try next("", .stopped)
        try Data(#"""
        #!\#(python) -I
        import json, os, subprocess, sys, threading
        real, file, lost, fate = \#(Self.quoted(real)), \#(Self.quoted(file.path)), \#(Self.quoted(lost.path)), \#(Self.quoted(fate.path))
        if sys.argv[1:2] != ["serve"]:
            os.execv(real, [real, *sys.argv[1:]])
        child = subprocess.Popen([real, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        def write(path, value):
            # Whoever reads it meanwhile finds all of the earlier one.
            new = f"{path}.{os.getpid()}"
            with open(new, "w") as out:
                json.dump(value, out)
            os.replace(new, path)
        lock = threading.Lock()
        def tell(line):
            with lock:
                sys.stdout.buffer.write(line)
                sys.stdout.buffer.flush()
        def stop():
            child.stdin.close()
            child.wait()
            os._exit(1)
        dying = threading.Event()
        def back():
            for line in child.stdout:
                if dying.is_set():
                    stop()
                tell(line)
        threading.Thread(target=back, daemon=True).start()
        used = {}
        def claim(name, times):
            # The test can give the next instruction at any moment, so nothing here writes to it.
            for n in range(used.get(name, 0), times):
                used[name] = n + 1
                try:
                    os.close(os.open(f"{fate}.{name}.{n}", os.O_CREAT | os.O_EXCL))
                    return True
                except FileExistsError:
                    pass
            return False
        recovery = {"absent": "reread", "stale": "reread", "busy": "backoff", "storage": "recover"}
        def refuse(ask, code):
            error = {"code": code, "outcome": "unchanged", "retryable": code == "busy", "recovery": recovery[code]}
            tell(json.dumps({"v": 2, "id": ask["id"], "error": error}).encode() + b"\n")
        for line in sys.stdin.buffer:
            ask = json.loads(line)
            if ask.get("method") == "issue.get" and ask["params"].get("issue") in json.load(open(lost)):
                refuse(ask, "absent")
                continue
            name, command, becomes, times = json.load(open(fate))
            if command in (ask.get("method"), ask.get("action"), ask.get("input", {}).get("action")) and claim(name, int(times)):
                if becomes == "stopped":
                    stop()
                if becomes != "unanswered":
                    refuse(ask, becomes)
                    continue
                dying.set()
            if ask.get("action") != "kept":
                child.stdin.write(line)
                child.stdin.flush()
                continue
            rows = json.load(open(file))
            if "discard" in ask["input"]:
                rows = [row for row in rows if row["issue"] != ask["input"]["discard"]]
                write(file, rows)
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
    func keep(_ rows: [[String: Value]]) throws { try JSONEncoder().encode(rows).write(to: file, options: .atomic) }
    /// Issues nobody can open any more.
    func lose(_ issues: [String]) throws { try JSONEncoder().encode(issues).write(to: lost, options: .atomic) }
    /// The next command of this name fails, or the next few. `commit` is the one that saves
    /// typed text.
    func next(_ command: String, _ becomes: Fate, times: Int = 1) throws {
        let word = switch becomes {
        case .refused(let code): code
        case .stopped: "stopped"
        case .unanswered: "unanswered"
        }
        try JSONEncoder().encode([UUID().uuidString, command, word, String(times)]).write(to: fate, options: .atomic)
    }
}
