import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif

// The operator supplies a separately protected offline medium. Owner-only
// permissions do not prove encryption, backup exclusion or independence.
struct KitCopy {
    private let directory: URL
    private let name: String

    init(installation: Installation, selectedFile: URL) throws {
        let path = selectedFile.path
        let parent = selectedFile.deletingLastPathComponent()
        _ = try CustodyBinding.recovery(home: installation.home)
        let home = installation.home.path
        guard selectedFile.isFileURL, selectedFile.host?.isEmpty != false,
              selectedFile.query == nil, selectedFile.fragment == nil,
              !selectedFile.hasDirectoryPath, !path.utf8.contains(0),
              path.hasPrefix("/"), let resolved = realpath(parent.path, nil)
        else { throw CustodyFailure.continuity }
        defer { free(resolved) }
        guard String(cString: resolved).utf8.elementsEqual(parent.path.utf8),
              path != home, !path.hasPrefix(home + "/"),
              !["", ".", ".."].contains(selectedFile.lastPathComponent)
        else { throw CustodyFailure.continuity }
        directory = parent
        name = selectedFile.lastPathComponent
    }

    private func access(_ save: Data?) throws -> Data {
        let folder = open(directory.path, O_DIRECTORY | O_RDONLY | O_CLOEXEC | O_NOFOLLOW)
        guard folder >= 0 else { throw CustodyFailure.unavailable }
        defer { _ = close(folder) }
        var info = stat()
        guard fstat(folder, &info) == 0, info.st_uid == getuid(), info.st_mode & 0o077 == 0
        else { throw CustodyFailure.continuity }
        if let save {
            guard (1...8192).contains(save.count) else { throw CustodyFailure.continuity }
            let flags = O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW
            let fresh = openat(folder, name, flags, mode_t(0o600))
            guard fresh >= 0 else { throw CustodyFailure.unavailable }
            let file = FileHandle(fileDescriptor: fresh, closeOnDealloc: true)
            try file.write(contentsOf: save)
            try file.synchronize()
            try file.close()
            guard fsync(folder) == 0 else { throw CustodyFailure.unavailable }
        }
        let fd = openat(folder, name, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW)
        guard fd >= 0 else { throw CustodyFailure.unavailable }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? file.close() }
        guard fstat(fd, &info) == 0, info.st_uid == getuid(), info.st_nlink == 1,
              info.st_mode & 0o170077 == 0o100000, (1...8192).contains(info.st_size)
        else { throw CustodyFailure.continuity }
        var data = Data()
        while let part = try file.read(upToCount: 8193 - data.count), !part.isEmpty {
            data.append(part)
            guard data.count <= 8192 else { throw CustodyFailure.continuity }
        }
        guard data.count == info.st_size, save == nil || save == data
        else { throw CustodyFailure.continuity }
        return data
    }

    func read() throws -> Data { try access(nil) }

    /// Never replace the prior kit. On any uncertain write, inspect the medium.
    func save(confirm: @escaping () -> Bool) -> SaveKit {
        { data in
            var saved = try access(data)
            defer { saved.resetBytes(in: 0..<saved.count) }
            return confirm() ? saved : Data()
        }
    }
}
