import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess

/// What the status line and the last page of a run say. No worker and no server. XCTest on
/// Linux finds tests of the main actor only when they are `async`.
@MainActor
final class SyncWordsTests: XCTestCase {
    private static let desk: Value = .object(["device": .string("d1"), "person": .string("p1"), "label": .string("Desk"), "owner": .bool(true)])
    private static let laptop: Value = .object(["device": .string("d2"), "person": .string("p2"), "label": .string("Bo's Mac"), "owner": .bool(false)])

    /// A workspace on a server of its own, as its owner's Mac sees it.
    private func status(_ changes: [String: Value] = [:]) throws -> SyncStatus {
        let usual: [String: Value] = [
            "handle": .string("aa"), "origin": .string("https://sync.example.com"), "owner": .bool(true), "paused": .bool(false),
            "unlinked": .bool(false), "retired": .bool(false), "preparedAppend": .bool(false), "checkpointPending": .bool(false),
            "rotationPending": .bool(false), "keyLost": .bool(false), "members": .array([Self.desk, Self.laptop]),
            "pending": .integer(0), "publishedGeneration": .integer(3)]
        return try JSONDecoder().decode(SyncStatus.self, from: JSONEncoder().encode(Value.object(usual.merging(changes) { $1 })))
    }

    private func progress(_ state: String) throws -> SyncStatus.Progress {
        try JSONDecoder().decode(SyncStatus.Progress.self, from: Data(#"{"state":"\#(state)"}"#.utf8))
    }

    private func glance(_ changes: [String: Value] = [:], _ more: (inout SyncFacts) throws -> Void = { _ in }) throws -> SyncGlance {
        var facts = SyncFacts(state: .on(try status(changes)), name: "Core")
        try more(&facts)
        return facts.glance
    }

    func testBeforeAnythingIsShared() async throws {
        XCTAssertEqual(SyncFacts(state: .off, name: "Core").glance.text, "On this Mac")
        XCTAssertEqual(SyncFacts(state: .off, name: "Core", saved: true).glance.text, "Saved on this Mac")
        XCTAssertEqual(SyncFacts(state: .off, name: "Core").glance.action, .turnOn)
        // The sample is nobody's work, and a build without sync offers none.
        XCTAssertNil(SyncFacts(state: .off, name: "Core", sample: true).glance.action)
        XCTAssertNil(SyncFacts(state: .unavailable, name: "Core").glance.action)
        XCTAssertNil(SyncFacts(state: .reading, name: "Core").glance.action)
        XCTAssertEqual(SyncFacts(state: .halted, name: "Core").glance.action, .finishSetUp)
        for state in [SyncModel.State.off, .unavailable, .reading, .halted] {
            XCTAssertNil(SyncFacts(state: state, name: "Core").glance.server)
        }
    }

    /// One line has room for one thing. What someone has to know first wins.
    func testTheLineSaysWhatMattersMost() async throws {
        let leaving: Value = .object(["removes": Self.laptop]), coming: Value = .object(["adds": Self.laptop])
        let conflicts = SyncStatus.Conflicts(total: 2, first: [.init(issue: "i1", key: "COR-1")])
        let everything: [(String, SyncGlance.Tone, SyncGlance.Action?, [String: Value], (inout SyncFacts) throws -> Void)] = [
            ("On this Mac", .quiet, .turnOn, ["retired": .bool(true)], { $0.waiting = 3 }),
            ("Sending the encrypted copy", .working, nil, ["change": leaving], { $0.alone = "Sending the encrypted copy" }),
            ("Finish turning on sync", .attention, .finishSetUp, ["publishedGeneration": .integer(0)], { $0.syncing = true }),
            ("Checking changes", .working, .stop, ["change": leaving], { $0.syncing = true }),
            ("Sending 2 changes", .working, .stop, [:], { $0.syncing = true; $0.waiting = 2 }),
            ("Removal pending", .attention, .syncNow, ["change": leaving, "paused": .bool(true)], { _ in }),
            ("Removal pending", .attention, .finishChange, ["change": leaving, "rotationPending": .bool(true)], { $0.problem = SyncFailure(.offline) }),
            ("Removal pending", .attention, .tryAgain, ["change": leaving], { $0.problem = SyncFailure(.offline) }),
            ("Removal pending", .attention, .signIn, ["change": leaving], { $0.needsSignIn = true }),
            ("Removal pending", .attention, .reconnect, ["change": leaving, "unlinked": .bool(true)], { _ in }),
            ("Disconnected. Edits stay here.", .still, .reconnect, ["unlinked": .bool(true), "paused": .bool(true)], { $0.waiting = 1 }),
            ("Signed out. Edits stay here.", .still, .signIn, ["unlinked": .bool(true)], { $0.needsSignIn = true }),
            ("Sync paused", .still, .resume, ["paused": .bool(true)], { $0.problem = SyncFailure(.offline) }),
            ("Sync paused · 4 waiting", .still, .resume, ["paused": .bool(true)], { $0.waiting = 4 }),
            ("Signed out. Edits stay here.", .still, .signIn, [:], { $0.needsSignIn = true; $0.problem = SyncFailure(.offline) }),
            ("Connection lost. Edits stay here.", .still, .tryAgain, [:], { $0.problem = SyncFailure(.offline); $0.needsReview = true }),
            ("Look at who gets your edits", .attention, .reviewRecipients, ["rotationPending": .bool(true)], { $0.needsReview = true; $0.waiting = 1 }),
            ("Finish changing the recovery key", .attention, .finishChange, ["rotationPending": .bool(true)], { $0.waiting = 1 }),
            ("Waiting for Desk", .still, .syncNow, ["owner": .bool(false)], { $0.progress = try self.progress("held"); $0.waiting = 1 }),
            ("Adding Bo's Mac", .waiting, .syncNow, ["change": coming], { $0.waiting = 1 }),
            ("Pending sync · 1", .waiting, .syncNow, ["keyLost": .bool(true)], { $0.waiting = 1; $0.conflicts = conflicts }),
            ("Synced · 2 conflicts to review", .attention, .open("i1"), ["keyLost": .bool(true)], { $0.conflicts = conflicts }),
            ("Make a new recovery key", .attention, .newKey, ["keyLost": .bool(true)], { $0.checked = Date(); $0.justChecked = true }),
            ("Not checked yet", .still, .syncNow, [:], { _ in }),
            ("Synced · just now", .good, .syncNow, [:], { $0.checked = Date(); $0.justChecked = true }),
        ]
        for (text, tone, action, changes, more) in everything {
            let shown = try glance(changes, more)
            XCTAssertEqual(shown.text, text)
            XCTAssertEqual(shown.tone, tone, text)
            XCTAssertEqual(shown.action, action, text)
            XCTAssertEqual(shown.server, changes["retired"] == nil ? "sync.example.com" : nil, text)
            XCTAssertFalse(shown.detail.isEmpty || shown.detail.contains("  "), shown.detail)
        }
    }

    func testEachProblemHasItsOwnWayOn() async throws {
        func shown(_ reason: SyncFailure.Reason, hosted: Bool = false, owner: Bool = true) throws -> SyncGlance {
            try glance(["owner": .bool(owner)].merging(hosted ? ["account": .string("7")] : [:]) { $1 }) { $0.problem = SyncFailure(reason) }
        }
        XCTAssertEqual(try shown(.revoked).action, .separate)
        XCTAssertEqual(try shown(.continuity).action, .separate)
        XCTAssertEqual(try shown(.unverified).text, "Sync paused. Could not verify these changes.")
        XCTAssertEqual(try shown(.unverified).action, .tryAgain)
        // A refused sign-in means one only where there is an account to sign in with.
        XCTAssertEqual(try shown(.authentication, hosted: true).action, .signIn)
        XCTAssertEqual(try shown(.authentication).text, "Sync paused. Could not verify these changes.")
        XCTAssertEqual(try shown(.limit).text, "Sync paused. sync.example.com is full.")
        XCTAssertEqual(try shown(.limit, hosted: true).text, "Sync paused. Formola's server is full.")
        XCTAssertEqual(try shown(.large).text, "Sync paused. Core is too large.")
        XCTAssertEqual(try shown(.waiting, owner: false).text, "Waiting for Desk")
        XCTAssertEqual(try shown(.busy).text, "Sync paused")
        let there = try glance { $0.problem = SyncFailure(.throttled); $0.welcome = Date(timeIntervalSinceNow: 90) }
        XCTAssertTrue(there.detail.hasPrefix("It takes changes again at "))
        let full = try glance(["paused": .bool(true)]) { $0.progress = try self.progress("held") }
        XCTAssertEqual(full.detail, "sync.example.com has no more room until this Mac sends a new encrypted copy. Resume sync so it can.")
        let other = try glance(["account": .string("7")]) {
            $0.needsSignIn = true
            $0.otherAccount = AccountFacts.Identity(id: "8", login: "octo-cy", expires: 0, accounts: "", relay: "")
        }
        XCTAssertEqual(other.text, "Another account is signed in")
        XCTAssertTrue(other.detail.contains("@octo-cy"))
    }

    private func ended(_ purpose: SyncRun.Purpose, _ reason: SyncFailure.Reason?, _ changes: [String: Value]? = [:],
                       _ more: (SyncRun) -> Void = { _ in }) throws -> SyncWords.Ending {
        let run = SyncRun(purpose)
        run.status = try changes.map { try status($0) }
        more(run)
        run.end(reason.map { SyncFailure($0) })
        return try XCTUnwrap(SyncWords.ending(of: run, in: "Core"))
    }

    /// The server has part of it, or gets it later. Nobody may read that nothing changed.
    func testAChangeCutShortSaysWhatIsHalfDone() async throws {
        let leaving: Value = .object(["removes": Self.laptop])
        for reason in [SyncFailure.Reason.cancelled, .offline, .unknown] {
            for purpose in [SyncRun.Purpose.remove, .finish, .newKey] {
                XCTAssertEqual(try ended(purpose, reason, ["change": leaving]).title, "Removal pending")
                XCTAssertEqual(try ended(purpose, reason, ["rotationPending": .bool(true)]).title, "The new key isn't in use yet")
            }
        }
        // Adding fails before anyone was invited, whatever else is on its way.
        let coming: Value = .object(["adds": Self.laptop])
        XCTAssertEqual(try ended(.person("Bo"), .offline, ["change": coming]).title, "Bo was not added")
        // Two of three devices were out already when the third got in the way.
        let partly = try ended(.remove, .offline) { $0.removed = ["Bo's Mac", nil] }
        XCTAssertEqual(partly.title, "Removing didn't finish")
        XCTAssertTrue(partly.detail.hasPrefix("Bo's Mac and one device are out already. Formola couldn't reach the server."), partly.detail)
        XCTAssertTrue(try ended(.remove, .unknown) { $0.removed = ["Bo's Mac"] }.detail.hasPrefix("Bo's Mac is out already. "))
        XCTAssertEqual(try ended(.newKey, .cancelled, ["keyLost": .bool(true)]).detail,
                       "Nobody can open the newest encrypted copy until you make a new key.")
        XCTAssertEqual(try ended(.newKey, .cancelled, ["keyLost": .bool(true)]) { $0.savedKey = true }.detail,
                       "Nobody can open the newest encrypted copy until you make a new key. The key you just saved isn't in use. Delete its file.")
        XCTAssertTrue(try ended(.turnOn, .cancelled).detail.hasPrefix("Your recovery key is saved, but the encrypted copy isn't complete"))
        XCTAssertEqual(try ended(.turnOn, .cancelled, nil).detail, "Nothing was sent. Core is only on this Mac.")
        XCTAssertEqual(try ended(.turnOn, .cancelled, ["retired": .bool(true)]).detail, "Nothing was sent, and sync stays off.")
        XCTAssertEqual(try ended(.end, .unknown).title, "Formola couldn't confirm this")
        XCTAssertEqual(try ended(.recover, nil, nil) { $0.late = true }.detail,
                       "Everything is on this Mac now, but it isn't open. Choose it from your list of workspaces.")
    }

    /// This Mac can't read what it holds, so no sentence may guess.
    func testWhatNobodyCanReadIsNotMadeUp() async throws {
        for purpose in [SyncRun.Purpose.turnOn, .device(for: nil), .person("Bo"), .remove, .finish, .newKey, .end] {
            for reason in [SyncFailure.Reason.cancelled, .offline, .locked, .unknown, .conflict] {
                let ending = try ended(purpose, reason, nil) { $0.isUnclear = true; $0.savedKey = true; $0.removed = ["Bo's Mac"] }
                XCTAssertEqual(ending.title, "Formola couldn't confirm this")
                XCTAssertTrue(ending.detail.hasPrefix("Bo's Mac is out already. "), ending.detail)
                XCTAssertTrue(ending.detail.hasSuffix("Formola can't tell yet how far this got. Keep the file of the key you just saved until it can."), ending.detail)
                XCTAssertFalse(ending.detail.contains("Nothing changed"), ending.detail)
            }
        }
        XCTAssertEqual(try ended(.end, .cancelled, nil) { $0.isUnclear = true }.detail, "Formola can't tell yet how far this got.")
    }

    func testAnAccountIsNamedOnlyWhereOneMatters() async throws {
        let away = try ended(.remove, .authentication) { $0.hosted = true; $0.signedOut = true }
        XCTAssertEqual(away.detail, "Your sign-in on this Mac ended, so nothing was done. Sign in again, then go on.")
        let other = try ended(.remove, .authentication) { $0.hosted = true }
        XCTAssertTrue(other.detail.hasPrefix("This belongs to a different account"))
        let own = try ended(.turnOn, .authentication)
        XCTAssertTrue(own.detail.hasPrefix("The server didn't accept that. Codes work once"), own.detail)
        XCTAssertTrue(try ended(.turnOn, .limit) { $0.hosted = true }.detail.contains("An account can have two workspaces"))
        XCTAssertFalse(try ended(.turnOn, .limit).detail.contains("account"))
    }

    /// A change to the group that isn't finished shows on the device it is about.
    func testDevicesOnTheirWayInAndOut() async throws {
        let coming: Value = .object(["device": .string("d3"), "person": .string("p1"), "label": .string("Laptop"), "owner": .bool(false)])
        let calm = try status()
        XCTAssertEqual(calm.everyone.map(\.device), ["d1", "d2"])
        XCTAssertFalse(calm.everyone.contains { calm.isComing($0.device) || calm.isLeaving($0.device) })
        let adding = try status(["change": .object(["adds": coming])])
        XCTAssertEqual(adding.everyone.map(\.device), ["d1", "d2", "d3"])
        XCTAssertEqual(adding.everyone.map { adding.isComing($0.device) }, [false, false, true])
        let removing = try status(["change": .object(["removes": Self.laptop])])
        XCTAssertEqual(removing.everyone.map(\.device), ["d1", "d2"])
        XCTAssertEqual(removing.everyone.map { removing.isLeaving($0.device) }, [false, true])
    }

    /// What someone reads before this Mac goes on alone depends on what it is in the group.
    func testLeavingSaysWhatItCosts() async throws {
        let keys = "Old issues keep their keys, and new ones get a longer key."
        XCTAssertEqual(SyncWords.leaving(try status(["publishedGeneration": .integer(0)])),
                       "Everything here stays, and nothing was shared. You can turn on sync again later. \(keys)")
        XCTAssertEqual(SyncWords.leaving(try status()),
                       "Everything here stays, sent or not. This Mac gets no more changes. Only it can add and remove devices, so nobody can do that afterwards. \(keys)")
        XCTAssertEqual(SyncWords.leaving(try status(["owner": .bool(false)])),
                       "Everything here stays, sent or not. This Mac gets no more changes, and coming back needs a new invitation. \(keys)")
        XCTAssertEqual(SyncWords.leaving(nil),
                       "Everything here stays, sent or not. This Mac gets no more changes, and coming back needs a new invitation. If sync was turned on here, nobody can add or remove devices afterwards. \(keys)")
    }

    func testPrivacySaysWhoHasTheKeyAndTheIssues() async throws {
        let use = "opens the last encrypted copy if every device is lost."
        let locked = SyncModel.State.blocked(SyncFailure(.locked))
        let states: [(SyncModel.State, String, String)] = [
            (.unavailable, "This build can't sync, so there is no encrypted copy to open.", "Only this Mac."),
            (.off, "You save one when you turn on sync. It \(use)", "Only this Mac."),
            (.halted, "You save one when you turn on sync. It \(use)", "Only this Mac."),
            (.on(try status(["publishedGeneration": .integer(0)])), "You saved it, but there is no complete encrypted copy to open yet.", "Only this Mac."),
            (.on(try status()), "The key you saved \(use)", "Desk and Bo's Mac."),
            (.on(try status(["rotationPending": .bool(true)])), "The new key you saved isn't in use yet. Keep both files until it is.", "Desk and Bo's Mac."),
            (.on(try status(["keyLost": .bool(true)])), "The file of the current key is lost. Make a new one.", "Desk and Bo's Mac."),
            (.on(try status(["owner": .bool(false)])), "Whoever turned on sync saved it, on Desk. It \(use)", "Desk and Bo's Mac."),
            (.on(try status(["retired": .bool(true)])), "You save one when you turn on sync. It \(use)",
             "Only this Mac gets changes now. Other devices keep the copy they had."),
            (locked, "Formola needs its keys from your keychain. Unlock it, then try again.",
             "Formola needs its keys from your keychain. Unlock it, then try again."),
        ]
        for (state, key, devices) in states {
            XCTAssertEqual(SyncWords.keeper(state), key)
            XCTAssertEqual(SyncWords.readers(state), devices)
        }
        XCTAssertTrue(SyncWords.key("Core", hosted: true).hasSuffix("You also sign in with the account that owns it."))
        XCTAssertTrue(SyncWords.key("Core", hosted: false).hasSuffix("You also need a code from whoever runs the server."))
    }

    /// Every way a run can end reads as a sentence, whatever it was about.
    func testEveryEndingIsComplete() async throws {
        let reasons: [SyncFailure.Reason] = [
            .authentication, .cancelled, .conflict, .continuity, .crypto, .domain, .expired, .incompatible, .invalid, .limit, .offline,
            .paused, .review, .revoked, .storage, .throttled, .unknown, .untrusted, .unverified, .busy, .waiting, .large, .locked,
            .unavailable, .present, .kit, .kitExists, .kitPlace]
        let purposes: [SyncRun.Purpose] = [
            .turnOn, .device(for: nil), .device(for: "Bo"), .person("Bo"), .remove, .recipients, .finish, .newKey, .checkKey, .updateKey, .end, .join, .recover, .signIn]
        for purpose in purposes {
            for reason in reasons.map(Optional.some) + [nil] {
                for hosted in [true, false] {
                    for saved in [true, false] {
                        let ending = try ended(purpose, reason) { $0.hosted = hosted; $0.savedKey = saved }
                        XCTAssertFalse(ending.title.isEmpty || ending.title.hasSuffix("."), ending.title)
                        XCTAssertTrue(ending.detail.hasSuffix("."), ending.detail)
                        XCTAssertFalse(ending.detail.contains("  ") || ending.detail.contains(".."), ending.detail)
                        XCTAssertFalse(ending.title.contains("\u{2014}") || ending.detail.contains("\u{2014}"), ending.detail)
                    }
                }
            }
        }
    }

    func testRefusalsOfTheWorker() async throws {
        func read(_ text: String) throws -> SyncFailure { try JSONDecoder().decode(SyncFailure.self, from: Data(text.utf8)) }
        XCTAssertEqual(try read(#"{"error":"throttled","seconds":30}"#), SyncFailure(.throttled, seconds: 30))
        XCTAssertEqual(try read(#"{"error":"throttled","seconds":0}"#), SyncFailure(.throttled))
        XCTAssertEqual(try read(#"{"error":"throttled","seconds":18446744073709551615}"#), SyncFailure(.throttled, seconds: 86_400))
        XCTAssertEqual(try read(#"{"error":"domain","code":"busy"}"#).reason, .busy)
        XCTAssertEqual(try read(#"{"error":"domain","code":"storage"}"#).reason, .storage)
        XCTAssertEqual(try read(#"{"error":"domain","code":"denied"}"#).reason, .domain)
        XCTAssertEqual(try read(#"{"error":"unverified"}"#).reason, .unverified)
        XCTAssertEqual(try read(#"{"error":"something new"}"#).reason, .incompatible)
    }

    /// What can be over by itself is asked again by itself. An edit alone repairs no
    /// certificate and unlocks no keychain.
    func testWhatIsTriedAgainByItself() async throws {
        for reason in [SyncFailure.Reason.offline, .throttled, .limit, .busy, .waiting, .unknown] {
            XCTAssertTrue(SyncFailure(reason).mayPass(at: .commit), "\(reason)")
        }
        for reason in [SyncFailure.Reason.untrusted, .incompatible, .locked, .unavailable] {
            XCTAssertFalse(SyncFailure(reason).mayPass(at: .commit), "\(reason)")
            XCTAssertTrue(SyncFailure(reason).mayPass(at: .focus), "\(reason)")
        }
        for reason in [SyncFailure.Reason.revoked, .continuity, .unverified, .crypto, .authentication] {
            XCTAssertFalse(SyncFailure(reason).mayPass(at: .reconnect), "\(reason)")
        }
    }

    func testTimesAndNames() async throws {
        XCTAssertEqual([1, 60, 90, 5_399, 5_400, 86_400].map(SyncWords.span),
                       ["1 second", "60 seconds", "2 minutes", "90 minutes", "2 hours", "24 hours"])
        XCTAssertEqual(SyncWords.grouped("0123456789ab"), "0123 4567 89ab")
        XCTAssertEqual(SyncWords.grouped("01234"), "0123 4")
        XCTAssertEqual(SyncWords.spelled("01a"), "0 1 a")
        XCTAssertEqual(SyncWords.server("https://sync.example.com:8443", hosted: false), "sync.example.com")
    }
}
