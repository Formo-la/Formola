import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// What becomes of someone's work when a connection, a keychain or a person gives up in
/// the middle of something. What Formola says about it has to be true.
@MainActor
final class SyncTroubleTests: SpoiledWay {
    func testAddingSomeoneGoesOnAfterTheConnectionBroke() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Everyone sees this")
        try await settled(desk)

        // Both agreed, and then the server never hears that Bo is in.
        way.set { $0 == "transition" ? .cut : .pass }
        let adding = sync.add(person: nil, name: "Bo")
        let added = Task { try await follow(adding, agree) }
        let joining = guest.join(try await invitation(adding), at: server)
        let joined = Task { try await follow(joining, agree) }
        let failure = try await added.value
        XCTAssertNotNil(failure)
        guard case .adds(let bo)? = sync.status?.change else { return XCTFail("\(String(describing: sync.status))") }
        XCTAssertEqual(bo.label, "Bo's Mac")
        XCTAssertEqual(ending(adding)?.title, "Not finished yet")
        XCTAssertEqual(ending(adding)?.detail, "Bo's Mac is still being added. Formola couldn't reach the server. Check the address and your connection. Formola goes on with that the next time it syncs, and tells you if it doesn't work out. If you changed your mind, remove it afterwards.")

        // It goes on by itself, and both hear how it went.
        way.clear()
        let done = try await joined.value
        XCTAssertNil(done)
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Everyone sees this"])
        try await until("the desk says so") { desk.workspace?.toast?.message == "Bo's Mac was added." }
        try await until("the desk sees Bo") { desk.workspace?.people.count == 2 }
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk", "Bo's Mac"])
        XCTAssertNil(sync.status?.change)

        // Another change waits, and the next one that is asked for finishes it first. Its
        // own page is about someone else.
        way.cut(from: "transition")
        let silence = try await follow(sync.remove([bo.device], newKey: false)) { _, _ in nil }
        XCTAssertEqual(silence?.reason, .offline)
        way.clear()
        let next = try XCTUnwrap(sync.add(person: nil, name: "Cy"))
        _ = try await invitation(next)
        next.stop()
        try await until("that is over") { next.isOver }
        XCTAssertEqual(desk.workspace?.toast?.message, "Bo's Mac was removed.")
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
    }

    func testStoppingAfterTheSixWordsAddsNobody() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await settled(desk)

        let held = way.hold("transition")
        let adding = try XCTUnwrap(sync.add(person: nil, name: "Bo"))
        let added = Task { try await follow(adding, agree) }
        let joining = guest.join(try await invitation(adding), at: server)
        let joined = Task { try await follow(joining, agree) }
        try await until("the change is on its way") { held.isWaiting }
        adding.stop()
        held.go()
        let failure = try await added.value
        XCTAssertEqual(failure?.reason, .cancelled)
        XCTAssertEqual(ending(adding)?.title, "Bo was not added")
        XCTAssertEqual(ending(adding)?.detail, "Nothing was shared. Start again for a new invitation.")
        XCTAssertNil(sync.status?.change)
        let refused = try await joined.value
        XCTAssertNotNil(refused)
        XCTAssertEqual(guest.phase, .firstRun)

        // What was taken back stays taken back, and the next invitation works.
        _ = try await issue(desk, "Only for later")
        try await settled(desk)
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
        XCTAssertEqual(desk.workspace?.people.count, 1)
        try await pair(desk, guest, person: nil, name: "Bo")
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Only for later"])
    }

    func testEitherSideCanSayNoToTheWords() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await settled(desk)
        for isGuest in [true, false] {
            let adding = try XCTUnwrap(sync.add(person: nil, name: "Bo"))
            let text = try await invitation(adding)
            let joining = try XCTUnwrap(guest.join(text, at: server))
            try await until("both see the words") { adding.isAsking && joining.isAsking }
            let (no, yes) = isGuest ? (joining, adding) : (adding, joining)
            no.decline()
            try await until("that side is done") { no.isOver }
            // The other one was still looking, or too quick.
            yes.answer(.yes)
            try await until("the other side hears about it") { yes.isOver }
            XCTAssertEqual(ending(adding)?.title, "Bo was not added")
            XCTAssertEqual(ending(joining)?.title, "This Mac didn't join")
            XCTAssertEqual(ending(adding)?.detail, isGuest ? "The other side stopped, so nothing was shared. Start again for a new invitation."
                : "Nothing was shared. Start again for a new invitation.")
            XCTAssertEqual(ending(joining)?.detail, isGuest ? "This Mac got no issues."
                : "The other side stopped, so nothing was shared. Ask for a new invitation.")
            sync.dismiss(adding)
            guest.dismissArrival(joining)
        }
        try await settled(desk)
        XCTAssertEqual(sync.status?.members.count, 1)
        XCTAssertEqual(desk.workspace?.people.count, 1)
        XCTAssertEqual(guest.phase, .firstRun)
    }

    func testARemovalWithoutAConnectionStaysPending() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await until("the guest's Mac is quiet") { guest.workspace?.sync.isShared == true && guest.workspace?.sync.background == nil }
        let bo = try XCTUnwrap(sync.status?.members.first { !$0.owner })

        /// The way to the server changes at the moment the new key is safe.
        func remove(_ file: URL, then act: @escaping @Sendable (String) -> Way.Act) async throws -> (SyncRun?, SyncFailure?) {
            let run = sync.remove([bo.device], newKey: true)
            let saves = careful(file, sync)
            let failure = try await follow(run) { [way] run, question in
                if case .saveKey(.some) = question { way!.set(act) }
                return try saves(run, question)
            }
            return (run, failure)
        }

        // The server says no for today. The key that was saved for it is of no use.
        let early = owner.drawer.appendingPathComponent("Too early.key")
        let (first, no) = try await remove(early) {
            $0 == "pause" ? .refuse(429, #"{"v":1,"error":"throttled","retryAfter":7200}"#) : .pass
        }
        XCTAssertEqual(no?.reason, .throttled)
        XCTAssertEqual(ending(first)?.title, "Removing didn't finish")
        let refused = try XCTUnwrap(ending(first)?.detail)
        XCTAssertTrue(refused.hasSuffix(" The key you just saved isn't in use. Delete its file and keep the earlier one."), refused)
        XCTAssertNil(sync.status?.change)
        way.clear()
        await sync.retry()

        // Silence is no answer. What was asked for stands, with the key that was saved for it.
        let key = owner.drawer.appendingPathComponent("Without Bo.key")
        let (removing, silence) = try await remove(key) { _ in .cut }
        XCTAssertEqual(silence?.reason, .offline)
        XCTAssertEqual(ending(removing)?.title, "Removal pending")
        XCTAssertEqual(ending(removing)?.detail, "Until you choose Finish, Bo's Mac may still read new changes. Formola couldn't reach the server. Check the address and your connection. The new key is saved, so keep its file.")
        // A look that starts by itself says so while it lasts.
        try await until("the line says what is owed") {
            let glance = sync.glance
            return glance.text == "Removal pending" && glance.action == .finishChange
                && glance.detail.hasPrefix("Bo's Mac may still read new changes")
        }

        // Quitting forgets none of that. The file is all it takes to go on.
        way.clear()
        let again = try await relaunch(desk)
        let after = try XCTUnwrap(again.workspace?.sync)
        try await until("it still waits") { after.status != nil && after.background == nil }
        XCTAssertEqual(after.glance.text, "Removal pending")
        XCTAssertEqual(after.status?.members.count, 2)
        let earlier = after.checked
        let done = try await follow(after.finish()) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(done)
        XCTAssertEqual(after.status?.members.map(\.label), ["Desk"])
        XCTAssertNil(after.status?.change)
        // The page of that run says so already.
        XCTAssertNil(again.workspace?.toast)
        // What it sent is all there is.
        XCTAssertNotEqual(after.checked, earlier)
        XCTAssertNil(after.background)
        guest.workspace?.sync.syncNow()
        try await until("Bo hears about it") { guest.workspace?.sync.problem?.reason == .revoked }
        let right = try await follow(after.checkKey()) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(right)
    }

    /// Stop, while nobody can say whether the server already has the change. Until it
    /// answers, nobody hears that the matter is settled.
    func testAStopWhileTheServerIsSilentIsHeededLater() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, key) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        let bo = try XCTUnwrap(sync.status?.members.first { !$0.owner })

        let sent = way.cut(from: "transition")
        let next = owner.drawer.appendingPathComponent("Without Bo.key")
        let removing = try XCTUnwrap(sync.remove([bo.device], newKey: true))
        let saves = careful(next, sync)
        let removed = Task { try await follow(removing, saves) }
        try await until("the change is on its way") { sent.isSet }
        removing.stop()
        let failure = try await removed.value
        XCTAssertEqual(failure?.reason, .cancelled)
        XCTAssertEqual(ending(removing)?.title, "Stopped")
        XCTAssertEqual(ending(removing)?.detail, "Formola stops removing Bo's Mac as soon as 127.0.0.1 answers. If the server has the change already, it needs the new key you saved, so keep that file until then.")
        try await until("it asks once more by itself") { sync.problem?.reason == .offline && sync.background == nil }
        XCTAssertEqual(sync.glance.text, "Taking a change back")
        XCTAssertEqual(sync.glance.action, .tryAgain)
        // Whoever changed their mind twice can ask for the same again.
        XCTAssertEqual(sync.status?.canRemove(bo), true)

        way.clear()
        XCTAssertTrue(sync.perform(.tryAgain))
        try await until("the desk says how it ended") {
            desk.workspace?.toast?.message == "Bo's Mac wasn't removed. The new recovery key you saved opens nothing. Delete its file."
        }
        XCTAssertNil(sync.status?.change)
        XCTAssertEqual(sync.status?.members.count, 2)
        let right = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(right)
        let wrong = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(next) : nil }
        XCTAssertEqual(wrong?.reason, .unverified)
        _ = try await issue(desk, "Bo still reads this")
        try await settled(desk)
        guest.workspace?.sync.syncNow()
        try await until("Bo reads it") { guest.workspace?.rows.map(\.title) == ["Bo still reads this"] }
    }

    /// One change at a time. Whatever comes behind it says what it waits for, and nobody
    /// is told that the second one was begun.
    func testASecondChangeNamesTheOneInFront() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, key) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        try await settled(desk)
        let bo = try XCTUnwrap(sync.status?.members.first { !$0.owner })
        way.cut(from: "transition")
        let next = owner.drawer.appendingPathComponent("Without Bo.key")
        let silent = try await follow(sync.remove([bo.device], newKey: true), careful(next, sync))
        XCTAssertEqual(silent?.reason, .offline)

        // Only a file can finish what stands in front, and only its owner has that.
        way.clear()
        let adding = sync.add(person: nil, name: "Cy")
        let failure = try await follow(adding, agree)
        XCTAssertEqual(failure?.reason, .conflict)
        XCTAssertEqual(ending(adding)?.title, "Cy was not added")
        XCTAssertEqual(ending(adding)?.detail, "Formola is still removing Bo's Mac. Choose Finish first, then try this again.")
        XCTAssertEqual(sync.glance.action, .finishChange)

        // Someone who compares their files now hears which is which.
        func check(_ file: URL, _ again: SyncRun?) async throws -> String? {
            _ = try await follow(again) { _, question in question == .findKey ? .file(file) : nil }
            return ending(again)?.detail
        }
        let waits = "This is the new key you saved. It isn't in use yet, so keep both files until it is."
        let (fresh, old) = (try await check(next, sync.checkKey()), try await check(key, sync.checkKey()))
        XCTAssertEqual(fresh, waits)
        let behind = "The key fits. Formola is still removing Bo's Mac. Choose Finish first, then try this again."
        XCTAssertEqual(old, behind)
        let update = try await check(key, sync.updateKey())
        XCTAssertEqual(update, behind)
        XCTAssertEqual(sync.status?.members.count, 2)
        let finishing = sync.finish()
        let done = try await follow(finishing) { _, question in question == .findKey ? .file(next) : nil }
        XCTAssertNil(done)
        XCTAssertEqual(ending(finishing)?.title, "Bo's Mac was removed")
        XCTAssertEqual(ending(finishing)?.detail, "The new recovery key is in use. Any earlier one opens only copies made before now. Delete its file.")
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
        let now = try await check(key, sync.checkKey())
        XCTAssertEqual(now, "That file isn't the recovery key of this workspace.")
    }

    /// The worker is gone right after the new key came into use. Its file is the one that
    /// matters now, so nobody may read that they can delete it.
    func testAKeyThatIsInUseIsNeverCalledUnused() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, _) = try await share(desk, owner)
        try await settled(desk)
        let (published, kept, over) = (Mark(), Mark(), Mark())
        way.set { name in
            if name == "publish" { published.set() }
            return .pass
        }
        owner.vault.onWrite = { if published.isSet { kept.set() } }
        for slot in owner.vault.entries.values {
            slot.afterRead = { [weak owner] in if kept.isSet, over.set() { owner?.crash() } }
        }
        let fresh = owner.drawer.appendingPathComponent("Fresh.key")
        let changing = sync.newKey()
        let failure = try await follow(changing, careful(fresh, sync))
        XCTAssertTrue(over.isSet)
        XCTAssertNil(failure)
        XCTAssertEqual(ending(changing)?.title, "The new recovery key is in use")
        XCTAssertNil(sync.problem)
        let right = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(fresh) : nil }
        XCTAssertNil(right)
    }

    /// Someone picks a place for the file, and then goes no further.
    func testAKeyFileThatIsThereIsNeverForgotten() async throws {
        let (owner, desk) = try await mac("Desk")
        let sync = try await create(desk)
        func halfway(_ run: SyncRun?, _ name: String, _ known: URL? = nil) async throws -> SyncWords.Ending? {
            let file = owner.drawer.appendingPathComponent(name)
            let failure = try await follow(run) { _, question in
                switch question {
                case .findKey: known.map(SyncRun.Answer.file)
                case .saveKey(nil): .file(file)
                default: nil
                }
            }
            XCTAssertEqual(failure?.reason, .cancelled, name)
            XCTAssertTrue(FileManager.default.fileExists(atPath: file.path), name)
            return ending(run)
        }
        let early = try await halfway(sync.turnOn(server, label: "Desk"), "Early.key")
        XCTAssertEqual(early?.title, "Sync isn't on yet")
        XCTAssertEqual(early?.detail, "Nothing was sent. Core is only on this Mac. The key you just saved opens nothing. Delete its file.")

        // Someone keeps a key, has no code for the server yet, starts over and stops there.
        // The first set-up is still the one that counts, with the first key.
        let key = owner.drawer.appendingPathComponent("Core.key")
        let begun = try await follow(sync.turnOn(server, label: "Desk")) { _, question in
            switch question {
            case .saveKey(nil): .file(key)
            case .saveKey: .yes
            default: nil
            }
        }
        XCTAssertEqual(begun?.reason, .cancelled)
        XCTAssertTrue(sync.isUnfinished)
        let over = try await halfway(sync.turnOn(server, label: "Desk", again: true), "Again.key")
        XCTAssertEqual(over?.detail, "The set-up you began earlier still waits, with the key you saved then. You can finish it any time. The key you just saved opens nothing. Delete its file.")
        let held = way.hold("publish")
        let going = sync.turnOn(nil, label: "Desk")
        let gone = Task { try await follow(going, careful(key, sync)) }
        try await until("the first copy is on its way") { held.isWaiting }
        _ = try await issue(desk, "Written meanwhile")
        held.go()
        let on = try await gone.value
        XCTAssertNil(on)
        XCTAssertNotNil(sync.checked)
        try await until("the edit follows by itself") { sync.waiting == 0 && sync.background == nil }
        let next = try await halfway(sync.newKey(), "Next.key")
        XCTAssertEqual(next?.title, "The new key isn't in use")
        XCTAssertEqual(next?.detail, "Your key opens the encrypted copy as before. The key you just saved isn't in use. Delete its file and keep the earlier one.")
        let updated = try await halfway(sync.updateKey(), "Updated.key", key)
        XCTAssertEqual(updated?.title, "The updated file was saved")
        XCTAssertEqual(updated?.detail, "Formola stopped after that. The key in it is the same, so you can keep it or delete it.")
        let same = owner.drawer.appendingPathComponent("Updated.key")
        let right = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(same) : nil }
        XCTAssertNil(right)
    }

    func testANewKeyCanGetLostBeforeItIsInUse() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, key) = try await share(desk, owner)
        try await settled(desk)
        let lost = owner.drawer.appendingPathComponent("Lost.key")
        way.set { $0 == "transition" ? .cut : .pass }
        let changing = sync.newKey()
        let failure = try await follow(changing, careful(lost, sync))
        XCTAssertNotNil(failure)
        XCTAssertEqual(ending(changing)?.title, "The new key isn't in use yet")
        XCTAssertEqual(sync.glance.text, "Connection lost. Edits stay here.")
        way.clear()
        sync.focused()
        try await until("the line says what is left to do") { sync.glance.action == .finishChange && sync.background == nil }
        XCTAssertEqual(sync.glance.text, "Finish changing the recovery key")

        // The change waits for a file nobody has any more, and they make no other one yet.
        try FileManager.default.removeItem(at: lost)
        let dropping = sync.finish()
        let no = try await follow(dropping) { run, question in
            if question == .findKey { run.loseKey() }
            return nil
        }
        XCTAssertEqual(no?.reason, .cancelled)
        XCTAssertEqual(ending(dropping), SyncWords.Ending(title: "The new key isn't in use", detail: "Your key opens the encrypted copy as before."))
        XCTAssertEqual(sync.status?.rotationPending, false)
        let still = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(still)

        // This time the server has the change already. Another new key goes on with it.
        way.refuse(from: "stage")
        let refused = try await follow(sync.newKey(), careful(lost, sync))
        XCTAssertEqual(refused?.reason, .throttled)
        way.clear()
        try FileManager.default.removeItem(at: lost)
        let next = owner.drawer.appendingPathComponent("Next.key")
        let saves = careful(next, sync)
        let finishing = try XCTUnwrap(sync.finish())
        let done = try await follow(finishing) { run, question in
            guard question == .findKey else { return try saves(run, question) }
            run.loseKey()
            return nil
        }
        XCTAssertNil(done)
        XCTAssertEqual(ending(finishing)?.title, "The new recovery key is in use")
        XCTAssertEqual(sync.status?.rotationPending, false)
        XCTAssertEqual(sync.status?.keyLost, false)
        let right = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(next) : nil }
        XCTAssertNil(right)
        try await settled(desk)
    }

    func testAServerThatAsksForABreakGetsOne() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, _) = try await share(desk, owner)
        try await settled(desk)

        // Without saying for how long. The next click asks again.
        way.set { _ in .refuse(429, #"{"v":1,"error":"throttled"}"#) }
        sync.syncNow()
        try await until("it is refused") { sync.problem?.reason == .throttled && sync.background == nil }
        XCTAssertNil(sync.problem?.seconds)
        XCTAssertNil(sync.welcome)
        XCTAssertEqual(sync.glance.text, "Sync paused. 127.0.0.1 asked for a break.")
        XCTAssertTrue(sync.glance.detail.hasPrefix("Formola tries again later, with your next change."))
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNil(sync.background)
        way.clear()
        try await settled(desk)
        XCTAssertNil(sync.problem)

        // One short break after the other. Formola comes back once, and then only when
        // there is something new to say.
        let asked = Mark()
        way.set { _ in
            asked.set()
            return .refuse(429, #"{"v":1,"error":"throttled","retryAfter":1}"#)
        }
        sync.syncNow()
        try await until("it is refused") { sync.welcome != nil && sync.background == nil }
        let first = asked.count
        try await until("it came back and was refused again") { sync.welcome == nil && sync.background == nil }
        let second = asked.count
        XCTAssertGreaterThan(second, first)
        try await Task.sleep(for: .milliseconds(1200))
        // Not even a look asks again so soon.
        sync.focused()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertEqual(asked.count, second)
        XCTAssertEqual(sync.problem?.reason, .throttled)
        // A click does, and then it comes back once more.
        sync.syncNow()
        try await until("it is refused") { sync.welcome != nil && sync.background == nil }
        try await until("it came back and was refused again") { sync.welcome == nil && sync.background == nil }
        // Now Formola keeps quiet for a while, until someone asks for something else.
        way.clear()
        _ = try await issue(desk, "Written in the break")
        await sync.setPaused(true)
        await sync.setPaused(false)
        try await until("it goes out") { sync.waiting == 0 && sync.background == nil }
        XCTAssertNil(sync.problem)

        // Once it was let in, the next break is a first one again.
        for _ in 0..<2 {
            way.set { _ in .refuse(429, #"{"v":1,"error":"throttled","retryAfter":1}"#) }
            sync.focused()
            try await until("it is refused") { sync.welcome != nil && sync.background == nil }
            way.clear()
            try await until("it comes back by itself") { sync.problem == nil && sync.background == nil }
        }

        // For longer than anyone would wait, or than a clock can count.
        way.set { _ in .refuse(429, #"{"v":1,"error":"throttled","retryAfter":18446744073709551615}"#) }
        sync.syncNow()
        try await until("it is refused") { sync.problem?.reason == .throttled && sync.background == nil }
        let welcome = try XCTUnwrap(sync.welcome)
        XCTAssertLessThanOrEqual(welcome.timeIntervalSinceNow, 86_400)
        way.clear()
        XCTAssertTrue(sync.perform(.syncNow))
        XCTAssertEqual(desk.workspace?.toast?.message, SyncWords.welcome(welcome, "127.0.0.1"))
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNil(sync.background)
        _ = try await issue(desk, "Work goes on")
        XCTAssertEqual(sync.waiting, 1)
    }

    func testSyncGoesOnOnceWhatStoodInTheWayIsGone() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, key) = try await share(desk, owner)
        try await settled(desk)

        // Something else answers at that address, such as a page to sign in to a network.
        let held = way.hold("capabilities", then: .refuse(200, "<html>Welcome</html>"))
        sync.syncNow()
        try await until("it is asking") { held.isWaiting }
        _ = try await issue(desk, "Written while it asked")
        held.go()
        try await until("nobody there speaks its language") { sync.problem?.reason == .incompatible && sync.background == nil }
        // An edit changes nothing about that, and neither does a look at the key. Looking
        // again or another network may.
        _ = try await issue(desk, "Written later")
        let right = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(right)
        try await Task.sleep(for: .milliseconds(2300))
        XCTAssertEqual(sync.problem?.reason, .incompatible)
        XCTAssertEqual(sync.waiting, 2)
        sync.reconnected()
        try await until("it goes out") { sync.waiting == 0 && sync.background == nil && sync.problem == nil }

        // The server's front door is closed for a moment.
        way.set { _ in .refuse(503, "Busy") }
        sync.syncNow()
        try await until("it can't be reached") { sync.problem?.reason == .offline && sync.background == nil }
        way.clear()
        sync.focused()
        try await until("it is there again") { sync.problem == nil && sync.background == nil }
    }

    func testAnEditGoesOnAfterSomethingElseWasAskedFor() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, key) = try await share(desk, owner)
        try await settled(desk)
        let held = way.hold("append")
        _ = try await issue(desk, "On its way")
        try await until("it is being sent") { held.isWaiting }
        // Checking a key needs no server, and nobody looks at sync afterwards.
        let checking = sync.checkKey()
        held.go()
        let right = try await follow(checking) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(right)
        try await until("it goes out by itself") { sync.waiting == 0 && sync.background == nil && sync.problem == nil }
    }

    /// Formola quit while a request hung, and is open again before that is over.
    func testSyncGoesOnOnceAnEarlierRunIsOver() async throws {
        let (owner, desk) = try await mac("Desk")
        let (before, _) = try await share(desk, owner)
        try await settled(desk)
        try await until("it is quiet") { before.background == nil }
        let leave = try owner.occupy()
        let again = try await relaunch(desk)
        let sync = try XCTUnwrap(again.workspace?.sync)
        try await until("the earlier run is in the way") { sync.state == .blocked(SyncFailure(.busy)) }
        leave()
        try await until("it goes on by itself") { sync.isShared && sync.background == nil && sync.justChecked }

        // It is over just after this Mac ran into it.
        let (gone, looks) = (try owner.occupy(), Mark())
        for slot in owner.vault.entries.values {
            slot.afterRead = {
                looks.set()
                if looks.count == 3 { gone() }
            }
        }
        sync.syncNow()
        try await until("it ran into that") { sync.problem?.reason == .busy }
        XCTAssertTrue(sync.isShared)
        let earlier = sync.checked
        try await until("it goes on by itself") { sync.problem == nil && sync.background == nil && sync.checked != earlier }
    }

    func testALockedKeychainKeepsNobodyFromWorking() async throws {
        let (owner, desk) = try await mac("Desk")
        _ = try await share(desk, owner)
        try await settled(desk)
        owner.vault.refuse(.locked)
        let again = try await relaunch(desk)
        XCTAssertEqual(again.phase, .open)
        let sync = try XCTUnwrap(again.workspace?.sync)
        try await until("it can't read its keys") { sync.state == .blocked(SyncFailure(.locked)) }
        XCTAssertEqual(sync.glance.text, "Sync paused")
        XCTAssertEqual(sync.glance.detail, "Formola needs its keys from your keychain. Unlock it, then try again. Your issues stay on this Mac.")
        XCTAssertEqual(sync.glance.action, .tryAgain)
        _ = try await issue(again, "Written while it was locked")
        // The keychain's own window just closed. Nobody is asked right again.
        owner.vault.refuse(nil)
        sync.focused()
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertEqual(sync.state, .blocked(SyncFailure(.locked)))
        XCTAssertTrue(sync.perform(.tryAgain))
        try await until("the edit goes out") { sync.isShared && sync.waiting == 0 && sync.background == nil && sync.checked != nil }
        XCTAssertNil(sync.problem)
    }

    func testWithoutItsKeysAWorkspaceCanStandOnItsOwn() async throws {
        let (owner, desk) = try await mac("Desk")
        _ = try await share(desk, owner)
        _ = try await issue(desk, "Here to stay")
        owner.vault.empty()
        let again = try await relaunch(desk)
        let sync = try XCTUnwrap(again.workspace?.sync)
        // It was shared, so it isn't a workspace that never left this Mac.
        try await until("it says so") { sync.state == .blocked(SyncFailure(.continuity)) }
        XCTAssertEqual(sync.glance.action, .separate)
        XCTAssertTrue(sync.isSetUp)
        XCTAssertFalse(sync.isConnected || sync.canPause)
        XCTAssertNil(sync.turnOn(nil, label: "Desk", again: true)?.outcome)
        let old = try XCTUnwrap(again.workspace).engine.workspace
        let other = try owner.open(old)
        let refused = await again.separate(old)
        XCTAssertEqual(refused, "Core is still open somewhere else, such as a terminal. Close it there, then try again.")
        XCTAssertEqual(again.workspace?.engine.workspace, old)
        other.close()
        let reason = await again.separate(old)
        XCTAssertNil(reason)
        let own = try XCTUnwrap(again.workspace)
        XCTAssertEqual(own.rows.map(\.title), ["Here to stay"])
        XCTAssertEqual(own.toast?.message, "Core is a workspace of your own now. Only this Mac has it.")
        try await until("it is only here") { own.sync.state == .off }
        XCTAssertFalse(own.sync.isSetUp)
        _ = try await turnOn(again, owner)
    }

    func testWhoGetsWaitingEditsIsLookedAtFirst() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, laptop) = try await mac("Laptop")
        let (_, guest) = try await mac("Bo's Mac")
        let (_, _) = try await share(desk, owner)
        let me = try XCTUnwrap(desk.workspace?.me)
        try await pair(desk, laptop, person: me.person, name: me.name)
        let mine = try XCTUnwrap(laptop.workspace?.sync)
        try await until("the laptop is quiet") { mine.isShared && mine.background == nil }

        // Written for the two of them. Then someone else comes in.
        await mine.setPaused(true)
        _ = try await issue(laptop, "Before Bo was here")
        try await pair(desk, guest, person: nil, name: "Bo")
        await mine.setPaused(false)
        try await until("the laptop asks") { mine.needsRecipientReview && mine.background == nil }
        XCTAssertEqual(mine.glance.text, "Look at who gets your edits")
        XCTAssertEqual(mine.glance.action, .reviewRecipients)
        XCTAssertEqual(mine.waiting, 1)
        XCTAssertFalse(mine.perform(.reviewRecipients))

        var shown: [String?] = [], fresh: [String?] = []
        let first = mine.reviewRecipients()
        let no = try await follow(first) { _, question in
            if case .recipients(let members, let unsent) = question {
                shown = members.map(\.label)
                fresh = members.filter { mine.isNew($0.device) }.map(\.label)
                XCTAssertEqual(unsent, 1)
            }
            return nil
        }
        XCTAssertEqual(no?.reason, .cancelled)
        XCTAssertEqual(ending(first)?.title, "Your edits still wait here")
        XCTAssertTrue(mine.needsRecipientReview)
        XCTAssertEqual(shown, ["Desk", "Laptop", "Bo's Mac"])
        XCTAssertEqual(fresh, ["Bo's Mac"])

        let second = mine.reviewRecipients()
        let yes = try await follow(second) { _, question in if case .recipients = question { .yes } else { nil } }
        XCTAssertNil(yes)
        XCTAssertEqual(ending(second)?.title, "Your edits can go now")
        // Agreeing is enough. They go out by themselves.
        try await until("they are sent") { mine.waiting == 0 && mine.background == nil && !mine.needsRecipientReview }
        XCTAssertEqual(mine.status?.members.filter { mine.isNew($0.device) }.count, 0)
        try await settled(guest)
        try await until("Bo reads it") { guest.workspace?.rows.map(\.title) == ["Before Bo was here"] }
    }

    func testSwitchingFastLeavesNothingBehind() async throws {
        let (owner, desk) = try await mac("Desk")
        _ = try await share(desk, owner, name: "First")
        _ = try await create(desk, name: "Second")
        _ = try await create(desk, name: "Third")
        let names = ["First", "Second", "First", "Third", "Second"]
        let all = names.map { name in desk.registrations.first { $0.name == name }! }
        let switches = all.map { one in Task { await desk.open(one) } }
        for one in switches { _ = await one.value }
        XCTAssertEqual(desk.workspace?.name, "Second")
        XCTAssertEqual(desk.phase, .open)
        try await until("only one helper is left") { helpers() == 1 }
        await desk.open(all[0])
        let sync = try XCTUnwrap(desk.workspace?.sync)
        try await until("the first one syncs") { sync.isShared && sync.background == nil && sync.problem == nil }
    }

    /// Open sessions with the engine that this test process started.
    private func helpers() -> Int {
        let find = Process()
        let pipe = Pipe()
        find.executableURL = URL(fileURLWithPath: "/usr/bin/pgrep")
        find.arguments = ["-P", String(ProcessInfo.processInfo.processIdentifier), "-f", "serve --stdio"]
        find.standardOutput = pipe
        guard (try? find.run()) != nil else { return -1 }
        let found = pipe.fileHandleForReading.readDataToEndOfFile()
        find.waitUntilExit()
        return String(decoding: found, as: UTF8.self).split(separator: "\n").count
    }

    /// The six words matched on both sides. After that a stop may come too late.
    func testStoppingAJoinSaysWhatHappenedAnyway() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, early) = try await mac("Early")
        let (late, last) = try await mac("Late")
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Everyone sees this")
        try await settled(desk)

        // While the owner's device is still adding this one.
        let held = way.hold("transition")
        let first = sync.add(person: nil, name: "Bo")
        let added = Task { try await follow(first, agree) }
        var text = try await invitation(first)
        let stopped = try XCTUnwrap(early.join(text, at: server))
        let gone = Task { try await follow(stopped, agree) }
        try await until("only the owner's device has something to do") { held.isWaiting && stopped.step == .admitting }
        stopped.stop()
        let failure = try await gone.value
        XCTAssertEqual(failure?.reason, .cancelled)
        XCTAssertEqual(ending(stopped)?.title, "This Mac didn't join")
        XCTAssertEqual(ending(stopped)?.detail, "This Mac got no issues. The owner may still see this Mac in the list of devices and can remove it there.")
        XCTAssertTrue(early.registrations.isEmpty)
        held.go()
        let done = try await added.value
        XCTAssertNil(done)
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk", "Early"])

        // While this Mac opens the copy.
        let second = sync.add(person: nil, name: "Cy")
        let other = Task { try await follow(second, agree) }
        text = try await invitation(second)
        let joining = try XCTUnwrap(last.join(text, at: server))
        late.vault.onWrite = { DispatchQueue.main.sync { MainActor.assumeIsolated { joining.stop() } } }
        let nothing = try await follow(joining, agree)
        XCTAssertNil(nothing)
        XCTAssertTrue(joining.late)
        XCTAssertEqual(ending(joining)?.title, "You're in")
        XCTAssertEqual(ending(joining)?.detail, "Everything is on this Mac now, but it isn't open. Choose it from your list of workspaces.")
        XCTAssertEqual(last.phase, .firstRun)
        let fine = try await other.value
        XCTAssertNil(fine)
        late.vault.onWrite = {}
        await last.open(try XCTUnwrap(last.registrations.first))
        XCTAssertEqual(last.workspace?.rows.map(\.title), ["Everyone sees this"])
        XCTAssertEqual(last.workspace?.me?.name, "Cy")
    }

    func testClosingTheWindowEndsWhatNobodyAgreedTo() async throws {
        let (owner, desk) = try await mac("Desk")
        let (late, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Everyone sees this")
        try await settled(desk)
        _ = try await create(guest, name: "Bo's own")

        // An invitation nobody can see any more lets nobody in.
        let adding = try XCTUnwrap(sync.add(person: nil, name: "Bo"))
        let old = try await invitation(adding)
        sync.dismiss(adding)
        try await until("it is over and forgotten") { adding.isOver && sync.run == nil }
        XCTAssertEqual(sync.status?.members.count, 1)
        let refused = try await follow(guest.join(old, at: server), agree)
        XCTAssertNotNil(refused)
        guest.arrival.map(guest.dismissArrival)
        XCTAssertNil(guest.arrival)

        // On the other side the last word may have been said already. Then it says so.
        let second = try XCTUnwrap(sync.add(person: nil, name: "Bo"))
        let added = Task { try await follow(second, agree) }
        let fresh = try await invitation(second)
        let joining = try XCTUnwrap(guest.join(fresh, at: server))
        late.vault.onWrite = { DispatchQueue.main.sync { MainActor.assumeIsolated { guest.dismissArrival(joining) } } }
        let nothing = try await follow(joining, agree)
        XCTAssertNil(nothing)
        try await until("nobody follows it any more") { guest.arrival == nil }
        XCTAssertEqual(guest.workspace?.name, "Bo's own")
        XCTAssertEqual(guest.workspace?.toast?.message, "Core came in after all. Everything is on this Mac now, but it isn't open. Choose it from your list of workspaces.")
        XCTAssertEqual(Set(guest.registrations.map(\.name)), ["Bo's own", "Core"])
        let done = try await added.value
        XCTAssertNil(done)
    }

    func testClosingTheWindowLetsWhatWasAgreedGoOn() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Everyone sees this")
        try await settled(desk)

        // Both agreed, and the new copy takes a while.
        let held = way.hold("transition", slow: "pause")
        let adding = try XCTUnwrap(sync.add(person: nil, name: "Bo"))
        let added = Task { try await follow(adding, agree) }
        let joining = guest.join(try await invitation(adding), at: server)
        let joined = Task { try await follow(joining, agree) }
        try await until("the server is asked") { held.isWaiting }
        XCTAssertEqual(adding.step, .adding)
        sync.dismiss(adding)
        XCTAssertTrue(adding.isLeft)
        held.go()

        let failure = try await added.value
        XCTAssertNil(failure)
        let refused = try await joined.value
        XCTAssertNil(refused)
        try await until("the desk says so") { desk.workspace?.toast?.message == "Bo was added." }
        XCTAssertNil(sync.run)
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Everyone sees this"])
    }

    func testStartingOverEndsWhatTheOldServerHasFirst() async throws {
        let (owner, desk) = try await mac("Desk")
        let sync = try await create(desk)
        _ = try await issue(desk, "Only here so far")

        // The server admits the group, and this Mac never hears of it.
        way.lose(from: "activate")
        let first = sync.turnOn(server, label: "Desk")
        let lost = try await follow(first, careful(owner.drawer.appendingPathComponent("First.key"), sync))
        XCTAssertEqual(lost?.reason, .offline)
        XCTAssertTrue(sync.isUnfinished)
        let handle = sync.status?.handle

        // A new set-up would drop the only credentials that can end that one.
        way.set { _ in .cut }
        let next = owner.drawer.appendingPathComponent("Next.key")
        let second = sync.turnOn(relay.server, label: "Desk", again: true)
        let failure = try await follow(second, careful(next, sync))
        XCTAssertEqual(failure?.reason, .offline)
        XCTAssertEqual(ending(second)?.title, "Sync isn't on yet")
        XCTAssertEqual(ending(second)?.detail, "The earlier set-up has to end on 127.0.0.1 first. Formola couldn't reach the server. Check the address and your connection. You can also keep Core on this Mac only.")
        XCTAssertFalse(FileManager.default.fileExists(atPath: next.path))
        XCTAssertEqual(sync.status?.handle, handle)

        // Now it hears of it, and only its answer gets lost.
        way.lose(from: "retire")
        let third = sync.turnOn(relay.server, label: "Desk", again: true)
        let silent = try await follow(third, careful(next, sync))
        XCTAssertEqual(silent?.reason, .unknown)
        XCTAssertEqual(ending(third)?.title, "Sync isn't on yet")
        XCTAssertEqual(ending(third)?.detail, "The earlier set-up has to end on 127.0.0.1 first. It may have ended already, but the server's answer never arrived here. Start over once more to be sure. You can also keep Core on this Mac only.")
        XCTAssertFalse(FileManager.default.fileExists(atPath: next.path))

        way.clear()
        let done = try await follow(sync.turnOn(relay.server, label: "Desk", again: true), careful(next, sync))
        XCTAssertNil(done)
        XCTAssertTrue(sync.isShared)
        XCTAssertNotEqual(sync.status?.handle, handle)
        XCTAssertEqual(sync.status?.origin, relay.origin)
        XCTAssertEqual(desk.workspace?.rows.map(\.title), ["Only here so far"])
    }

    func testTurningSyncOffIsCertainOnlyWithAnAnswer() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, _) = try await share(desk, owner)
        try await settled(desk)
        way.lose(from: "retire")
        let first = sync.end()
        let lost = try await follow(first) { _, _ in nil }
        XCTAssertEqual(lost?.reason, .unknown)
        XCTAssertEqual(ending(first)?.title, "Formola couldn't confirm this")
        XCTAssertEqual(ending(first)?.detail, "Sync may be off on the server already, but its answer never arrived here. Turn it off once more to be sure.")
        XCTAssertFalse(sync.status?.retired ?? true)
        way.clear()
        let second = sync.end()
        let done = try await follow(second) { _, _ in nil }
        XCTAssertNil(done)
        XCTAssertEqual(ending(second)?.title, "Sync is off")
        XCTAssertEqual(sync.glance.action, .turnOn)
    }

    /// A server comes back from a backup, and later its disk is gone. Each device hears
    /// what it can do about that. The owner turns sync off there and begins again.
    func testAServerThatForgotSomethingHoldsNobodyBack() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        try await pair(desk, guest, person: nil, name: "Bo")
        let copy = try relay.backup()
        _ = try await issue(desk, "Here to stay")
        try await settled(desk)
        try await settled(guest)
        let other = try XCTUnwrap(guest.workspace?.sync)

        func look(_ sync: SyncModel, _ reason: SyncFailure.Reason) async throws {
            sync.syncNow()
            try await until("it finds out") { sync.problem?.reason == reason && sync.background == nil }
        }
        func turnOff() async throws {
            XCTAssertEqual(sync.glance.action, .turnOff)
            XCTAssertFalse(sync.perform(.turnOff))
            let adding = sync.add(person: nil, name: "Cy")
            _ = try await follow(adding, agree)
            XCTAssertEqual(ending(adding)?.title, "Cy was not added")
            XCTAssertEqual(ending(adding)?.detail, sync.glance.detail)
            let off = try await follow(sync.end()) { _, _ in nil }
            XCTAssertNil(off)
            XCTAssertEqual(sync.glance.action, .turnOn)
        }
        try relay.loseData(copy)
        try await look(sync, .continuity)
        try await look(other, .continuity)
        XCTAssertEqual(sync.glance.text, "Sync paused. 127.0.0.1 has an older copy.")
        XCTAssertEqual(other.glance.action, .separate)
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Here to stay"])
        try await turnOff()
        _ = try await turnOn(desk, owner)
        XCTAssertNil(sync.problem)

        try relay.loseData()
        try await look(sync, .revoked)
        XCTAssertEqual(sync.glance.text, "127.0.0.1 doesn't know Core any more")
        try await turnOff()
        _ = try await turnOn(desk, owner)
        try await settled(desk)
        XCTAssertEqual(desk.workspace?.rows.map(\.title), ["Here to stay"])
    }

    /// Both Macs of one person change a title and a comment apart from each other. On the laptop
    /// they write over both versions. The answer to one choice gets lost, and Formola starts
    /// again before the other. Nobody is asked about a text of their own.
    func testWritingOverTwoVersions() async throws {
        let keeper = try Keeper(try XCTUnwrap(Mac.tools).helper, in: folder)
        let (owner, desk) = try await mac("Desk")
        let (_, laptop) = try await mac("Laptop", helper: keeper.helper)
        let (_, _) = try await share(desk, owner)
        let me = try XCTUnwrap(desk.workspace?.me), id = try await issue(desk, "Plan the trip"), said = newID()
        func present(_ app: AppModel) async throws -> IssueDetail {
            try await XCTUnwrap(app.workspace).engine.call("issue.get", ["issue": .string(id)])
        }
        try await edit(desk, "comment.create", ["issue": .string(id), "expected": .string(try await present(desk).revision),
                                                "comment": .string(said), "body": .string("First thoughts")])
        try await pair(desk, laptop, person: me.person, name: "Me")
        for app in [desk, laptop] {
            let sync = try XCTUnwrap(app.workspace?.sync)
            try await until("it is quiet") { sync.isShared && sync.background == nil }
            await sync.setPaused(true)
            try await edit(app, "issue.update", ["issue": .string(id), "expected": .string(try await present(app).revision),
                                                 "patch": .object(["title": .string("From \(app.deviceName)")])])
            let comments: Page<Comment> = try await XCTUnwrap(app.workspace).engine.call("comment.list", ["issue": .string(id)])
            try await edit(app, "comment.update", [
                "issue": .string(id), "issueRevision": .string(try await present(app).revision), "comment": .string(said),
                "expected": .string(try XCTUnwrap(comments.items.first).revision), "body": .string("Rewritten on \(app.deviceName)")])
        }
        for app in [desk, laptop] {
            await app.workspace?.sync.setPaused(false)
            try await settled(app)
        }

        let workspace = try XCTUnwrap(laptop.workspace), document = workspace.open(id)
        await document.ready()
        XCTAssertEqual(document.conflicts.map(\.field), ["title"])
        document.title = "Plan the trip north"
        document.edit(.title)
        try keeper.next("issue.resolve", .unanswered)
        await document.commit(.title, .blur)
        XCTAssertTrue(workspace.disconnected)
        document.title = "Plan the trip north, by train"
        document.edit(.title)
        await laptop.reopen()
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Plan the trip north, by train")
        XCTAssertTrue(document.conflicts.isEmpty)

        // They have seen both versions of the comment, and only then does Formola start again.
        let comment = try XCTUnwrap(document.comments.first)
        XCTAssertNotNil(comment.versions)
        document.change(comment)
        document.type("Both thoughts together", in: comment)
        await document.store()
        let next = try await relaunch(laptop)
        let again = try XCTUnwrap(next.workspace).open(id)
        await again.ready()
        let shown = try XCTUnwrap(again.comments.first)
        XCTAssertEqual(again.edits[said]?.text, "Both thoughts together")
        XCTAssertNil(again.latest(shown))
        await again.save(shown)
        XCTAssertEqual(again.comments.first?.body, "Both thoughts together")
        XCTAssertNil(again.comments.first?.versions)
        XCTAssertTrue(again.edits.isEmpty)
    }

    func testTextOfAnIssueDeletedForGoodCanBeUsedAgain() async throws {
        let keeper = try Keeper(try XCTUnwrap(Mac.tools).helper, in: folder)
        let (_, desk) = try await mac("Desk", helper: keeper.helper)
        _ = try await create(desk)
        let here = try await issue(desk, "Still here")
        let workspace = try XCTUnwrap(desk.workspace)
        XCTAssertTrue(workspace.kept.isEmpty)
        let gone = newID(), other = newID()
        func row(_ issue: String, _ key: String, _ title: String, _ body: String, comment: Bool = false) -> [String: Value] {
            ["issue": .string(issue), "key": .string(key), "title": .string(title), "body": .string(body)]
                .merging(comment ? ["comment": .string(newID())] : [:]) { $1 }
        }
        try keeper.keep([row(gone, "COR-7", "Weekly summary", "Every Monday"), row(gone, "COR-7", "Weekly summary", "Tuesday is fine too", comment: true),
                         row(here, "COR-1", "Still here", "One comment", comment: true), row(other, "COR-8", "Never mind", ""),
                         row(gone, "COR-7", "Weekly summary", "Or Wednesday", comment: true)])

        await workspace.loadKept(announcing: true)
        XCTAssertEqual(workspace.kept.map(\.key), ["COR-7", "COR-1", "COR-8"])
        XCTAssertEqual(workspace.kept.map(\.isHere), [false, true, false])
        XCTAssertEqual(workspace.kept[0].text, "Weekly summary\n\nEvery Monday\n\nTuesday is fine too\n\nOr Wednesday")
        XCTAssertEqual(workspace.kept[1].text, "Still here\n\nOne comment")
        XCTAssertEqual(workspace.toast?.message, "What you wrote in 3 issues was deleted for good. The last of it is in Trash.")
        workspace.dismissToast()
        await workspace.loadKept(announcing: true)
        XCTAssertNil(workspace.toast)
        XCTAssertEqual(workspace.kept.map { Words.lost([$0]) }, [
            "COR-7 was deleted for good. What you wrote there last is in Trash.",
            "Your comment on COR-1 was deleted for good. What you wrote last is in Trash.",
            "COR-8 was deleted for good. What you wrote there last is in Trash."])

        await workspace.reuse(workspace.kept[0])
        XCTAssertEqual(workspace.toast?.message, "COR-2 has your text now.")
        XCTAssertEqual(workspace.kept.map(\.key), ["COR-1", "COR-8"])
        let fresh = try XCTUnwrap(workspace.rows.first { $0.key == "COR-2" })
        let detail: IssueDetail = try await workspace.engine.call("issue.get", ["issue": .string(fresh.issue)])
        XCTAssertEqual([detail.title, detail.body], ["Weekly summary", "Every Monday"])
        let comments: Page<Comment> = try await workspace.engine.call("comment.list", ["issue": .string(fresh.issue)])
        XCTAssertEqual(Set(comments.items.map(\.body)), ["Tuesday is fine too", "Or Wednesday"])

        await workspace.reuse(workspace.kept[0])
        XCTAssertEqual(workspace.toast?.message, "Your comments are on COR-1 again.")
        let again: Page<Comment> = try await workspace.engine.call("comment.list", ["issue": .string(here)])
        XCTAssertEqual(again.items.map(\.body), ["One comment"])
        await workspace.discard(workspace.kept[0])
        XCTAssertTrue(workspace.kept.isEmpty)
        XCTAssertEqual(workspace.rows.count, 2)

        // More from an issue that lost something before.
        try keeper.keep([row(here, "COR-1", "Still here", "One comment", comment: true)])
        await workspace.loadKept()
        try keeper.keep([row(here, "COR-1", "Still here", "One comment", comment: true),
                         row(here, "COR-1", "Still here", "And another", comment: true)])
        workspace.dismissToast()
        await workspace.loadKept(announcing: true)
        XCTAssertEqual(workspace.toast?.message, "Your comments on COR-1 were deleted for good. What you wrote last is in Trash.")
    }

    /// Two open issues are deleted for good. Their tabs leave, and the engine has the last
    /// letters of the one that was still being written.
    func testAnOpenIssueThatIsDeletedForGood() async throws {
        let keeper = try Keeper(try XCTUnwrap(Mac.tools).helper, in: folder)
        let (_, desk) = try await mac("Desk", helper: keeper.helper)
        _ = try await create(desk)
        let workspace = try XCTUnwrap(desk.workspace)
        let (first, second, third) = (try await issue(desk, "Read only"), try await issue(desk, "Half written"), try await issue(desk, "Stays"))
        for one in [third, first, second] { await workspace.open(one).ready() }
        // The new copy that lacks them is itself a change. A Mac hears of it by itself as well,
        // and whichever look comes first tells of it.
        func arrives(_ message: String) async throws {
            _ = try await issue(desk, "Another one")
            await workspace.catchUp()
            try await until("it says so") { workspace.toast?.message == message }
        }
        try keeper.lose([first])
        try await arrives("COR-1 was deleted for good.")
        XCTAssertEqual(workspace.documents.map(\.title), ["Stays", "Half written"])

        let writing = try XCTUnwrap(workspace.documents.last)
        writing.body = "A thought"
        writing.edit(.body)
        try await until("the engine has the first of it") { writing.saveState == .saved || writing.saveState == .unsaved }
        try keeper.lose([first, second])
        writing.body = "A thought, and the rest of it"
        writing.edit(.body)
        try keeper.keep([["issue": .string(second), "key": .string("COR-2"), "title": .string("Half written"),
                          "body": .string("A thought, and the rest of it")]])
        try await arrives("COR-2 was deleted for good. What you wrote there last is in Trash.")
        XCTAssertEqual(workspace.documents.map(\.title), ["Stays"])
        XCTAssertEqual(workspace.activeDocument, third)
        XCTAssertEqual(workspace.kept.first?.body, "A thought, and the rest of it")
        // Only the stand-in hides the issue. The engine beneath it has every letter.
        let stored = try await workspace.engine.run { try $0.draft(issue: second) }
        XCTAssertEqual(stored.draft?.body, "A thought, and the rest of it")
    }

    func testQuittingWhileJoiningBringsNothingHalfway() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Bo's Mac")
        let (sync, _) = try await share(desk, owner)
        let adding = try XCTUnwrap(sync.add(person: nil, name: "Bo"))
        let added = Task { try await follow(adding, agree) }
        let text = try await invitation(adding)
        let joining = try XCTUnwrap(guest.join(text, at: server))
        try await until("the words are there") { joining.isAsking }
        let again = try await relaunch(guest)
        XCTAssertTrue(joining.isOver)
        XCTAssertEqual(again.phase, .firstRun)
        XCTAssertTrue(again.registrations.isEmpty)
        let refused = try await added.value
        XCTAssertNotNil(refused)
        XCTAssertEqual(sync.status?.members.count, 1)
        try await pair(desk, again, person: nil, name: "Bo")
        XCTAssertEqual(again.workspace?.name, "Core")
    }
}
