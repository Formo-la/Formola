// Compiled only by the cross-language test. No Security.framework access.
import Foundation

@main
private final class Fixture: AnchorStore {
    var slot: Anchor?
    var writes = 0

    func read() throws -> Anchor? { slot }

    func replace(expected: UUID?, next: Anchor) throws {
        guard expected == slot?.revision, next.bytes != slot?.bytes else { throw CustodyFailure.continuity }
        slot = next
        writes += 1
    }

    func revoke(expected: UUID) throws { throw CustodyFailure.unavailable }

    static func main() throws {
        let store = Fixture()
        guard CommandLine.arguments.count == 2 else { throw CustodyFailure.unavailable }
        let child = Process()
        child.executableURL = URL(fileURLWithPath: CommandLine.arguments[1])
        child.arguments = ["--exact", "fresh_anchor_per_durable_update_and_refuse_database_replay"]
        child.environment = ["FORMOLA_CUSTODY_FIXTURE_WORKER": "1"]
        child.standardOutput = FileHandle.nullDevice
        try CustodyChannel.run(store: store) { worker in
            child.standardInput = worker
            try child.run()
        }
        child.waitUntilExit()
        guard child.terminationStatus == 0, store.writes == 2 else { throw CustodyFailure.continuity }
    }
}
