import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess

/// What the status line and the last page of a run say. No worker and no server. XCTest on
/// Linux finds tests of the main actor only when they are `async`.
@MainActor
final class SyncWordsTests: XCTestCase {
    private static func device(_ id: String, _ label: String?, owner: Bool = false) -> Value {
        let named: [String: Value] = label.map { ["label": .string($0)] } ?? [:]
        return .object(named.merging(["device": .string(id), "person": .string("p" + id), "owner": .bool(owner)]) { $1 })
    }
    private static let desk = device("d1", "Desk", owner: true), laptop = device("d2", "Bo's Mac")
    private static let second = device("d3", "Bo's iMac"), nameless = device("d3", nil)
    private static func group(_ members: Value...) -> [String: Value] { ["members": .array(members)] }

    private static let leaving: Value = .object(["removes": .array([laptop])]), coming: Value = .object(["adds": laptop])

    /// A workspace on a server of its own, as its owner's Mac sees it. A device or a key on
    /// its way always comes with a new copy.
    private func status(_ changes: [String: Value] = [:]) throws -> SyncStatus {
        let isChanging = changes["change"] != nil || changes["rotationPending"] == .bool(true)
        let usual: [String: Value] = [
            "handle": .string("aa"), "origin": .string("https://sync.example.com"), "owner": .bool(true), "paused": .bool(false),
            "unlinked": .bool(false), "retired": .bool(false), "preparedAppend": .bool(false), "checkpointPending": .bool(isChanging),
            "rotationPending": .bool(false), "stopped": .bool(false), "keyLost": .bool(false), "keyVersion": .integer(1),
            "members": .array([Self.desk, Self.laptop]), "pending": .integer(0), "publishedGeneration": .integer(3)]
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
        let (leaving, coming) = (Self.leaving, Self.coming)
        let conflicts = SyncStatus.Conflicts(total: 2, first: [.init(issue: "i1", key: "COR-1")])
        let everything: [(String, SyncGlance.Tone, SyncGlance.Action?, [String: Value], (inout SyncFacts) throws -> Void)] = [
            ("On this Mac", .quiet, .turnOn, ["retired": .bool(true)], { $0.waiting = 3 }),
            ("Sending the encrypted copy", .working, nil, ["change": leaving], { $0.alone = "Sending the encrypted copy" }),
            ("Finish turning on sync", .attention, .finishSetUp, ["publishedGeneration": .integer(0)], { $0.syncing = true }),
            ("Checking changes", .working, .stop, ["change": leaving], { $0.syncing = true }),
            ("Sending 2 changes", .working, .stop, [:], { $0.syncing = true; $0.waiting = 2 }),
            ("sync.example.com doesn't know Core any more", .attention, .turnOff, ["change": leaving], { $0.problem = SyncFailure(.revoked) }),
            ("Sync paused. sync.example.com has an older copy.", .attention, .turnOff, ["change": leaving, "stopped": .bool(true)],
             { $0.problem = SyncFailure(.continuity) }),
            ("sync.example.com doesn't know Core any more", .attention, .turnOff, ["change": leaving, "paused": .bool(true)], { $0.problem = SyncFailure(.revoked) }),
            ("Sync paused. sync.example.com has an older copy.", .attention, .turnOff, ["unlinked": .bool(true)], { $0.problem = SyncFailure(.continuity) }),
            ("This Mac can't sync Core any more", .attention, .separate, ["owner": .bool(false), "unlinked": .bool(true)],
             { $0.problem = SyncFailure(.revoked) }),
            ("Signed out. Edits stay here.", .still, .signIn, ["change": leaving], { $0.needsSignIn = true; $0.problem = SyncFailure(.revoked) }),
            ("Taking a change back", .attention, .syncNow, ["change": leaving, "stopped": .bool(true)], { _ in }),
            ("Taking a change back", .attention, .tryAgain, ["rotationPending": .bool(true), "stopped": .bool(true)], { $0.problem = SyncFailure(.offline) }),
            ("Taking a change back", .attention, .signIn, ["change": coming, "stopped": .bool(true)], { $0.needsSignIn = true }),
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
        // Whoever turned sync on can turn it off here. Everyone else can only leave.
        for (reason, why) in [(SyncFailure.Reason.revoked, "lost its data, or sync was turned off there"), (.continuity, "came back from a backup")] {
            let own = try shown(reason)
            XCTAssertEqual(own.action, .turnOff)
            XCTAssertTrue(own.detail.contains(why), own.detail)
            XCTAssertTrue(own.detail.hasSuffix("Everything on this Mac stays. Turn off sync here, then turn it on again and invite your other devices."), own.detail)
            let other = try shown(reason, owner: false)
            XCTAssertEqual(other.action, .separate)
            XCTAssertTrue(other.detail.hasSuffix("Keep it as a workspace of your own, and do that before you use a new invitation."), other.detail)
        }
        // A break without a time is no fault of anyone's, and Formola doesn't ask again at once.
        XCTAssertEqual(try glance { $0.problem = SyncFailure(.throttled); $0.waiting = 1 }.detail,
                       "Formola tries again later, with your next change. 1 change waits here.")
        let waits = " Sync is paused, so that waits until you say so."
        XCTAssertTrue(try glance(["change": Self.leaving, "paused": .bool(true)]).detail.hasSuffix(waits))
        XCTAssertFalse(try glance(["change": Self.leaving, "paused": .bool(true)]) { $0.needsSignIn = true }.detail.contains(waits))
        // Whatever matters more, someone who pressed a button hears why it did nothing.
        let silent = " Formola couldn't reach the server. Check the address and your connection."
        for changes in [["paused": Value.bool(true)], ["unlinked": .bool(true)], ["change": Self.leaving]] {
            let shown = try glance(changes) { $0.problem = SyncFailure(.offline) }.detail
            XCTAssertTrue(shown.hasSuffix(silent), shown)
            XCTAssertFalse(try glance(changes).detail.contains("reach the server"))
            let refused = try glance(changes) { $0.problem = SyncFailure(.authentication) }.detail
            XCTAssertTrue(refused.hasSuffix(" Formola couldn't verify what the server sent, so it changed nothing."), refused)
            let account = try glance(changes.merging(["account": .string("7")]) { $1 }) { $0.problem = SyncFailure(.expired) }.detail
            XCTAssertTrue(account.hasSuffix(" Formola's server didn't accept this Mac's sign-in."), account)
        }
        XCTAssertEqual(try glance(["change": Self.leaving, "account": .string("7")]) { $0.problem = SyncFailure(.authentication) }.action, .signIn)
        // Everyone who leaves is named.
        let every = Self.group(Self.desk, Self.laptop, Self.second)
        XCTAssertEqual(try glance(every.merging(["change": .object(["removes": .array([Self.laptop, Self.second])])]) { $1 }).detail,
                       "Bo's Mac and Bo's iMac may still read new changes until Formola finishes this with sync.example.com.")
        XCTAssertTrue(try glance(["change": .object(["removes": .array([Self.laptop, Self.nameless])])]).detail.hasPrefix("2 devices may still read"))
        // A saved key can't go on without its server, so that comes first.
        let half: [String: Value] = ["change": Self.leaving, "rotationPending": .bool(true)]
        XCTAssertEqual(try glance(half).action, .finishChange)
        XCTAssertEqual(try glance(half) { $0.needsSignIn = true }.action, .signIn)
        XCTAssertEqual(try glance(half.merging(["unlinked": .bool(true)]) { $1 }).action, .reconnect)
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
        run.targets = ["d2"]
        more(run)
        run.end(reason.map { SyncFailure($0) })
        return try XCTUnwrap(SyncWords.ending(of: run, in: "Core"))
    }

    /// The server has part of it, or gets it later. Nobody may read that nothing changed.
    func testAChangeCutShortSaysWhatIsHalfDone() async throws {
        for reason in [SyncFailure.Reason.cancelled, .offline, .unknown] {
            for purpose in [SyncRun.Purpose.remove, .finish] {
                XCTAssertEqual(try ended(purpose, reason, ["change": Self.leaving]).title, "Removal pending")
            }
            for purpose in [SyncRun.Purpose.remove, .finish, .newKey] {
                let ending = try ended(purpose, reason, ["rotationPending": .bool(true)]) { $0.savedKey = true }
                XCTAssertEqual(ending.title, "The new key isn't in use yet")
            }
            XCTAssertEqual(try ended(.person("Bo"), reason, ["change": Self.coming]) { $0.invited = true }.title, "Not finished yet")
        }
        // The page names what got in the way, unless the rest of it says so.
        let silent = " Formola couldn't reach the server. Check the address and your connection."
        let both: [String: Value] = ["change": Self.leaving, "rotationPending": .bool(true)]
        let until = "Until you choose Finish, Bo's Mac may still read new changes."
        XCTAssertEqual(try ended(.finish, .offline, both).detail, "\(until)\(silent) The new key is saved, so keep its file.")
        XCTAssertEqual(try ended(.finish, .cancelled, both).detail, "\(until) The new key is saved, so keep its file.")
        XCTAssertEqual(try ended(.newKey, .offline, ["rotationPending": .bool(true)]) { $0.savedKey = true }.detail,
                       "The new key is saved, but sync.example.com doesn't have the copy it opens yet.\(silent) Keep both files, then choose Finish.")
        XCTAssertTrue(try ended(.person("Bo"), .offline, ["change": Self.coming]) { $0.invited = true }.detail.hasPrefix("Bo's Mac is still being added.\(silent) "))
        // Everyone who leaves with them is named.
        let two: [String: Value] = ["change": .object(["removes": .array([Self.laptop, Self.second])])]
        XCTAssertTrue(try ended(.remove, .cancelled, two).detail.hasPrefix("Bo's Mac and Bo's iMac may still read new changes"))
        // The first try had no new key with it, and this one never got to make it.
        let goes = "Bo's Mac may still read new changes until Formola finishes this with sync.example.com."
        XCTAssertEqual(try ended(.remove, .offline, ["change": Self.leaving]).detail, goes + silent)
        XCTAssertEqual(try ended(.remove, .offline, ["change": Self.leaving]) { $0.newKey = true }.detail,
                       "\(goes)\(silent) The recovery key stays the same, so replace it afterwards.")
        // An earlier try got one of the two out, and nobody had heard of it.
        let all = try status(Self.group(Self.desk, Self.laptop, Self.nameless))
        let partly = try ended(.remove, .offline, Self.group(Self.desk, Self.nameless)) { ($0.before, $0.targets) = (all, ["d2", "d3"]) }
        XCTAssertEqual(partly, SyncWords.Ending(title: "Removing didn't finish", detail: "Bo's Mac is out already.\(silent)"))
        XCTAssertTrue(try ended(.remove, .unknown, Self.group(Self.desk, Self.nameless)) { ($0.before, $0.targets, $0.newKey) = (all, ["d2", "d3"], true) }
            .detail.hasPrefix("Bo's Mac is out already, but the recovery key wasn't replaced. "))
        XCTAssertEqual(try ended(.newKey, .cancelled, ["keyLost": .bool(true)]).detail,
                       "Nobody can open the newest encrypted copy until you make a new key.")
        XCTAssertEqual(try ended(.newKey, .cancelled, ["keyLost": .bool(true)]) { $0.savedKey = true }.detail,
                       "Nobody can open the newest encrypted copy until you make a new key. The key you just saved isn't in use. Delete its file.")
        XCTAssertTrue(try ended(.turnOn, .cancelled).detail.hasPrefix("Your recovery key is saved, but the encrypted copy isn't complete"))
        XCTAssertEqual(try ended(.turnOn, .cancelled, nil).detail, "Nothing was sent. Core is only on this Mac.")
        XCTAssertEqual(try ended(.turnOn, .cancelled, ["retired": .bool(true)]).detail, "Nothing was sent, and sync stays off.")
        XCTAssertEqual(try ended(.recipients, .domain).detail, "Something was written on this Mac meanwhile, so nothing was sent. Look at who gets it again.")
        XCTAssertEqual(try ended(.end, .unknown).title, "Formola couldn't confirm this")
        // Only an answer of its server ends a group. Without one there is another way out.
        let alone = " If that server is gone for good, leave with your own copy instead."
        for reason in [SyncFailure.Reason.offline, .untrusted, .incompatible, .revoked] {
            XCTAssertEqual(try ended(.end, reason).title, "Sync is still on")
            XCTAssertTrue(try ended(.end, reason) { $0.end(SyncFailure(reason)); XCTAssertTrue($0.isCutOff) }.detail.hasSuffix(alone), "\(reason)")
        }
        for reason in [SyncFailure.Reason.throttled, .cancelled, .busy, .unknown] {
            XCTAssertFalse(try ended(.end, reason) { $0.end(SyncFailure(reason)); XCTAssertFalse($0.isCutOff) }.detail.contains(alone), "\(reason)")
        }
        for purpose in [SyncRun.Purpose.remove, .finish, .newKey, .person("Cy")] {
            _ = try ended(purpose, .offline) { $0.end(SyncFailure(.offline)); XCTAssertFalse($0.isCutOff) }
        }
        XCTAssertEqual(try ended(.recover, nil, nil) { $0.late = true }.detail,
                       "Everything is on this Mac now, but it isn't open. Choose it from your list of workspaces.")
    }

    /// A second change has to wait for the first. It isn't done later by itself, so the
    /// page says what stands in front of it and that someone has to ask again.
    func testAChangeBehindAnotherSaysWhatStandsInFront() async throws {
        let later = "Try this again once that is finished."
        let cy: (SyncRun) -> Void = { $0.targets = ["d1"] }
        XCTAssertEqual(try ended(.remove, .conflict, ["change": Self.leaving], cy),
                       SyncWords.Ending(title: "Desk wasn't removed", detail: "Formola is still removing Bo's Mac. \(later)"))
        XCTAssertEqual(try ended(.remove, .offline, ["change": Self.coming]) { $0.targets = ["d1", "d2"] },
                       SyncWords.Ending(title: "Desk and Bo's Mac weren't removed",
                                        detail: "Formola is still adding Bo's Mac. Formola couldn't reach the server. Check the address and your connection. \(later)"))
        XCTAssertEqual(try ended(.person("Cy"), .cancelled, ["change": Self.leaving]),
                       SyncWords.Ending(title: "Cy was not added", detail: "Formola is still removing Bo's Mac. \(later)"))
        XCTAssertEqual(try ended(.device(for: nil), .conflict, ["change": Self.coming]),
                       SyncWords.Ending(title: "No device was added", detail: "Formola is still adding Bo's Mac. \(later)"))
        for saved in [false, true] {
            XCTAssertEqual(try ended(.newKey, .conflict, ["change": Self.leaving]) { $0.savedKey = saved }.title, "No new key was made")
        }
        XCTAssertEqual(try ended(.newKey, .cancelled, ["rotationPending": .bool(true)]).title, "No new key was made")
        XCTAssertEqual(try ended(.newKey, .conflict, ["checkpointPending": .bool(true)]).detail, "Formola is still sending a new encrypted copy. \(later)")
        // A key someone saved earlier waits for them.
        XCTAssertEqual(try ended(.device(for: nil), .conflict, ["rotationPending": .bool(true)]),
                       SyncWords.Ending(title: "No device was added",
                                        detail: "The new recovery key you saved isn't in use yet. Choose Finish first, then try this again."))
        // So does one that someone took back, even if it is the same again.
        let unsure = "sync.example.com hasn't said yet whether it had the change you stopped."
        for changes in [["change": Self.leaving], ["rotationPending": .bool(true)]] {
            XCTAssertEqual(try ended(.remove, .unknown, changes.merging(["stopped": .bool(true)]) { $1 }),
                           SyncWords.Ending(title: "Bo's Mac wasn't removed", detail: "\(unsure) \(later)"))
        }
        // What this Mac can't read stands in front of nothing, and signing in comes first.
        XCTAssertEqual(try ended(.remove, .unknown, ["change": Self.leaving]) { cy($0); $0.isUnclear = true }.title, "Formola couldn't confirm this")
        XCTAssertTrue(try ended(.remove, .authentication, ["change": Self.leaving]) { cy($0); ($0.hosted, $0.signedOut) = (true, true) }
            .detail.hasPrefix("Your sign-in on this Mac ended"))
    }

    /// Stop asks for the change back. Only the server knows whether that came in time.
    func testAStoppedChangeWaitsForTheServersWord() async throws {
        let stopped: (String, Value) -> [String: Value] = { [$0: $1, "stopped": .bool(true)] }
        // The last request can fail in the very moment someone stops.
        for reason in [SyncFailure.Reason.cancelled, .offline] {
            XCTAssertEqual(try ended(.remove, reason, stopped("change", Self.leaving)) { $0.stop() },
                           SyncWords.Ending(title: "Stopped", detail: "Formola stops removing Bo's Mac as soon as sync.example.com answers. If the server has the change already, Formola finishes it and tells you."))
        }
        XCTAssertEqual(try ended(.newKey, .cancelled, stopped("rotationPending", .bool(true))) { $0.savedKey = true; $0.stop() }.detail,
                       "Formola drops the new recovery key as soon as sync.example.com answers. If the server has the change already, it needs the new key you saved, so keep that file until then.")
        XCTAssertTrue(try ended(.person("Bo"), .cancelled, stopped("change", .object(["adds": Self.nameless]))) { $0.invited = true; $0.stop() }
            .detail.hasPrefix("Formola stops adding that device as soon as"))
        // Nobody follows how it ends, so the list of issues says it.
        let old: [String: Value] = ["rotationPending": .bool(true)], alone = Self.group(Self.desk)
        let two = ["change": Value.object(["removes": .array([Self.laptop, Self.second])])], everyone = Self.group(Self.desk, Self.laptop, Self.second)
        let news: [([String: Value], [String: Value], String?)] = [
            (["change": Self.leaving], alone, "Bo's Mac was removed."),
            (["change": Self.leaving], [:], "Bo's Mac wasn't removed. Remove it again."),
            (["change": Self.coming], [:], "Bo's Mac was added."),
            (["change": Self.coming], alone, "Bo's Mac wasn't added. Invite it again."),
            (stopped("change", Self.leaving), alone, "Bo's Mac was removed after all. The server had that already."),
            (stopped("change", Self.leaving), [:], "Bo's Mac wasn't removed."),
            (stopped("change", Self.coming), [:], "Bo's Mac was added after all. The server had that already."),
            (stopped("change", Self.coming), alone, "Bo's Mac wasn't added."),
            (old, [:], "The new recovery key you saved opens nothing. Delete its file."),
            (old.merging(["change": Self.leaving]) { $1 }, [:], "Bo's Mac wasn't removed. Remove it again. The new recovery key you saved opens nothing. Delete its file."),
            (two, alone, "Bo's Mac and Bo's iMac were removed."),
            (two, everyone, "Bo's Mac and Bo's iMac weren't removed. Remove them again."),
            (two, Self.group(Self.desk, Self.second), "Bo's Mac and Bo's iMac weren't removed. Remove them again."),
            (stopped("change", .object(["removes": .array([Self.laptop, Self.nameless])])), alone, "2 devices were removed after all. The server had that already."),
            // Something else waits by now, and the earlier change is just as over.
            (["change": Self.coming], alone.merging(["change": Self.leaving]) { $1 }, "Bo's Mac wasn't added. Invite it again."),
            (["change": Self.leaving], alone.merging(old) { $1 }, "Bo's Mac was removed."),
            (stopped("change", Self.leaving).merging(old) { $1 }, old,
             "Bo's Mac wasn't removed. The new recovery key you saved opens nothing. Delete its file."),
            (old.merging(["change": Self.leaving]) { $1 }, ["checkpointPending": .bool(true)],
             "Bo's Mac wasn't removed. Remove it again. The new recovery key you saved opens nothing. Delete its file."),
            (old, ["keyLost": .bool(true)], nil),
            (old.merging(["keyLost": .bool(true)]) { $1 }, ["keyLost": .bool(true)], "The new recovery key you saved opens nothing. Delete its file."),
            (old, ["keyVersion": .integer(2)], nil),
            (old, old, nil),
            (["change": Self.leaving], ["change": Self.leaving], nil),
            (["change": Self.leaving], ["retired": .bool(true)], nil),
            (["checkpointPending": .bool(true)], [:], nil),
            ([:], [:], nil),
        ]
        for (before, after, text) in news { XCTAssertEqual(SyncWords.settled(try status(before), try status(after)), text) }
        XCTAssertEqual(SyncWords.settled(try status(old.merging(["change": Self.leaving]) { $1 }), try status(alone), lostKey: true), "Bo's Mac was removed.")
    }

    /// The last answer of a run can get lost after everything it was for has happened.
    func testWhatThisMacHoldsCountsMoreThanALostAnswer() async throws {
        let alone = Self.group(Self.desk)
        let isMet: (SyncRun.Purpose, [String: Value]?, [String: Value], (SyncRun) -> Void) throws -> Bool = { purpose, before, after, more in
            let run = SyncRun(purpose)
            (run.before, run.status, run.targets) = (try before.map { try self.status($0) }, try self.status(after), ["d2"])
            more(run)
            return run.isMet
        }
        let second: [String: Value] = ["keyVersion": .integer(2)], waits: [String: Value] = ["checkpointPending": .bool(true)]
        let cases: [(SyncRun.Purpose, [String: Value]?, [String: Value], Bool)] = [
            (.turnOn, nil, [:], true), (.turnOn, nil, ["publishedGeneration": .integer(0)], false), (.turnOn, [:], ["retired": .bool(true)], false),
            (.device(for: nil), alone, [:], true), (.person("Bo"), alone, alone, false), (.person("Bo"), [:], [:], false),
            (.person("Bo"), alone.merging(["change": Self.coming]) { $1 }, [:], false),
            (.remove, [:], alone, true), (.remove, [:], [:], false), (.remove, [:], alone.merging(waits) { $1 }, false),
            (.newKey, [:], second, true), (.newKey, [:], [:], false), (.newKey, [:], second.merging(["keyLost": .bool(true)]) { $1 }, false),
            (.newKey, second, second.merging(["rotationPending": .bool(true)]) { $1 }, false),
            (.finish, ["change": Self.leaving], alone.merging(["publishedGeneration": .integer(4)]) { $1 }, true),
            (.finish, ["change": Self.leaving], [:], false),
            (.end, [:], ["retired": .bool(true)], true), (.end, [:], [:], false),
            (.updateKey, [:], [:], false), (.recipients, [:], [:], false), (.quiet, [:], [:], false),
        ]
        for (purpose, before, after, met) in cases {
            XCTAssertEqual(try isMet(purpose, before, after) { _ in }, met, "\(purpose) \(after)")
            XCTAssertFalse(try isMet(purpose, before, after) { $0.isUnclear = true }, "\(purpose)")
        }
        // The device is out, but the new key that should go with it isn't in use.
        XCTAssertFalse(try isMet(.remove, [:], alone) { $0.newKey = true })
        XCTAssertTrue(try isMet(.remove, [:], alone.merging(second) { $1 }) { $0.newKey = true })
    }

    /// Whoever follows a run reads there how the change it was for ended. Nobody hears it twice.
    func testARunTellsHowItsOwnChangeEnded() async throws {
        let key: [String: Value] = ["rotationPending": .bool(true)]
        let (leaves, comes) = (["change": Self.leaving], ["change": Self.coming])
        let cases: [(SyncRun.Purpose, [String: Value], Bool)] = [
            (.finish, leaves, true), (.finish, key, true), (.end, leaves, false), (.end, comes, false),
            (.newKey, key, true), (.newKey, leaves, false),
            (.remove, leaves, true), (.remove, comes, false), (.remove, key, false),
            (.person("Cy"), leaves, false), (.person("Cy"), comes, false), (.quiet, leaves, false),
        ]
        for (purpose, earlier, itsOwn) in cases {
            let run = SyncRun(purpose)
            run.targets = ["d2"]
            XCTAssertEqual(run.isAbout(try status(earlier)), itsOwn, "\(purpose) \(earlier)")
        }
        let other = SyncRun(.remove)
        other.targets = ["d3"]
        XCTAssertFalse(other.isAbout(try status(leaves)))
        // Its page names only those it was asked to remove.
        let two = try status(["change": .object(["removes": .array([Self.laptop, Self.second])])])
        XCTAssertFalse(other.isAbout(two))
        other.targets = ["d1", "d2", "d3"]
        XCTAssertTrue(other.isAbout(two))
    }

    /// The worker's own thread often wakes only after the window is gone.
    func testAnAnswerCountsWhenTheWindowClosesRightAfterIt() async throws {
        let queue = DispatchQueue(label: "la.formo.tests.answer")
        for _ in 0..<20 {
            let run = SyncRun(.recipients)
            let asking = Task { await run.perform(on: queue) { $0.confirm([], unsent: 1) } }
            while !run.isAsking { try await Task.sleep(for: .milliseconds(1)) }
            run.answer(.yes)
            run.leave()
            let agreed = try await asking.value.get()
            XCTAssertTrue(agreed)
            XCTAssertTrue(run.isLeft)
        }
        // A question nobody answered ends with its window.
        let run = SyncRun(.recipients)
        let asking = Task { await run.perform(on: queue) { $0.confirm([], unsent: 1) } }
        while !run.isAsking { try await Task.sleep(for: .milliseconds(1)) }
        run.leave()
        let agreed = try await asking.value.get()
        XCTAssertFalse(agreed)
    }

    /// Someone was told to keep two files, or that a device may still read along.
    func testWhatWaitedIsNamedOnceItIsOver() async throws {
        func finished(_ before: [String: Value], _ after: [String: Value] = [:]) throws -> SyncWords.Ending {
            try ended(.finish, nil, after) { $0.before = try? self.status(before) }
        }
        let alone = Self.group(Self.desk), fresh: [String: Value] = ["keyVersion": .integer(2)]
        let waits: [String: Value] = ["rotationPending": .bool(true)], both = waits.merging(["change": Self.leaving]) { $1 }
        let old = "Any earlier one opens only copies made before now. Delete its file."
        XCTAssertEqual(try finished([:]).title, "Finished")
        XCTAssertEqual(try finished(["change": Self.leaving], alone).title, "Bo's Mac was removed")
        XCTAssertEqual(try finished(["change": Self.coming]).title, "Bo's Mac was added")
        XCTAssertEqual(try finished(waits, fresh), try ended(.newKey, nil))
        XCTAssertEqual(try finished(waits, fresh), SyncWords.Ending(title: "The new recovery key is in use", detail: old))
        XCTAssertEqual(try finished(both, alone.merging(fresh) { $1 }),
                       SyncWords.Ending(title: "Bo's Mac was removed", detail: "The new recovery key is in use. \(old)"))
        // It came to something else than what had waited.
        XCTAssertEqual(try finished(["change": Self.leaving]).title, "Finished")
        XCTAssertEqual(try finished(["change": Self.coming], alone).title, "Finished")
        XCTAssertEqual(try finished(waits), SyncWords.Ending(title: "Finished", detail: "The new recovery key you saved opens nothing. Delete its file."))
    }

    /// Who is out, and which file of a key counts from now on, also for someone who closed
    /// the window and gets one message.
    func testWhoLeftAndWithWhichKey() async throws {
        let alone = Self.group(Self.desk), three = Self.group(Self.desk, Self.laptop, Self.second)
        let one = "It can't read what is written from now on. The copy it already has stays there until someone deletes it."
        let several = "They can't read what is written from now on. The copies they already have stay there until someone deletes them."
        let key = "The new recovery key is in use. Any earlier one opens only copies made before now. Delete its file."
        func removed(_ before: [String: Value], _ after: [String: Value], _ reason: SyncFailure.Reason? = nil,
                     _ more: (SyncRun) -> Void = { _ in }) throws -> (SyncWords.Ending, String?) {
            let run = SyncRun(.remove)
            (run.before, run.status) = (try status(before), try status(after))
            (run.targets, run.newKey) = (["d2", "d3"], true)
            more(run)
            run.end(reason.map { SyncFailure($0) })
            return (try XCTUnwrap(SyncWords.ending(of: run, in: "Core")), SyncWords.message(of: run, in: "Core"))
        }
        let plain = try removed([:], alone) { $0.newKey = false }
        XCTAssertEqual(plain.0, SyncWords.Ending(title: "Bo's Mac was removed", detail: one))
        XCTAssertEqual(plain.1, "Bo's Mac was removed.")
        let second: [String: Value] = ["keyVersion": .integer(2)]
        let both = try removed(three, alone.merging(second) { $1 })
        XCTAssertEqual(both.0, SyncWords.Ending(title: "Bo's Mac and Bo's iMac were removed", detail: "\(several) \(key)"))
        XCTAssertEqual(both.1, "Bo's Mac and Bo's iMac were removed. \(key)")
        // Someone else who is out by now is no part of it.
        let their = try removed(three, alone) { ($0.targets, $0.newKey) = (["d2"], false) }
        XCTAssertEqual(their.0.title, "Bo's Mac was removed")
        // They were out already, and the new key never came to be.
        let known = "If they may have it, make a new one."
        let given = try removed([:], alone, .cancelled)
        XCTAssertEqual(given.0, SyncWords.Ending(title: "Bo's Mac was removed",
                                                 detail: "The recovery key wasn't replaced, so the one from before still counts. \(known)"))
        XCTAssertEqual(given.1, "Bo's Mac was removed. The recovery key wasn't replaced, so the one from before still counts. \(known)")
        XCTAssertEqual(try removed([:], alone, .offline) { $0.savedKey = true }.0.detail,
                       "The recovery key wasn't replaced, so the one from before still counts. Formola couldn't reach the server. Check the address and your connection. The key you just saved isn't in use. Delete its file and keep the earlier one. \(known)")
        XCTAssertEqual(try removed(["keyLost": .bool(true)], alone.merging(["keyLost": .bool(true)]) { $1 }, .cancelled).0.detail,
                       "The recovery key wasn't replaced. \(known)", "Nobody has the one from before")
        // Something else waits as well. That changes nothing about who is out.
        let behind = try removed([:], alone.merging(["change": .object(["adds": Self.second])]) { $1 }, .conflict)
        XCTAssertEqual(behind.0.title, "Bo's Mac was removed")
        // It is saved and only waits for its copy.
        let waits = try removed([:], alone.merging(["rotationPending": .bool(true)]) { $1 }, .offline) { $0.savedKey = true }
        XCTAssertEqual(waits.0.title, "The new key isn't in use yet")
        XCTAssertTrue(waits.0.detail.hasPrefix("Bo's Mac is out already. The new key is saved, but "), waits.0.detail)
        // The server has taken the removal, and not yet the copy that comes with it.
        let taken = try removed([:], alone.merging(["change": Self.leaving]) { $1 }, .cancelled)
        XCTAssertEqual(taken.0, SyncWords.Ending(title: "Removal pending",
                                                 detail: "Bo's Mac may still read new changes until Formola finishes this with sync.example.com. The recovery key stays the same, so replace it afterwards."))
        // The key alone has a message too, and nothing is said twice.
        let changed = SyncRun(.newKey)
        (changed.before, changed.status) = (try status(), try status(second))
        changed.end(nil)
        XCTAssertEqual(SyncWords.message(of: changed, in: "Core"), key)
        let adding = SyncRun(.person("Cy"))
        adding.end(nil)
        XCTAssertEqual(SyncWords.message(of: adding, in: "Core"), "Cy was added.")
        XCTAssertNil(SyncWords.message(of: SyncRun(.remove), in: "Core"))
    }

    /// Someone may hold up to three files of keys. Each sentence says which ones open nothing.
    func testWhichFileOfAKeyIsUseless() async throws {
        let saved: (SyncRun) throws -> Void = { $0.savedKey = true }
        func detail(_ purpose: SyncRun.Purpose, _ before: [String: Value], _ after: [String: Value] = [:], _ more: (SyncRun) throws -> Void) throws -> String {
            let before = try status(before)
            return try ended(purpose, .cancelled, after) { $0.before = before; try? more($0) }.detail
        }
        let waiting: [String: Value] = ["rotationPending": .bool(true)]
        let opens = "Your key opens the encrypted copy as before."
        XCTAssertEqual(try detail(.newKey, [:]) { _ in }, opens)
        XCTAssertEqual(try detail(.newKey, [:], [:], saved), "\(opens) The key you just saved isn't in use. Delete its file and keep the earlier one.")
        XCTAssertEqual(try detail(.newKey, waiting) { _ in }, "\(opens) The new key you saved before this opens nothing. Delete its file.")
        XCTAssertEqual(try detail(.newKey, waiting, [:], saved),
                       "\(opens) Neither of the new keys you saved is in use. Delete both files and keep the one from before.")
        // Someone stopped the first change, and the second one never got its turn.
        let taken = try detail(.newKey, waiting, ["checkpointPending": .bool(true)], saved)
        XCTAssertEqual(taken, "Formola is still sending a new encrypted copy. Try this again once that is finished. Neither of the new keys you saved is in use. Delete both files and keep the one from before.")
        // The second key waits as well, and the first one is of no use any more.
        let first = waiting.merging(["stopped": .bool(true)]) { $1 }, useless = " The one from your earlier try opens nothing, so delete that file."
        XCTAssertEqual(try detail(.newKey, first, waiting, saved),
                       "The new key is saved, but sync.example.com doesn't have the copy it opens yet. Keep both files, then choose Finish.\(useless)")
        XCTAssertFalse(try detail(.newKey, [:], waiting, saved).contains(useless))
        // Another message told of a key that went with a removal.
        XCTAssertFalse(try detail(.newKey, first.merging(["change": Self.leaving]) { $1 }, waiting, saved).contains(useless))
        XCTAssertFalse(try detail(.newKey, first, waiting.merging(["keyLost": .bool(true)]) { $1 }, saved).contains(useless))
        let both = waiting.merging(["change": Self.leaving]) { $1 }
        XCTAssertTrue(try detail(.remove, both, both) { try saved($0); $0.newKey = true }.hasSuffix("so keep its file.\(useless)"))
        XCTAssertTrue(try detail(.finish, both, both) { _ in }.hasSuffix("so keep its file."))
        XCTAssertTrue(try detail(.remove, both) { $0.newKey = true }.hasSuffix(" The new key you saved before this opens nothing. Delete its file."))
        let lost = ["keyLost": Value.bool(true)]
        XCTAssertTrue(try detail(.newKey, waiting.merging(lost) { $1 }, lost, saved).hasSuffix("Neither of the new keys you saved is in use. Delete both files."))
        // Someone started over, and the set-up from before is still the one that counts.
        let begun: [String: Value] = ["publishedGeneration": .integer(0)]
        XCTAssertEqual(try detail(.turnOn, begun, begun, saved),
                       "The set-up you began earlier still waits, with the key you saved then. You can finish it any time. The key you just saved opens nothing. Delete its file.")
        XCTAssertTrue(try detail(.turnOn, ["handle": .string("bb")], begun, saved).hasPrefix("Your recovery key is saved, but"))
        XCTAssertEqual(try ended(.turnOn, .offline, begun) { $0.before = try? self.status(begun); $0.savedKey = true }.detail,
                       "Formola couldn't reach the server. Check the address and your connection. The key you just saved opens nothing. Delete its file.")
        for purpose in [SyncRun.Purpose.checkKey, .updateKey] {
            XCTAssertEqual(try ended(purpose, .waiting, waiting).detail, "This is the new key you saved. It isn't in use yet, so keep both files until it is.")
            XCTAssertEqual(try ended(purpose, .conflict, waiting).detail,
                           "The key fits. The new recovery key you saved isn't in use yet. Choose Finish first, then try this again.")
            XCTAssertEqual(try ended(purpose, .conflict, ["change": Self.leaving]).detail,
                           "The key fits. Formola is still removing Bo's Mac. Try this again once that is finished.")
            XCTAssertEqual(try ended(purpose, .unverified, waiting).detail, "That file isn't the recovery key of this workspace.")
        }
    }

    /// A server that lost its data, or came back from a backup, says the same to every run.
    func testAServerThatLostSomethingIsNamedAsSuch() async throws {
        let ways = "Everything on this Mac stays. Turn off sync here, then turn it on again and invite your other devices."
        for purpose in [SyncRun.Purpose.device(for: nil), .person("Bo"), .remove, .newKey, .finish] {
            for reason in [SyncFailure.Reason.revoked, .continuity] {
                let detail = try ended(purpose, reason).detail
                XCTAssertTrue(detail.hasPrefix("sync.example.com ") && detail.hasSuffix(ways), detail)
                // Finishing what waits is no way on any more.
                let waits: [String: Value] = ["change": Self.leaving, "rotationPending": .bool(true)]
                XCTAssertEqual(try ended(purpose, reason, waits), try ended(purpose, reason))
                XCTAssertTrue(try ended(purpose, reason, ["account": .string("7")]) { $0.hosted = true }.detail.hasPrefix("Formola's server "))
            }
        }
        XCTAssertTrue(try ended(.remove, .revoked) { $0.savedKey = true }.detail.hasSuffix("\(ways) The key you just saved isn't in use. Delete its file and keep the earlier one."))
        // Once someone was invited, a refusal comes from them. An older copy never does.
        XCTAssertEqual(try ended(.person("Bo"), .revoked) { $0.invited = true }.detail,
                       "The other side stopped, so nothing was shared. Start again for a new invitation.")
        XCTAssertTrue(try ended(.person("Bo"), .continuity) { $0.invited = true }.detail.hasSuffix(ways))
        XCTAssertTrue(try ended(.person("Bo"), .revoked, ["change": Self.coming]) { $0.invited = true }.detail.hasSuffix(ways))
        XCTAssertTrue(try ended(.recover, .continuity, nil).detail.hasSuffix("An earlier file of the same key can still open it."))
        XCTAssertEqual(try ended(.recover, .crypto, nil).detail, "The copy on the server doesn't fit this key.")
    }

    /// What a run found out about the server matters to everything else too. What is only
    /// about its own errand doesn't.
    func testWhatStandsInTheWayOfEverythingElse() async throws {
        func impasse(_ purpose: SyncRun.Purpose, _ reason: SyncFailure.Reason?, _ more: (SyncRun) -> Void = { _ in }) throws -> SyncFailure.Reason? {
            let run = SyncRun(purpose)
            run.status = try status()
            more(run)
            run.end(reason.map { SyncFailure($0) })
            return run.impasse?.reason
        }
        let everywhere: [SyncFailure.Reason] = [.offline, .throttled, .untrusted, .incompatible, .unverified, .crypto, .revoked, .continuity]
        for reason in everywhere {
            for purpose in [SyncRun.Purpose.remove, .recipients, .finish, .newKey, .end, .device(for: nil), .person("Cy")] {
                XCTAssertEqual(try impasse(purpose, reason), reason)
                XCTAssertNil(try impasse(purpose, reason) { $0.signedOut = true })
                XCTAssertNil(try impasse(purpose, reason) { $0.isUnclear = true })
            }
            // Another server, or none at all.
            for purpose in [SyncRun.Purpose.turnOn, .join, .recover, .checkKey, .updateKey, .signIn, .quiet] {
                XCTAssertNil(try impasse(purpose, reason), "\(purpose)")
            }
            // Whoever is invited can fail like this as well.
            let theirs = try impasse(.person("Cy"), reason) { $0.invited = true }
            XCTAssertEqual(theirs, reason == .continuity ? reason : nil)
            let pending = try self.status(["change": Self.coming])
            XCTAssertEqual(try impasse(.person("Cy"), reason) { ($0.invited, $0.status) = (true, pending) }, reason)
        }
        for reason in [SyncFailure.Reason.cancelled, .conflict, .limit, .busy, .locked, .storage, .recipient, .expired, .kit, .unknown] {
            XCTAssertNil(try impasse(.remove, reason), "\(reason)")
        }
        XCTAssertNil(try impasse(.remove, nil))
    }

    /// This Mac can't read what it holds, so no sentence may guess.
    func testWhatNobodyCanReadIsNotMadeUp() async throws {
        for purpose in [SyncRun.Purpose.turnOn, .device(for: nil), .person("Bo"), .remove, .finish, .newKey, .end] {
            for reason in [SyncFailure.Reason.cancelled, .offline, .locked, .unknown, .conflict] {
                let ending = try ended(purpose, reason, nil) { $0.isUnclear = true; $0.savedKey = true }
                XCTAssertEqual(ending.title, "Formola couldn't confirm this")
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
        // Only Formola's service knows who has a code.
        for purpose in [SyncRun.Purpose.device(for: "Cy"), .person("Cy")] {
            XCTAssertEqual(try ended(purpose, .recipient) { $0.hosted = true }.detail,
                           "Formola's server doesn't know that account code. Have them sign in, then read you the code again.")
        }
    }

    /// The owner's next change came before this Mac had its copy.
    func testACopyThatWasMissedNeedsANewInvitation() async throws {
        XCTAssertEqual(try ended(.join, .missed, nil),
                       SyncWords.Ending(title: "This Mac didn't join",
                                        detail: "The owner changed something else about sync before this Mac had its copy, so the server no longer has that one. Ask for a new invitation."))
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
        let removing = try status(["change": Self.leaving])
        XCTAssertEqual(removing.everyone.map(\.device), ["d1", "d2"])
        // The server has taken the removal, and not yet the copy that comes with it.
        let taken = try status(Self.group(Self.desk).merging(["change": Self.leaving]) { $1 })
        XCTAssertEqual(taken.everyone.map(\.device), ["d1", "d2"])
        XCTAssertEqual(taken.everyone.map { SyncWords.underway($0, taken) }, [nil, "Removal pending"])
        XCTAssertEqual(SyncWords.readers(.on(taken)), "Desk and Bo's Mac.")
        XCTAssertEqual(removing.everyone.map { removing.isLeaving($0.device) }, [false, true])
        // The owner's device stays. One on its way out can go again once someone stopped that.
        let stopped = try status(["change": Self.leaving, "stopped": .bool(true)])
        XCTAssertEqual([calm, removing, stopped].map { state in state.everyone.map(state.canRemove) }, [[false, true], [false, false], [false, true]])
        XCTAssertEqual(adding.everyone.map(adding.canRemove), [false, true, false])
        XCTAssertEqual([calm, removing, stopped].map { state in state.everyone.map { SyncWords.underway($0, state) } },
                       [[nil, nil], [nil, "Removal pending"], [nil, "Removal stopped"]])
        let given = try status(["change": .object(["adds": coming]), "stopped": .bool(true)])
        XCTAssertEqual([adding, given].map { state in state.everyone.map { SyncWords.underway($0, state) } },
                       [[nil, nil, "Being added"], [nil, nil, "Adding stopped"]])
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
            .unavailable, .present, .kit, .kitOther, .kitExists, .kitPlace, .recipient, .missed]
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
        XCTAssertEqual(try read(#"{"error":"recipient"}"#).reason, .recipient)
        XCTAssertEqual(try read(#"{"error":"missed"}"#).reason, .missed)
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
