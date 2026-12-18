import Foundation
import XCTest
@testable import FormolaProcess

final class SessionTests: XCTestCase {
    func testProtocol() throws {
        let data = Data(#"{"v":2,"id":"a","error":{"code":"stale","outcome":"unchanged","retryable":false,"recovery":"reread"}}"#.utf8)
        let failure = try JSONDecoder().decode(Reply<Value>.self, from: data)
        XCTAssertEqual(failure.error?.recovery, "reread")
        XCTAssertNil(failure.result)
        let packet = Packet(id: "2", method: "issue.list", params: ["limit": .integer(1)], timeoutMs: 5000)
        let result = try JSONDecoder().decode(Value.self, from: JSONEncoder().encode(packet))
        XCTAssertEqual(result["params"]?["limit"], .integer(1))
    }

    func testFakeAndReal() throws {
        let env = ProcessInfo.processInfo.environment
        guard let executable = env["TEST_HELPER"], let root = env["TEST_HOME"],
              let id = env["TEST_WORKSPACE"], let stub = env["TEST_STUB"]
        else { throw XCTSkip("Run tests/native.py for the full host integration.") }
        let home = URL(fileURLWithPath: root)
        XCTAssertThrowsError(try Session(executable: URL(fileURLWithPath: stub), home: home, workspace: id))
        func connect() throws -> Session {
            try Session(executable: URL(fileURLWithPath: executable), home: home, workspace: id)
        }
        let child = try connect()
        let second = try connect()
        defer { second.close() }
        let caps = try XCTUnwrap(child.capabilities)
        let issue = UUID().uuidString.lowercased()
        let op = UUID().uuidString.lowercased()
        let new: [String: Value] = ["op": .string(op), "incarnation": .string(caps.incarnation),
            "issue": .string(issue), "fields": .object(["title": .string("Test")])]
        let result = try child.request("issue.create", new, as: Receipt.self)
        XCTAssertEqual(result.op, op)
        let query = ["issue": Value.string(issue)]
        let row = try second.request("issue.get", query, as: Value.self)
        XCTAssertEqual(row["title"], .string("Test"))
        let edit: [String: Value] = ["issue": .string(issue), "op": .string(UUID().uuidString.lowercased()),
            "incarnation": .string(caps.incarnation), "expected": .string(result.revision),
            "patch": .object(["status": .string("done")])]
        _ = try second.request("issue.update", edit, as: Receipt.self)
        let page = try child.changes(after: caps.changeCursor)
        XCTAssertNil(page.next)
        XCTAssertGreaterThanOrEqual(page.items.count, 2)
        XCTAssertNotEqual(page.cursor, caps.changeCursor)
        XCTAssertTrue(try child.changes(after: page.cursor).items.isEmpty)
        var stale = edit
        stale["op"] = .string(UUID().uuidString.lowercased())
        XCTAssertThrowsError(try child.request("issue.update", stale, as: Receipt.self)) {
            XCTAssertEqual(($0 as? Failure)?.code, "stale")
        }
        child.close()
        XCTAssertNil(child.capabilities)
        let retry = try connect()
        defer { retry.close() }
        let receipt = try retry.receipt(for: op, incarnation: caps.incarnation)
        XCTAssertEqual(result.revision, receipt.revision)
        XCTAssertEqual(try retry.request("issue.get", query, as: Value.self)["status"], .string("done"))
        XCTAssertThrowsError(try retry.request("issue.get", query, as: Value.self, cancelled: { true }))
    }
}
