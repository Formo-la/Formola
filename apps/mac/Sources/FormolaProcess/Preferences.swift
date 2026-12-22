import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif

/// nil means the current default. No resolved system values are persisted.
public struct Appearance: Codable, Equatable, Sendable {
    public enum Scheme: String, Codable, Sendable { case system, dark }
    public enum Density: String, Codable, Sendable { case standard = "default", compact }
    public enum Motion: String, Codable, Sendable { case system, reduce }
    public enum Face: String, Codable, Sendable { case standard = "default", system }
    public var scheme: Scheme?
    public var density: Density?
    public var motion: Motion?
    public var face: Face?
    public init() {}
}

public struct TerminalPreferences: Codable, Equatable, Sendable {
    public enum Theme: String, Codable, Sendable { case system, black, terminal }
    public enum Marks: String, Codable, Sendable { case automatic, plain }
    public var theme: Theme?
    public var marks: Marks?
    public init() {}
}

/// A switch alone cannot install, authorize or start a Power. Omitted switches are off.
public struct GeneralPreferences: Codable, Equatable, Sendable {
    public enum Mode: String, Codable, Sendable { case tabs, windows }
    public var openIssuesAs: Mode?
    public var keepOnTop: Bool?
    public var quickCapture: Bool?
    public var github: Bool?
    public var agents: Bool?
    public var plugins: Bool?
    public var publicAPI: Bool?
    public init() {}
}

/// Keyboard shortcuts chosen on this device. Kept apart from General, so a build that
/// doesn't know them still reads General. nil means the default.
public struct ShortcutPreferences: Codable, Equatable, Sendable {
    public enum Modifier: String, Codable, Sendable, CaseIterable { case control, option, shift, command }
    /// Quick capture's key as a macOS virtual key code, and the modifiers held with it.
    public var quickCaptureKey: Int?
    public var quickCaptureModifiers: [Modifier]?
    public init() {}
}

/// How this person and this device introduce themselves, and a server of their own for
/// workspaces set up later. Remembered here and sent nowhere by itself.
public struct ProfilePreferences: Codable, Equatable, Sendable {
    public var name: String?
    /// One of the engine's pictures.
    public var avatar: String?
    /// What other devices call this one once it joins a workspace.
    public var device: String?
    public var server: String?
    public init() {}
}

public enum PreferenceFailure: Error {
    case unavailable, stale, resetRequired, incompatible, uncertain
}

private struct Version: Decodable {
    struct Fields: Decodable { let v: Int }
    let values: Fields
}

/// Use a private per-profile configuration directory, separate from FORMOLA_HOME.
/// The only factories expose closed records with no account, path, credential or grant fields.
public struct DevicePreferences<Settings: Codable & Sendable>: Sendable {
    public enum State: Sendable { case current, malformed, incompatible }
    public struct Snapshot: Sendable {
        public let values: Settings
        public let state: State
        public let generation: String?
        fileprivate let bytes: Data?
        fileprivate let directory: URL
    }

    private let directory: URL
    private let file: String
    private let defaults: Settings

    private init(_ directory: URL, _ file: String, _ defaults: Settings) {
        self.directory = directory
        self.file = file
        self.defaults = defaults
    }

    public static func appearance(in directory: URL) -> Self where Settings == Appearance {
        Self(directory, "appearance.json", Appearance())
    }
    public static func terminal(in directory: URL) -> Self where Settings == TerminalPreferences {
        Self(directory, "terminal.json", TerminalPreferences())
    }
    public static func general(in directory: URL) -> Self where Settings == GeneralPreferences {
        Self(directory, "general.json", GeneralPreferences())
    }
    public static func shortcuts(in directory: URL) -> Self where Settings == ShortcutPreferences {
        Self(directory, "shortcuts.json", ShortcutPreferences())
    }
    public static func profile(in directory: URL) -> Self where Settings == ProfilePreferences {
        Self(directory, "profile.json", ProfilePreferences())
    }

    public func load() throws -> Snapshot {
        try locked { try snapshot(read($0)) }
    }
    public func save(_ values: Settings, replacing current: Snapshot) throws -> Snapshot {
        guard current.state != .malformed else { throw PreferenceFailure.resetRequired }
        return try replace(current, with: values)
    }
    public func reset(replacing current: Snapshot) throws -> Snapshot {
        try replace(current, with: defaults)
    }

    private func fields(_ values: Settings) throws -> Value {
        let data = try JSONEncoder().encode(values)
        guard case var .object(map) = try JSONDecoder().decode(Value.self, from: data)
        else { throw PreferenceFailure.incompatible }
        map["v"] = .integer(1)
        return .object(map)
    }

    private func snapshot(_ bytes: Data?) -> Snapshot {
        func fallback(_ state: State) -> Snapshot {
            Snapshot(values: defaults, state: state, generation: nil, bytes: bytes, directory: directory)
        }
        guard let bytes else { return fallback(.current) }
        let decoder = JSONDecoder()
        if let version = try? decoder.decode(Version.self, from: bytes), version.values.v > 1 {
            return fallback(.incompatible)
        }
        do {
            try checkJSON(bytes, integersOnly: true)
            guard case let .object(record) = try decoder.decode(Value.self, from: bytes),
                  record.count == 2, let generation = record["generation"]?.string, canonicalUUID(generation),
                  let fields = record["values"] else { return fallback(.malformed) }
            let settings = try decoder.decode(Settings.self, from: JSONEncoder().encode(fields))
            // Round-trip the sparse shape to reject ignored names, nulls and unknown options.
            guard try self.fields(settings) == fields else { return fallback(.malformed) }
            return Snapshot(values: settings, state: .current, generation: generation, bytes: bytes, directory: directory)
        } catch { return fallback(.malformed) }
    }

    private func locked<T>(_ body: (Int32) throws -> T) throws -> T {
        let path = directory.path
        guard directory.isFileURL, let resolved = resolvedLocalPath(path) else { throw PreferenceFailure.unavailable }
        if !resolved.utf8.elementsEqual(path.utf8) {
            #if os(macOS)
            // Earlier preference callers supplied Foundation's /var spelling.
            // Only accept its exact /private counterpart, never arbitrary links.
            guard resolved.utf8.elementsEqual(("/private" + path).utf8),
                  directory.resolvingSymlinksInPath().path.utf8.elementsEqual(path.utf8)
            else { throw PreferenceFailure.unavailable }
            #else
            throw PreferenceFailure.unavailable
            #endif
        }
        let fd = open(resolved, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { throw PreferenceFailure.unavailable }
        defer { _ = close(fd) }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_uid == geteuid(), info.st_mode & 0o077 == 0,
              flock(fd, LOCK_EX | LOCK_NB) == 0 else { throw PreferenceFailure.unavailable }
        return try body(fd)
    }

    private func read(_ dir: Int32) throws -> Data? {
        let fd = openat(dir, file, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK)
        if fd < 0 && errno == ENOENT { return nil }
        guard fd >= 0 else { throw PreferenceFailure.unavailable }
        defer { _ = close(fd) }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & mode_t(S_IFMT) == mode_t(S_IFREG), info.st_nlink == 1,
              info.st_uid == geteuid(), info.st_mode & 0o077 == 0, info.st_size <= 8192
        else { throw PreferenceFailure.unavailable }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: false)
        let data = try handle.read(upToCount: 8193) ?? Data()
        guard data.count == info.st_size else { throw PreferenceFailure.unavailable }
        return data
    }

    private func replace(_ current: Snapshot, with values: Settings) throws -> Snapshot {
        guard current.state != .incompatible else { throw PreferenceFailure.incompatible }
        let record: Value = .object(["generation": .string(UUID().uuidString.lowercased()),
                                      "values": try fields(values)])
        let bytes = try JSONEncoder().encode(record)
        let next = snapshot(bytes)
        guard next.state == .current else { throw PreferenceFailure.incompatible }
        return try locked { dir in
            // Compare the exact previous bytes, including the generation. A corrupt
            // record can be reset only if it too has not changed since the read.
            guard current.directory == directory, try read(dir) == current.bytes else {
                throw PreferenceFailure.stale
            }
            let temp = "." + UUID().uuidString
            let fd = openat(dir, temp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
            guard fd >= 0 else { throw PreferenceFailure.unavailable }
            defer { _ = close(fd); _ = unlinkat(dir, temp, 0) }
            let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: false)
            try handle.write(contentsOf: bytes)
            try handle.synchronize()
            guard renameat(dir, temp, dir, file) == 0 else { throw PreferenceFailure.unavailable }
            guard fsync(dir) == 0 else { throw PreferenceFailure.uncertain }
            return next
        }
    }
}
