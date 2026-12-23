import Foundation
import XCTest
@testable import FormolaProcess
@testable import SyncFixtures

@MainActor
final class PersonalHandoffTests: XCTestCase {
    private let accounts = "https://accounts.invalid"
    private let origin = "https://relay.invalid"
    private let account = String(repeating: "a", count: 32)
    private let handle = String(repeating: "b", count: 64)
    private let link = "formola://invite/v1#c3ludGhldGlj"
    private let week = 7 * 86400

    private func mac(_ vault: SharedVault, time: Int = 0) throws -> KeychainHandoff {
        try XCTUnwrap(KeychainHandoff(service: .hosted(accounts: accounts, relay: origin), vault: vault, now: { time }))
    }

    func testOfferSurvivesRelaunchUntilRemovedAndOnlyCarriesInvitation() async throws {
        let shared = SharedVault()
        let first = try mac(shared)
        let second = try mac(shared)
        let initial = await second.receive(account: account, origin: origin, handle: handle)
        XCTAssertNil(initial)
        let sent = await first.offer(link: link, expires: week, account: account, origin: origin, handle: handle)
        XCTAssertTrue(sent)
        let item = await shared.item
        let payload = try JSONSerialization.jsonObject(with: XCTUnwrap(item)) as? [String: Any]
        XCTAssertEqual(Set(try XCTUnwrap(payload).keys), ["link", "expires"])
        for installation in [second, try mac(shared, time: week - 1)] {
            let received = await installation.receive(account: account, origin: origin, handle: handle)
            XCTAssertEqual(received, link)
        }
        await first.forget(expires: week, account: account, origin: origin, handle: handle)
        let removed = await second.receive(account: account, origin: origin, handle: handle)
        XCTAssertNil(removed)
    }

    func testScopedToHostedServiceAppleAccountPersonAndWorkspace() async throws {
        let shared = SharedVault()
        XCTAssertNil(KeychainHandoff(service: .own(origin), vault: shared, now: { 0 }))
        XCTAssertNil(KeychainHandoff(service: nil, vault: shared, now: { 0 }))
        let first = try mac(shared)
        let sent = await first.offer(link: link, expires: week, account: account, origin: origin, handle: handle)
        XCTAssertTrue(sent)
        let other = "https://other.invalid"
        let otherService = try XCTUnwrap(KeychainHandoff(service: .hosted(accounts: other, relay: origin),
                                                         vault: shared, now: { 0 }))
        let otherRelay = try XCTUnwrap(KeychainHandoff(service: .hosted(accounts: accounts, relay: other),
                                                       vault: shared, now: { 0 }))
        for (reader, person, server, workspace) in [
            (try mac(SharedVault()), account, origin, handle),
            (otherService, account, origin, handle), (otherRelay, account, other, handle),
            (first, account, other, handle), (first, account, origin, account + account),
            (first, String(handle.prefix(32)), origin, handle)
        ] {
            let received = await reader.receive(account: person, origin: server, handle: workspace)
            XCTAssertNil(received)
            await reader.forget(expires: week, account: person, origin: server, handle: workspace)
        }
        let retained = await first.receive(account: account, origin: origin, handle: handle)
        XCTAssertEqual(retained, link)
    }

    func testInvalidCancelledAndLockedOffersFailClosed() async throws {
        let shared = SharedVault()
        let first = try mac(shared)
        for candidate in ["legacy", "formola://invite/v1#", link + "?", link + String(repeating: "A", count: 6144)] {
            let sent = await first.offer(link: candidate, expires: week, account: account, origin: origin, handle: handle)
            XCTAssertFalse(sent)
        }
        for (expires, person, workspace) in [(0, account, handle), (week + 1, account, handle),
                                              (week, account.uppercased(), handle), (week, account, account)] {
            let sent = await first.offer(link: link, expires: expires, account: person, origin: origin, handle: workspace)
            XCTAssertFalse(sent)
        }
        let cancelled = await Task { [link, week, account, origin, handle] in
            withUnsafeCurrentTask { $0?.cancel() }
            return await first.offer(link: link, expires: week, account: account, origin: origin, handle: handle)
        }.value
        XCTAssertFalse(cancelled)
        await shared.lock()
        let locked = await first.offer(link: link, expires: week, account: account, origin: origin, handle: handle)
        XCTAssertFalse(locked)
        let item = await shared.item
        XCTAssertNil(item)
    }

    func testExpiryDoesNotEraseAReplacementBetweenReadAndCleanup() async throws {
        let shared = SharedVault()
        let first = try mac(shared)
        let later = try mac(shared, time: 1)
        let future = await later.offer(link: link, expires: week + 1, account: account, origin: origin, handle: handle)
        XCTAssertTrue(future)
        let early = await first.receive(account: account, origin: origin, handle: handle)
        XCTAssertNil(early)
        let inTime = await later.receive(account: account, origin: origin, handle: handle)
        XCTAssertEqual(inTime, link)
        let sent = await first.offer(link: link, expires: 1, account: account, origin: origin, handle: handle)
        XCTAssertTrue(sent)
        let replacement = link + "-new"
        await shared.replaceAfterRead(with: try JSONSerialization.data(withJSONObject: ["link": replacement, "expires": week]))
        let stale = await later.receive(account: account, origin: origin, handle: handle)
        XCTAssertNil(stale)
        await first.forget(expires: 1, account: account, origin: origin, handle: handle)
        let changed = await later.receive(account: account, origin: origin, handle: handle)
        XCTAssertEqual(changed, replacement)
        let expired = try await mac(shared, time: week).receive(account: account, origin: origin, handle: handle)
        XCTAssertNil(expired)
        let item = await shared.item
        XCTAssertNil(item)
    }
}
