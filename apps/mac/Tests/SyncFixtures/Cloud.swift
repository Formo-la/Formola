import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import FormolaProcess

/// Formola's own accounts and relay on this computer, with a GitHub that exists only for
/// them. `services/relay/journeys.mjs` starts all three and says where they are.
struct Cloud {
    /// Nobody real. The number is what GitHub would know them by.
    struct Someone {
        let id: Int
        let login, name: String
    }

    let server: SyncServer
    private let github: URL

    static var here: Cloud? {
        let env = ProcessInfo.processInfo.environment
        guard let accounts = env["TEST_ACCOUNTS"], let relay = env["TEST_RELAY"],
              let github = env["TEST_GITHUB"].flatMap(URL.init(string:)) else { return nil }
        return Cloud(server: .hosted(accounts: accounts, relay: relay), github: github)
    }

    /// What someone does in a browser with the code a Mac shows them.
    func approve(_ code: String, as someone: Someone) async throws {
        var request = URLRequest(url: github)
        request.httpMethod = "POST"
        request.httpBody = try JSONEncoder().encode([
            "code": Value.string(code), "id": .integer(Int64(someone.id)), "login": .string(someone.login), "name": .string(someone.name)])
        let (_, response) = try await URLSession.shared.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 204 else { throw CustodyFailure.unavailable }
    }
}

extension SyncServer {
    /// Where its relay answers, which is what invitations and keys name.
    var origin: String {
        switch self {
        case .own(let origin): origin
        case .hosted(_, let relay): relay
        }
    }
}
