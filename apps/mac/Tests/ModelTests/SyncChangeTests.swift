import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Someone changes who is in the group or which key opens it, and a connection, a server or
/// a person gets in the way. Whoever was removed must be out in the end, every file of a key
/// must be told apart, and nobody may be sent round in circles.
@MainActor
final class SyncChangeTests: SpoiledWay {
    private let silent = "Formola couldn't reach the server. Check the address and your connection."
    private let enough = "The server asked for a break. Try again in a few minutes."
    private let newKeyCounts = "The new recovery key is in use. Any earlier one opens only copies made before now. Delete its file."

    private func others(_ sync: SyncModel) -> [String] { sync.status?.members.filter { !$0.owner }.map(\.device) ?? [] }
    private func quiet(_ sync: SyncModel) async throws {
        try await until("nothing runs by itself") { sync.background == nil && !sync.isBusy }
    }
    private func fits(_ key: URL, _ sync: SyncModel) async throws -> Bool {
        try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(key) : nil } == nil
    }

    func testEveryDeviceOfSomeoneLeavesAtOnce() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, first) = try await mac("Bo's Mac")
        let (_, second) = try await mac("Bo's iMac")
        let (sync, key) = try await share(desk, owner)
        try await pair(desk, first, person: nil, name: "Bo")
        try await pair(desk, second, person: nil, name: "Bo again")
        try await settled(desk)
        let out = others(sync)
        XCTAssertEqual(out.count, 2)

        // They save the new key and think better of it. Then nobody leaves.
        let early = owner.drawer.appendingPathComponent("Too early.key")
        let undone = sync.remove(out, newKey: true)
        let no = try await follow(undone) { _, question in question == .saveKey(nil) ? .file(early) : nil }
        XCTAssertEqual(no?.reason, .cancelled)
        XCTAssertEqual(ending(undone), SyncWords.Ending(
            title: "Removing didn't finish",
            detail: "Stopped. Nothing changed. The key you just saved isn't in use. Delete its file and keep the earlier one."))
        XCTAssertEqual(sync.status?.members.count, 3)

        // The server never hears of it, and the keychain closes on the way.
        let next = owner.drawer.appendingPathComponent("Without them.key")
        let saves = careful(next, sync)
        let removing = sync.remove(out, newKey: true)
        let vault = owner.vault
        let failure = try await follow(removing) { [way] run, question in
            if case .saveKey(.some) = question {
                way!.set { name in
                    guard name == "transition" else { return .pass }
                    vault.refuse(.locked)
                    return .cut
                }
            }
            return try saves(run, question)
        }
        XCTAssertNotNil(failure)
        XCTAssertEqual(sync.state, .blocked(SyncFailure(.locked)))
        XCTAssertEqual(ending(removing)?.title, "Formola couldn't confirm this")
        let said = try XCTUnwrap(ending(removing)?.detail)
        XCTAssertTrue(said.hasSuffix(" Formola can't tell yet how far this got. Keep the file of the key you just saved until it can."), said)

        way.clear()
        vault.refuse(nil)
        await sync.retry()
        XCTAssertEqual(sync.glance.text, "Removal pending")
        XCTAssertTrue(sync.glance.detail.hasPrefix("Bo's Mac and Bo's iMac may still read new changes"), sync.glance.detail)

        // Only that file finishes it. Someone who picks the old one hears why, and chooses again.
        var files = [key, next]
        let finishing = sync.finish()
        let done = try await follow(finishing) { run, question in
            guard question == .findKey, !files.isEmpty else { return nil }
            XCTAssertEqual(run.problem?.reason, files.count == 2 ? nil : .kitOther)
            return .file(files.removeFirst())
        }
        XCTAssertNil(done)
        XCTAssertEqual(ending(finishing), SyncWords.Ending(title: "Bo's Mac and Bo's iMac were removed", detail: newKeyCounts))
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
        _ = try await issue(desk, "Written without them")
        try await settled(desk)
        for app in [first, second] {
            app.workspace?.sync.syncNow()
            try await until("this Mac hears about it") { app.workspace?.sync.problem?.reason == .revoked }
            XCTAssertEqual(app.workspace?.rows.count, 0)
        }
    }

    /// Whoever closes the window reads who left and which file counts now.
    func testAClosedWindowStillTellsWhichKeyCounts() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        let next = owner.drawer.appendingPathComponent("Without Bo.key")
        let run = try XCTUnwrap(sync.remove(others(sync), newKey: true))
        while run.outcome == nil {
            if run.isAsking, case .saveKey(let saved)? = run.question {
                run.answer(saved == nil ? .file(next) : .yes)
                if saved != nil { sync.dismiss(run) }
            }
            try await Task.sleep(for: .milliseconds(3))
        }
        XCTAssertEqual(run.outcome, .done)
        XCTAssertTrue(run.isLeft)
        try await until("the desk says so") { desk.workspace?.toast?.message == "Bo's Mac was removed. \(newKeyCounts)" }
        let right = try await fits(next, sync)
        XCTAssertTrue(right)
    }

    /// A change waits, and its server forgets the group or comes back from a backup. The line
    /// and every page say so, no file is asked for, and the way out stays open.
    func testNothingGoesOnWithAServerThatLostSomething() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let sync = try await create(desk)
        for (older, isKey) in [(false, true), (true, true), (true, false)] {
            _ = try await turnOn(desk, owner)
            if !isKey { try await pair(desk, guest, person: nil, name: "Bo") }
            try await settled(desk)
            let copy = try relay.backup()
            _ = try await issue(desk, "After the backup")
            try await settled(desk)

            // The server took the older ones already, and only their copy is missing.
            if older { way.refuse(from: "stage") } else { way.cut(from: "pause") }
            let next = owner.drawer.appendingPathComponent("\(newID()).key")
            let run = isKey ? sync.newKey() : sync.remove(others(sync), newKey: false)
            let failure = try await follow(run, careful(next, sync))
            XCTAssertEqual(failure?.reason, older ? .throttled : .offline)
            XCTAssertEqual(ending(run)?.title, isKey ? "The new key isn't in use yet" : "Removal pending")
            if older {
                try await quiet(sync)
                try relay.loseData(copy)
            } else { try relay.loseData() }
            way.clear()
            // One look tells, also while sync is paused. After silence it comes by itself.
            if !isKey { await sync.setPaused(true) }
            if older { sync.syncNow() }
            let reason = older ? SyncFailure.Reason.continuity : .revoked
            try await until("it finds out") { sync.problem?.reason == reason && sync.background == nil }
            XCTAssertEqual(sync.glance.action, .turnOff)
            XCTAssertEqual(sync.glance.text, older ? "Sync paused. 127.0.0.1 has an older copy." : "127.0.0.1 doesn't know Core any more")
            if !isKey {
                await sync.setPaused(false)
                try await until("it finds out again") { sync.problem?.reason == reason && sync.background == nil }
            }

            let finishing = sync.finish()
            let no = try await follow(finishing) { _, question in
                XCTFail("Nothing can finish this, and it asks for \(question)")
                return nil
            }
            XCTAssertEqual(no?.reason, reason)
            XCTAssertEqual(ending(finishing), SyncWords.Ending(title: "The change isn't finished", detail: sync.glance.detail))
            let adding = sync.add(person: nil, name: "Cy")
            _ = try await follow(adding, agree)
            XCTAssertEqual(ending(adding), SyncWords.Ending(title: "Cy was not added", detail: sync.glance.detail))
            XCTAssertTrue(sync.canTurnOff)
            let off = try await follow(sync.end()) { _, _ in nil }
            XCTAssertNil(off)
            XCTAssertEqual(sync.glance.action, .turnOn)
        }
        XCTAssertEqual(desk.workspace?.rows.count, 3)
    }

    /// The owner disconnected this Mac. It can still end sync for everyone.
    func testADisconnectedOwnerCanTurnSyncOff() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        let copy = try relay.backup()
        _ = try await issue(desk, "Everyone sees this")
        try await settled(desk)
        try await settled(guest)

        await sync.disconnect()
        XCTAssertFalse(sync.isConnected)
        XCTAssertTrue(sync.canTurnOff)
        XCTAssertEqual(guest.workspace?.sync.canTurnOff, false, "Only its owner ends it for everyone")
        way.set { _ in .cut }
        await sync.reconnect()
        XCTAssertEqual(sync.glance.text, "Disconnected. Edits stay here.")
        XCTAssertTrue(sync.glance.detail.hasSuffix(" \(silent)"), sync.glance.detail)

        // Meanwhile the server came back from a backup.
        way.clear()
        try relay.loseData(copy)
        await sync.reconnect()
        XCTAssertEqual(sync.glance.text, "Sync paused. 127.0.0.1 has an older copy.")
        XCTAssertEqual(sync.glance.action, .turnOff)
        _ = try await issue(desk, "Only here")
        let off = try await follow(sync.end()) { _, _ in nil }
        XCTAssertNil(off)
        XCTAssertEqual(sync.glance.action, .turnOn)
        XCTAssertFalse(sync.canTurnOff)
        let theirs = try XCTUnwrap(guest.workspace?.sync)
        theirs.syncNow()
        try await until("Bo hears that it is over") { theirs.problem?.reason == .revoked }
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Everyone sees this"])
        XCTAssertEqual(desk.workspace?.rows.count, 2)
    }

    /// The server never answers again. Its owner can't end the group for anyone else, and
    /// still gets away from it with everything.
    func testAnOwnerLeavesAServerThatIsGoneForGood() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Sent")
        try await settled(desk)
        relay.stop()
        _ = try await issue(desk, "Never sent")
        let run = sync.end()
        let failure = try await follow(run) { _, _ in nil }
        XCTAssertEqual(failure?.reason, .offline)
        XCTAssertEqual(run?.isCutOff, true)
        XCTAssertEqual(ending(run), SyncWords.Ending(
            title: "Sync is still on", detail: "\(silent) If that server is gone for good, leave with your own copy instead."))

        let old = try XCTUnwrap(desk.workspace).engine.workspace
        let reason = await desk.separate(old)
        XCTAssertNil(reason)
        let own = try XCTUnwrap(desk.workspace)
        XCTAssertNotEqual(own.engine.workspace, old)
        XCTAssertEqual(Set(own.rows.map(\.title)), ["Sent", "Never sent"])
        try await until("it is only here") { own.sync.state == .off }
        // It can sync again, wherever that is.
        try relay.start()
        _ = try await turnOn(desk, owner)
        try await settled(desk)
    }

    /// Everyone agreed to let a Mac in, and that waits for the server. Others write
    /// meanwhile, so it can't go on. Whatever finds that out says so, in a window or not.
    func testAnAdditionNeverVanishesWithoutAWord() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (_, new) = try await mac("Cy's Mac")
        let (sync, _) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        try await settled(guest)

        func begin() async throws {
            way.set { $0 == "pause" ? .cut : .pass }
            let adding = sync.add(person: nil, name: "Cy")
            let added = Task { try await follow(adding, agree) }
            let text = try await invitation(adding)
            let joining = try XCTUnwrap(new.join(text, at: server))
            let joined = Task { try await follow(joining, agree) }
            _ = try await added.value
            XCTAssertEqual(ending(adding)?.title, "Not finished yet")
            // The new Mac would wait for minutes.
            joining.stop()
            _ = try await joined.value
            new.dismissArrival(joining)
            try await until("it tried again by itself") { sync.problem?.reason == .offline && sync.background == nil }
            _ = try await issue(guest, "From Bo")
            try await until("Bo has sent it") { guest.workspace?.sync.waiting == 0 && guest.workspace?.sync.background == nil }
            desk.workspace?.dismissToast()
        }

        try await begin()
        way.set { $0 == "retire" ? .refuse(429, #"{"v":1,"error":"throttled"}"#) : .pass }
        let off = sync.end()
        let refused = try await follow(off) { _, _ in nil }
        XCTAssertEqual(refused?.reason, .throttled)
        XCTAssertEqual(off?.isCutOff, false)
        XCTAssertEqual(desk.workspace?.toast?.message, "Cy's Mac wasn't added. Invite it again.")
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk", "Bo's Mac"])

        // The window of the next run is closed, so there is room for one message only.
        try await begin()
        way.clear()
        let run = try XCTUnwrap(sync.remove(others(sync), newKey: false))
        sync.dismiss(run)
        try await until("the desk says both") {
            desk.workspace?.toast?.message == "Cy's Mac wasn't added. Invite it again. Bo's Mac was removed."
        }
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
    }

    /// Stop came too late, and nobody could tell. The next try is to bring a new key too. It
    /// says who is out by now, and what became of that key.
    private func removeAgain(_ sync: SyncModel, stuck: Bool, _ answer: (SyncRun, SyncRun.Question) throws -> SyncRun.Answer?) async throws -> SyncRun? {
        let out = others(sync), caught = Mark(), gate = DispatchSemaphore(value: 0)
        way.set { name in
            guard name == "transition", caught.set() else { return caught.isSet ? .cut : .pass }
            _ = gate.wait(timeout: .now() + 10)
            return .lose
        }
        let first = try XCTUnwrap(sync.remove(out, newKey: false))
        try await until("it is on its way") { caught.isSet }
        first.stop()
        gate.signal()
        try await until("that is over") { first.isOver }
        XCTAssertEqual(ending(first)?.title, "Stopped")
        sync.dismiss(first)
        try await quiet(sync)

        // Now it answers. The copy without Bo comes first, and then the one for the new key.
        if stuck { way.refuse(from: "publish", nth: 2) } else { way.clear() }
        let again = sync.remove(out, newKey: true)
        try await follow(again, answer)
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
        return again
    }

    func testRemovingAgainWithoutTheNewKey() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, key) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        let again = try await removeAgain(sync, stuck: false) { _, _ in nil }
        XCTAssertEqual(ending(again), SyncWords.Ending(
            title: "Bo's Mac was removed",
            detail: "The recovery key wasn't replaced, so the one from before still counts. If they may have it, make a new one."))
        let right = try await fits(key, sync)
        XCTAssertTrue(right)
    }

    func testRemovingAgainWithTheNewKeyStillToCome() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        let next = owner.drawer.appendingPathComponent("Without Bo.key")
        let again = try await removeAgain(sync, stuck: true, careful(next, sync))
        XCTAssertEqual(ending(again), SyncWords.Ending(
            title: "The new key isn't in use yet",
            detail: "Bo's Mac is out already. The new key is saved, but 127.0.0.1 doesn't have the copy it opens yet. \(enough) Keep both files, then choose Finish."))
        way.clear()
        let done = try await follow(sync.finish()) { _, question in question == .findKey ? .file(next) : nil }
        XCTAssertNil(done)
        let right = try await fits(next, sync)
        XCTAssertTrue(right)
    }

    /// They stop replacing the key, before anyone knows whether the server had it, and
    /// replace it again. Then there are three files, and each page says which one is useless.
    func testReplacingTheKeyAgainNamesTheUselessFile() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, key) = try await share(desk, owner)
        try await settled(desk)
        for reaches in [true, false] {
            let one = owner.drawer.appendingPathComponent("\(newID()).key"), two = owner.drawer.appendingPathComponent("\(newID()).key")
            let sent = Mark()
            way.set { name in
                if name == "transition" { sent.set() }
                return !sent.isSet ? .pass : reaches ? .lose : .cut
            }
            let first = try XCTUnwrap(sync.newKey())
            let followed = Task { try await follow(first, careful(one, sync)) }
            try await until("it is on its way") { sent.isSet }
            first.stop()
            let stopped = try await followed.value
            XCTAssertEqual(stopped?.reason, .cancelled)
            XCTAssertEqual(ending(first)?.title, "Stopped")
            try await quiet(sync)

            way.refuse(from: reaches ? "stage" : "publish")
            let second = sync.newKey()
            let failure = try await follow(second, careful(two, sync))
            XCTAssertEqual(failure?.reason, .throttled)
            XCTAssertEqual(ending(second), reaches
                ? SyncWords.Ending(title: "No new key was made",
                                   detail: "Formola is still sending a new encrypted copy. \(enough) Try this again once that is finished. The new key you saved before this opens nothing. Delete its file.")
                : SyncWords.Ending(title: "The new key isn't in use yet",
                                   detail: "The new key is saved, but 127.0.0.1 doesn't have the copy it opens yet. \(enough) Keep both files, then choose Finish. The one from your earlier try opens nothing, so delete that file."))
            way.clear()
            if reaches {
                try await settled(desk)
                let (old, new) = (try await fits(key, sync), try await fits(one, sync))
                XCTAssertTrue(old && !new)
            } else {
                let done = try await follow(sync.finish()) { _, question in question == .findKey ? .file(two) : nil }
                XCTAssertNil(done)
                let (old, new) = (try await fits(key, sync), try await fits(two, sync))
                XCTAssertTrue(new && !old)
            }
        }
    }

    /// The owner's next change comes before a new Mac has its copy. That Mac doesn't wait for
    /// what is gone, and another invitation brings it in.
    func testAMacThatMissedItsCopyIsInvitedAgain() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Everyone sees this")
        try await settled(desk)
        way.set { $0 == "checkpoint" ? .cut : .pass }
        let adding = sync.add(person: nil, name: "Bo")
        let added = Task { try await follow(adding, agree) }
        let text = try await invitation(adding)
        let joining = try XCTUnwrap(guest.join(text, at: server))
        let joined = Task { try await follow(joining, agree) }
        let done = try await added.value
        XCTAssertNil(done)
        let changed = try await follow(sync.newKey(), careful(owner.drawer.appendingPathComponent("Next.key"), sync))
        XCTAssertNil(changed)
        way.clear()
        let missed = try await joined.value
        XCTAssertEqual(missed?.reason, .missed)
        XCTAssertEqual(ending(joining), SyncWords.Ending(
            title: "This Mac didn't join",
            detail: "The owner changed something else about sync before this Mac had its copy, so the server no longer has that one. Ask for a new invitation. The owner may still see this Mac in the list of devices and can remove it there."))
        XCTAssertEqual(guest.phase, .firstRun)
        guest.dismissArrival(joining)

        let out = try await follow(sync.remove(others(sync), newKey: false)) { _, _ in nil }
        XCTAssertNil(out)
        try await pair(desk, guest, person: nil, name: "Bo")
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Everyone sees this"])
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk", "Bo's Mac"])
    }
}
