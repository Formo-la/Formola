import Foundation
#if os(macOS)
import Security
import Darwin
#else
import Glibc
#endif

// Match the native helper's physical spelling for existing local data.
// A caller selecting a new destination must resolve only its parent.
package func resolvedLocalPath(_ path: String) -> String? {
    guard path.hasPrefix("/"), !path.utf8.contains(0), let resolved = realpath(path, nil) else { return nil }
    defer { free(resolved) }
    return String(validatingCString: resolved)
}

func isCanonicalLocalPath(_ path: String) -> Bool {
    resolvedLocalPath(path)?.utf8.elementsEqual(path.utf8) == true
}

public struct Registration: Decodable, Sendable {
    public let workspace: String
    public let name: String
    public let prefix: String
    public let incarnation: String

    fileprivate var valid: Bool { canonicalUUID(workspace) && canonicalUUID(incarnation) }
}

public struct RegistryPage: Decodable, Sendable {
    public let items: [Entry]
    public let selected: String?
    public let next: String?

    public enum Entry: Decodable, Sendable {
        case ready(Registration)
        case unavailable(workspace: String, error: String)

        private enum Key: CodingKey { case workspace, error, incarnation, name, prefix }
        public init(from decoder: Decoder) throws {
            let fields = try decoder.container(keyedBy: Key.self)
            if fields.contains(.error) {
                let id = try fields.decode(String.self, forKey: .workspace)
                let code = try fields.decode(String.self, forKey: .error)
                guard canonicalUUID(id), Failure.codes.contains(code),
                      !fields.contains(.incarnation), !fields.contains(.name), !fields.contains(.prefix)
                else { throw ProcessFailure.incompatible }
                self = .unavailable(workspace: id, error: code)
            } else {
                let entry = try Registration(from: decoder)
                guard entry.valid else { throw ProcessFailure.incompatible }
                self = .ready(entry)
            }
        }
    }
}

/// Local, trusted setup and session factory. There is no public arbitrary command path.
public struct Installation {
    let home: URL
    private let verify: () throws -> URL

    #if os(macOS)
    /// Team and identifier must be constants of the signed parent target.
    public init(bundle: Bundle, team: String, helperIdentifier: String, home: URL) throws {
        let executable = bundle.bundleURL.appendingPathComponent("Contents/Helpers/formola")
        guard team.range(of: #"^[A-Z0-9]{10}\z"#, options: .regularExpression) != nil,
              helperIdentifier.range(of: #"^[A-Za-z0-9.-]{1,200}\z"#, options: .regularExpression) != nil
        else { throw ProcessFailure.untrusted }
        self.home = home
        self.verify = {
            guard executable.resolvingSymlinksInPath().path == executable.path else {
                throw ProcessFailure.untrusted
            }
            let rule = "anchor apple generic and identifier \"\(helperIdentifier)\" and certificate leaf[subject.OU] = \"\(team)\""
            var code: SecStaticCode?
            var requirement: SecRequirement?
            let flags = SecCSFlags(rawValue: 0)
            guard SecStaticCodeCreateWithPath(executable as CFURL, flags, &code) == errSecSuccess,
                  let code,
                  SecRequirementCreateWithString(rule as CFString, flags, &requirement) == errSecSuccess,
                  let requirement,
                  SecStaticCodeCheckValidity(code, flags, requirement) == errSecSuccess
            else { throw ProcessFailure.untrusted }
            return executable
        }
        _ = try verifiedExecutable()
    }
    #endif

    // Internal so tests can supply a literal path on Linux without a production bypass.
    init(executable: URL, home: URL) {
        self.home = home
        verify = { executable }
    }

    func verifiedExecutable() throws -> URL {
        let executable = try verify()
        guard executable.isFileURL, home.isFileURL, executable.path.hasPrefix("/"),
              home.path.hasPrefix("/"), !home.path.utf8.contains(0), !executable.path.utf8.contains(0)
        else { throw ProcessFailure.invalid }
        return executable
    }

    public func connect(workspace: String, expectedIncarnation: String? = nil) throws -> Session {
        try Session(installation: self, workspace: workspace, expectedIncarnation: expectedIncarnation)
    }

    /// Make one reconnection attempt. Never replay a write or renew a grant.
    /// An absent receipt can race another writer and stays unresolved.
    public func reconcile(previous: Capabilities, operation: String) throws -> (Session, Receipt?) {
        guard canonicalUUID(operation) else { throw ProcessFailure.invalid }
        let session = try connect(workspace: previous.workspace, expectedIncarnation: previous.incarnation)
        guard session.capabilities?.person == previous.person, session.capabilities?.device == previous.device
        else { session.close(); throw ProcessFailure.incompatible }
        do {
            return (session, try session.receipt(for: operation, incarnation: previous.incarnation))
        } catch let failure as Failure where failure.code == "absent" && failure.outcome == "unchanged" {
            return (session, nil)
        } catch {
            session.close()
            throw error
        }
    }

    public func create(name: String) throws -> Registration {
        try register(["workspace", "create"], input: ["name": .string(name)])
    }

    public func syntheticSample() throws -> Registration {
        try register(["workspace", "sample", "--synthetic"])
    }

    public func select(workspace: String) throws -> Registration {
        guard canonicalUUID(workspace) else { throw ProcessFailure.invalid }
        let registration = try register(["workspace", "select", workspace])
        guard registration.workspace == workspace else { throw ProcessFailure.unknown(operation: nil) }
        return registration
    }

    /// Shows a complete store the private worker left in an unused slot. Safe to repeat.
    func register(workspace: String, slot: String) throws -> Registration {
        guard canonicalUUID(workspace), canonicalUUID(slot) else { throw ProcessFailure.invalid }
        let registration = try register(["workspace", "register", slot, "--workspace", workspace])
        guard registration.workspace == workspace else { throw ProcessFailure.unknown(operation: nil) }
        return registration
    }

    /// Keeps a copy that left its group as a workspace of its own, in the same place of
    /// the list. Close its session first. Asking again finishes an interrupted attempt.
    func separate(workspace: String) throws -> Registration {
        guard canonicalUUID(workspace) else { throw ProcessFailure.invalid }
        return try register(["workspace", "separate", "--workspace", workspace], timeout: Self.transferTimeout)
    }

    private func register(_ arguments: [String], input: [String: Value]? = nil,
                          timeout: Duration = .seconds(30)) throws -> Registration {
        let entry: Registration = try once(arguments, input: input, timeout: timeout)
        guard entry.valid else { throw ProcessFailure.unknown(operation: nil) }
        return entry
    }

    public func list(cursor: String? = nil, limit: Int = 50) throws -> RegistryPage {
        guard (1...100).contains(limit) else { throw ProcessFailure.invalid }
        var args = ["workspace", "list", "--limit", String(limit)]
        if let cursor {
            guard validCursor(cursor) else { throw ProcessFailure.invalid }
            args += ["--cursor", cursor]
        }
        let page: RegistryPage = try once(args)
        guard page.items.count <= limit, page.selected.map(canonicalUUID) != false,
              page.next.map({ validCursor($0) && $0 != cursor }) != false
        else { throw ProcessFailure.incompatible }
        return page
    }

    public func verifyStore(workspace: String) throws {
        guard canonicalUUID(workspace) else { throw ProcessFailure.invalid }
        let result: Value = try once(["--workspace", workspace, "workspace", "verify"])
        guard result["workspace"] == .string(workspace), result["completed"] == .bool(true)
        else { throw ProcessFailure.incompatible }
    }

    public enum CopyKind: Sendable {
        case portable, backup, archive

        fileprivate var saveCommand: String {
            switch self {
            case .portable: return "export"
            case .archive: return "export-archive"
            case .backup: return "backup"
            }
        }
        fileprivate var openCommand: String {
            switch self {
            case .portable: return "import"
            case .archive: return "import-archive"
            case .backup: return "restore"
            }
        }
    }

    // Private file transfers can audit and stream an entire workspace. Use
    // the transfer ceiling without changing ordinary local v2 deadlines.
    static let transferTimeout: Duration = .seconds(600)

    /// A trusted local selection only. A destination must be new. All formats are sensitive.
    public func saveCopy(_ kind: CopyKind, workspace: String, to destination: URL) throws {
        guard canonicalUUID(workspace) else { throw ProcessFailure.invalid }
        let result: Value = try once(["--workspace", workspace, "workspace",
                                     kind.saveCommand, try path(destination, creating: true)],
                                     timeout: Self.transferTimeout)
        guard result["workspace"] == .string(workspace), result["completed"] == .bool(true)
        else { throw ProcessFailure.unknown(operation: nil) }
    }

    /// The engine imports or restores a separate registration with fresh identity.
    public func openCopy(_ kind: CopyKind, from source: URL) throws -> Registration {
        try register(["workspace", kind.openCommand, try path(source, creating: false)],
                     timeout: Self.transferTimeout)
    }

    // A destination need not exist. Foundation may present a canonical
    // /private/var path as /var on Darwin. Compare the existing parent
    // against the same POSIX spelling the native helper will receive.
    private func path(_ url: URL, creating: Bool) throws -> String {
        let file = url.path
        guard url.isFileURL, url.host?.isEmpty != false,
              url.user == nil, url.password == nil, url.port == nil,
              url.query == nil, url.fragment == nil, !url.hasDirectoryPath,
              !file.utf8.contains(0), file.hasPrefix("/"),
              let split = file.lastIndex(of: "/")
        else { throw ProcessFailure.invalid }
        let leaf = file[file.index(after: split)...]
        let parent = split == file.startIndex ? "/" : String(file[..<split])
        guard !leaf.isEmpty, leaf != ".", leaf != "..", !parent.hasSuffix("//"),
              isCanonicalLocalPath(parent) else { throw ProcessFailure.invalid }
        var status = stat()
        if lstat(file, &status) == 0 {
            guard (status.st_mode & mode_t(S_IFMT)) == mode_t(S_IFREG) else { throw ProcessFailure.invalid }
        } else if !creating || errno != ENOENT {
            throw ProcessFailure.invalid
        }
        // The helper still enforces no-clobber and validates the source.
        return file
    }

    /// Use only after explicit review. Save drafts and close all sample sessions first.
    /// The helper checks the registered sample, reviewed incarnation and exact head.
    public func removeSample(reviewed status: WorkspaceStatus) throws {
        guard canonicalUUID(status.workspace), canonicalUUID(status.incarnation), decimal(status.head) != nil,
              status.mode == .writable else { throw ProcessFailure.invalid }
        let result: Value = try once(["workspace", "remove-sample", "--workspace", status.workspace],
                                     input: ["incarnation": .string(status.incarnation), "head": .string(status.head)])
        guard result["workspace"] == .string(status.workspace), result["completed"] == .bool(true)
        else { throw ProcessFailure.unknown(operation: nil) }
    }

    func once<R: Decodable>(_ arguments: [String], input: [String: Value]? = nil,
                            timeout: Duration = .seconds(30)) throws -> R {
        let frame = try input.map { try Child.frame($0) }
        let child = try Child(self, arguments: arguments + ["--json"])
        defer { child.stop() }
        let deadline = ContinuousClock.now.advanced(by: timeout)
        do {
            if let frame { try child.send(frame, deadline) }
            child.finishInput()
            let reply = try child.receive(deadline)
            let status = try child.exitStatus(by: deadline)
            do {
                let method = arguments.prefix(2).joined(separator: ".")
                let result = try checkedReply(reply, id: nil, operation: nil, method: method, as: R.self)
                guard status == 0 else { throw ProcessFailure.incompatible }
                return result
            } catch let failure as Failure where status == failure.exitStatus {
                // A valid helper error can itself report an unknown outcome,
                // including a file linked before directory sync failed.
                throw failure
            } catch { throw ProcessFailure.incompatible }
        } catch let failure as Failure { throw failure }
        catch { throw ProcessFailure.unknown(operation: input?["op"]?.string) }
    }
}
