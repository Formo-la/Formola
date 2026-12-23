import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif

// A person keeps their recovery key in a file they choose, away from Formola's
// own folder. Owner-only permissions do not prove encryption, backup exclusion
// or independence.
struct KitCopy {
    static let limit = 8192
    private let file: URL

    init(installation: Installation, selectedFile: URL) throws {
        _ = try CustodyBinding(.recovery, home: installation.home)
        let path = selectedFile.path
        let home = installation.home.path
        let parent = selectedFile.deletingLastPathComponent()
        guard selectedFile.isFileURL, selectedFile.host?.isEmpty != false,
              selectedFile.query == nil, selectedFile.fragment == nil,
              !selectedFile.hasDirectoryPath, !path.utf8.contains(0),
              path.hasPrefix("/"), let folder = resolvedLocalPath(parent.path),
              folder != home, !folder.hasPrefix(home + "/"),
              !["", ".", ".."].contains(selectedFile.lastPathComponent)
        else { throw SyncFailure(.kitPlace) }
        file = URL(fileURLWithPath: folder, isDirectory: true).appendingPathComponent(selectedFile.lastPathComponent)
    }

    /// Writes a new file and returns the bytes read back from it. Never replaces an
    /// earlier key. After an uncertain write, look at the medium before trying again.
    func save(_ key: Data) throws -> Data {
        let folder = open(file.deletingLastPathComponent().path, O_DIRECTORY | O_RDONLY | O_CLOEXEC | O_NOFOLLOW)
        guard folder >= 0 else { throw SyncFailure(.kitPlace) }
        defer { _ = close(folder) }
        var info = stat()
        guard fstat(folder, &info) == 0 else { throw SyncFailure(.storage) }
        // Nobody else may put another file in its place. A drive that keeps no
        // permissions is protected by who holds it, which the person is told.
        let portable = Self.keepsNoPermissions(folder)
        guard portable || info.st_uid == getuid() && info.st_mode & 0o022 == 0 else { throw SyncFailure(.kitPlace) }
        guard (1...Self.limit).contains(key.count) else { throw SyncFailure(.kit) }
        let name = file.lastPathComponent
        let fresh = openat(folder, name, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, mode_t(0o600))
        guard fresh >= 0 else { throw SyncFailure(errno == EEXIST ? .kitExists : .storage) }
        let written = FileHandle(fileDescriptor: fresh, closeOnDealloc: true)
        do {
            try written.write(contentsOf: key)
            try written.synchronize()
            try written.close()
        } catch { throw SyncFailure(.storage) }
        guard fsync(folder) == 0 else { throw SyncFailure(.storage) }
        let saved = try Self.contents(openat(folder, name, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW)) { info in
            portable || info.st_uid == getuid() && info.st_nlink == 1 && info.st_mode & 0o077 == 0
        }
        guard saved == key else { throw SyncFailure(.storage) }
        return saved
    }

    /// A key the person chose again, perhaps after it came back from another place
    /// with other permissions. Reading it grants nothing, and the worker checks it.
    func read() throws -> Data {
        try Self.contents(open(file.path, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW)) { _ in true }
    }

    /// Whether anyone who holds the drive can read the file, whatever its permissions say.
    var portable: Bool {
        let folder = open(file.deletingLastPathComponent().path, O_DIRECTORY | O_RDONLY | O_CLOEXEC | O_NOFOLLOW)
        guard folder >= 0 else { return false }
        defer { _ = close(folder) }
        return Self.keepsNoPermissions(folder)
    }

    private static func keepsNoPermissions(_ folder: Int32) -> Bool {
        #if os(macOS)
        var volume = statfs()
        return fstatfs(folder, &volume) == 0 && volume.f_flags & UInt32(MNT_IGNORE_OWNERSHIP) != 0
        #else
        return false
        #endif
    }

    private static func contents(_ fd: Int32, _ allowed: (stat) -> Bool) throws -> Data {
        guard fd >= 0 else { throw SyncFailure(.kit) }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? handle.close() }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & mode_t(S_IFMT) == mode_t(S_IFREG),
              (1...limit).contains(Int(info.st_size)), allowed(info) else { throw SyncFailure(.kit) }
        var data = Data()
        while let part = try? handle.read(upToCount: limit + 1 - data.count), !part.isEmpty {
            data.append(part)
            guard data.count <= limit else { throw SyncFailure(.kit) }
        }
        guard data.count == info.st_size else { throw SyncFailure(.kit) }
        return data
    }
}

/// A recovery key that has to be saved before anything depends on it. The bytes go
/// from the worker to the chosen file and back. Nothing else gets them.
package final class NewKit: @unchecked Sendable {
    private let installation: Installation
    private let lock = NSLock()
    private var bytes: Data
    private var saved: Data?

    init(_ bytes: Data, installation: Installation) {
        self.bytes = bytes
        self.installation = installation
    }

    /// Returns whether the drive itself keeps no permissions, so anyone holding it can use the key.
    package func save(to file: URL) throws -> Bool {
        let copy = try KitCopy(installation: installation, selectedFile: file)
        return try lock.withLock {
            saved = try copy.save(bytes)
            return copy.portable
        }
    }

    /// What the medium really holds, once.
    func readBack() -> Data {
        lock.withLock {
            defer {
                bytes.resetBytes(in: 0..<bytes.count)
                saved = nil
            }
            return saved ?? Data()
        }
    }
}
