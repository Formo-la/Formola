import Foundation
@testable import FormolaModel
@testable import FormolaProcess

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
        app = AppModel(installation: mac.installation, profile: profile, computer: name, sync: mac.worker, service: service)
        await app.start()
    }

    /// Quits Formola and opens it again.
    func relaunch() async {
        await app.finish()
        app = AppModel(installation: mac.installation, profile: profile, computer: app.computer, sync: mac.worker, service: service)
        await app.start()
    }

    func close() async {
        await app.finish()
        try? FileManager.default.removeItem(at: profile)
    }
}
