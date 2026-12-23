import Foundation
@testable import FormolaModel
@testable import FormolaProcess

/// A copy of Formola. macOS tells each one when something changed on disk. Elsewhere the tests
/// do that, so that they meet the same moments everywhere.
@MainActor
func formola(on mac: Mac, profile: URL, computer: String, service: SyncServer? = nil) -> AppModel {
    let app = AppModel(installation: mac.installation, profile: profile, computer: computer, sync: mac.worker, service: service)
    #if !os(macOS)
    let home = mac.installation.home.path
    Task { [weak app] in
        var last: Date?
        while app != nil {
            let now = (try? FileManager.default.attributesOfItem(atPath: home))?[.modificationDate] as? Date
            if now != last { app?.workspace?.signal() }
            last = now
            try? await Task.sleep(for: .milliseconds(5))
        }
    }
    #endif
    return app
}

/// A Mac with Formola open on it, and someone in front.
@MainActor
final class Desk {
    let mac: Mac
    private(set) var app: AppModel
    private let profile: URL
    private let service: SyncServer?

    init(_ name: String, service: SyncServer? = nil, helper: String? = nil) async throws {
        guard let tools = Mac.tools else { throw CustodyFailure.unavailable }
        mac = try Mac(helper: helper ?? tools.helper, worker: tools.worker)
        profile = try privateFolder()
        self.service = service
        app = formola(on: mac, profile: profile, computer: name, service: service)
        await app.start()
    }

    /// Quits Formola and opens it again.
    func relaunch() async {
        await app.finish()
        app = formola(on: mac, profile: profile, computer: app.computer, service: service)
        await app.start()
    }

    func close() async {
        await app.finish()
        try? FileManager.default.removeItem(at: profile)
    }
}
