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

    func testSharedVectorsAndTamperedReceipts() throws {
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        func file(_ name: String) throws -> Data {
            try Data(contentsOf: root.appendingPathComponent("contracts/local/v2/\(name).json"))
        }
        let manifest = try JSONDecoder().decode([String: String].self, from: file("manifest"))
        XCTAssertEqual(manifest["schema.json"], Session.digest)
        let schema = try JSONDecoder().decode(Value.self, from: file("schema"))
        let codes = try XCTUnwrap(schema["$defs"]?["error"]?["properties"]?["code"]?["enum"])
        guard case let .array(values) = codes else { return XCTFail("Missing failure codes") }
        XCTAssertEqual(Set(values.compactMap(\.string)), Failure.codes)
        let statuses = try XCTUnwrap(schema["$defs"]?["patch"]?["properties"]?["status"]?["enum"])
        guard case let .array(statusValues) = statuses else { return XCTFail("Missing statuses") }
        XCTAssertEqual(Set(statusValues.compactMap(\.string)), Set(KnownStatus.allCases.map(\.rawValue)))
        let future = #"{"v":2,"id":"a","result":{"items":[{"status":"unknown"}]}}"#
        XCTAssertThrowsError(try checkedReply(Data((future + "\n").utf8), id: "a", operation: nil,
                                              method: "issue.list", as: Value.self))
        let vectors = try JSONDecoder().decode(Value.self, from: file("vectors"))
        guard case let .array(valid) = vectors["valid"] else { return XCTFail("Missing vectors") }
        let op = try XCTUnwrap(valid[6]["result"]?["op"]?.string)
        let bytes = try JSONEncoder().encode(valid[6]) + Data([10])
        XCTAssertEqual(try checkedReply(bytes, id: "2", operation: op, as: Receipt.self).op, op)
        let wrong = UUID().uuidString.lowercased()
        XCTAssertThrowsError(try checkedReply(bytes, id: "2", operation: wrong, as: Value.self))
        let changed = String(decoding: bytes, as: UTF8.self).replacingOccurrences(of: "local", with: "queued")
        XCTAssertThrowsError(try checkedReply(Data(changed.utf8), id: "2", operation: op, as: Receipt.self))
        let stale = try JSONEncoder().encode(valid[7]) + Data([10])
        XCTAssertThrowsError(try checkedReply(stale, id: "4", operation: op, as: Receipt.self)) {
            XCTAssertEqual(($0 as? Failure)?.code, "stale")
        }
    }

    func testClosedReplyEnvelope() throws {
        let deep = String(repeating: "[", count: 15) + "0" + String(repeating: "]", count: 15)
        for source in [
            #"{"v":2,"id":"a","result":{},"error":null}"#,
            #"{"v":2,"id":"a","result":{},"method":"other"}"#,
            #"{"v":2,"id":"a","result":{"key":2,"\u006bey":3}}"#,
            #"{"v":2,"id":"a","result":{},"\u0076":1}"#,
            #"{"v":2,"id":"a","result":[]}"#,
            #"{"v":2,"id":"a","result":{"nested":\#(deep)}}"#,
            #"{"v":2,"id":"a","error":{"code":"bogus","outcome":"unknown","retryable":true,"recovery":"retry"}}"#
        ] {
            XCTAssertThrowsError(try checkedReply(Data((source + "\n").utf8), id: "a", operation: nil, as: Value.self)) {
                XCTAssertFalse($0 is Failure)
            }
        }
        let extra = #"{"id":"a","v":2,"result":{"value":"\"a\":{}"},"optional":true}"#
        let result = try checkedReply(Data((extra + "\n").utf8), id: "a", operation: nil, as: Value.self)
        XCTAssertEqual(result["value"], .string(#""a":{}"#))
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
        let other = try XCTUnwrap(second.capabilities)
        XCTAssertEqual(caps.person, other.person)
        XCTAssertEqual(caps.device, other.device)
        XCTAssertEqual(caps.limits, other.limits)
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
