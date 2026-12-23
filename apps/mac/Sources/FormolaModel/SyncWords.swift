import Foundation
import FormolaProcess

/// Everything Formola says about servers, devices and what they hold. Only what this Mac
/// has checked, and what happens to the person's issues.
package enum SyncWords {
    /// Whoever keeps the encrypted copy, by the name a person knows.
    package static func server(_ origin: String, hosted: Bool) -> String {
        hosted ? "Formola's server" : URL(string: origin)?.host() ?? origin
    }

    /// What people type or read out, in groups of four.
    package static func grouped(_ code: String) -> String {
        stride(from: 0, to: code.count, by: 4).map { offset in
            let start = code.index(code.startIndex, offsetBy: offset)
            return code[start..<(code.index(start, offsetBy: 4, limitedBy: code.endIndex) ?? code.endIndex)]
        }.joined(separator: " ")
    }

    /// The same for someone who hears it, one character at a time.
    package static func spelled(_ code: String) -> String { code.map(String.init).joined(separator: " ") }

    package static func changes(_ count: Int) -> String { count == 1 ? "1 change" : "\(count) changes" }

    /// "COR-128 · changed the title". What it says stays between the person and their issues.
    package static func waiting(_ change: WaitingChange) -> String {
        let what: String
        switch (change.kind, change.method) {
        case ("person", _): return "Your profile"
        case ("issue", "issue.delete"): what = "moved to Trash"
        case ("issue", "issue.restore"): what = "taken out of Trash"
        case ("issue", _): what = Words.change(change.changed)
        case ("comment", "comment.create"): what = "wrote a comment"
        case ("comment", "comment.delete"): what = "deleted a comment"
        case ("comment", "comment.react"): what = "reacted to a comment"
        case ("comment", _): what = "changed a comment"
        default: return "Workspace settings"
        }
        return "\(change.key ?? "An issue") · \(what)"
    }

    /// A device by the name it gave itself, at the start of a sentence and inside one.
    package static func device(_ member: SyncStatus.Member) -> String { member.label ?? "That device" }
    private static func inside(_ member: SyncStatus.Member) -> String { member.label ?? "that device" }

    /// What the group is doing about a device just now.
    package static func underway(_ member: SyncStatus.Member, _ status: SyncStatus) -> String? {
        if status.isComing(member.device) { return status.stopped ? "Adding stopped" : "Being added" }
        if status.isLeaving(member.device) { return status.stopped ? "Removal stopped" : "Removal pending" }
        return nil
    }

    /// Several of them in one sentence.
    private static func list(_ names: [String]) -> String {
        guard let last = names.last, names.count > 1 else { return names.first ?? "" }
        return names.dropLast().joined(separator: ", ") + " and " + last
    }

    /// How a change to the group ended that an earlier run had left open. Nil when none
    /// did, or when it was a plain new copy, which nobody waits for.
    package static func settled(_ earlier: SyncStatus, _ status: SyncStatus) -> String? {
        guard earlier.checkpointPending, !status.checkpointPending, !status.retired else { return nil }
        let isIn = { (member: SyncStatus.Member) in status.members.contains { $0.device == member.device } }
        // Someone who stopped it wants to know whether that came in time.
        let late = " after all. The server had that already."
        let what: String? = switch (earlier.change, earlier.stopped) {
        case (.adds(let member)?, true): isIn(member) ? "\(device(member)) was added\(late)" : "\(device(member)) wasn't added."
        case (.adds(let member)?, false): isIn(member) ? "\(device(member)) was added." : "\(device(member)) wasn't added. Invite it again."
        case (.removes(let member)?, true): isIn(member) ? "\(device(member)) stays in the group." : "\(device(member)) was removed\(late)"
        case (.removes(let member)?, false): isIn(member) ? "\(device(member)) wasn't removed. Remove it again." : "\(device(member)) was removed."
        case (nil, _): nil
        }
        let news = [what, dropped(earlier, status) ? "The new recovery key you saved opens nothing. Delete its file." : nil].compactMap { $0 }
        return news.isEmpty ? nil : news.joined(separator: " ")
    }

    /// A new key was saved, and the change it was for never came through.
    private static func dropped(_ earlier: SyncStatus?, _ status: SyncStatus?) -> Bool {
        guard let earlier, let status, earlier.rotationPending, !status.rotationPending else { return false }
        return earlier.keyVersion == status.keyVersion
    }

    /// What becomes of a change that someone stopped before the server had answered.
    package static func takingBack(_ status: SyncStatus, _ server: String) -> String {
        let what = switch status.change {
        case .adds(let member)?: "stops adding \(inside(member))"
        case .removes(let member)?: "stops removing \(inside(member))"
        case nil: status.rotationPending ? "drops the new recovery key" : "takes it back"
        }
        return "Formola \(what) as soon as \(server) answers. If the server has the change already, "
            + (status.rotationPending ? "it needs the new key you saved, so keep that file until then." : "Formola finishes it and tells you.")
    }

    /// Why the owner's Mac can't go on with a server that lost something, and the way on.
    package static func lost(_ reason: SyncFailure.Reason, _ name: String, _ server: String) -> String {
        (reason == .revoked
            ? "\(server) lost its data, or sync was turned off there and its answer never arrived here."
            : "\(server) is missing something that this Mac already read there, so it probably came back from a backup.")
            + " Everything on this Mac stays. Turn off sync here, then turn it on again and invite your other devices."
    }

    /// A click can't end a break the server asked for.
    package static func welcome(_ date: Date, _ server: String) -> String {
        "\(server) takes changes again at \(when(date)). Formola goes on by itself then."
    }

    package static func when(_ date: Date, now: Date = Date()) -> String {
        Calendar.current.isDate(date, inSameDayAs: now)
            ? date.formatted(date: .omitted, time: .shortened)
            : date.formatted(.dateTime.month(.abbreviated).day().hour().minute())
    }

    /// Why something didn't happen, and what helps.
    package static func failure(_ failure: SyncFailure) -> String {
        switch failure.reason {
        case .authentication: "The server didn't accept that. Codes work once and end after a few minutes. Ask for a new one."
        case .cancelled: "Stopped. Nothing changed."
        case .conflict: "Something changed on another device meanwhile. Try again."
        case .continuity: "Formola can't verify that this Mac holds the newest state of this workspace, so it stopped."
        case .crypto, .unverified: "Formola couldn't verify what the server sent, so it changed nothing."
        case .busy: "Formola is still finishing earlier work with this workspace. Try again in a moment."
        case .domain: "This workspace can't do that."
        case .expired: "Time ran out. Start again for a new code."
        case .incompatible: "The server speaks a different version of Formola's sync."
        case .invalid: "Formola can't use that. Check it for missing or extra characters."
        case .limit: "The server has no more room for this."
        case .large: "This workspace is larger than the 32 MB that one encrypted copy can hold."
        case .offline: "Formola couldn't reach the server. Check the address and your connection."
        case .paused: "Sync is paused. Resume it first."
        case .review: "Look at who gets the edits waiting on this Mac first."
        case .revoked: "The invitation was stopped, or this device was removed."
        case .storage: "This Mac couldn't save that. Check its free space, then try again."
        case .throttled: "The server asked for a break. Try again in \(failure.seconds.map(span) ?? "a few minutes")."
        case .unknown: "Formola couldn't confirm what happened. Look at the current state before you try again."
        case .untrusted: "The server's certificate can't be verified, so Formola didn't connect."
        case .waiting: "The other device isn't ready yet."
        case .locked: "Formola needs its keys from your keychain. Unlock it, then try again."
        case .unavailable: "Formola can't start its sync component in this build."
        case .present: "This Mac already has that workspace."
        case .kit: "That file isn't the recovery key of this workspace."
        case .kitExists: "There is already a file with that name. Choose another name."
        case .kitPlace: "Others can change files in that folder. Choose a place only you can use."
        }
    }

    /// What closing an account came to, or what has to happen first.
    package static func closure(_ answer: AccountClosure) -> String {
        if answer.closed { return "Your account is closed. Everything on this Mac stays. \(draining)" }
        if answer.owned > 0 {
            return "You still own \(answer.owned == 1 ? "a workspace" : "\(answer.owned) workspaces") on Formola's server. Turn off sync there first, on the Mac that turned it on. Every device keeps its copy. If that Mac is lost, this account can't be closed yet."
        }
        if answer.copies { return "Published copies of your issues are still online. Unpublish them first." }
        return "Formola needs a fresh sign-in for this. Sign in again, then close it within 5 minutes."
    }

    private static let draining = "You can sign in again any time. If you had a workspace there, the server has to erase it first, which can take a few days."

    package static func span(_ seconds: Int) -> String {
        switch seconds {
        case ..<90: seconds == 1 ? "1 second" : "\(max(seconds, 1)) seconds"
        case ..<5400: "\((seconds + 59) / 60) minutes"
        default: "\((seconds + 3599) / 3600) hours"
        }
    }

    /// What a run is doing, while nothing is asked of the person.
    @MainActor package static func step(of run: SyncRun) -> String {
        switch run.step {
        case .working: "Connecting"
        case .adding: "Adding the device"
        case .invited: "Waiting for the other device. Six words to compare come next."
        case .arrived, .greeting: "The other device is here. Six words to compare come next."
        case .answered:
            switch run.purpose {
            case .person(let person): "Waiting for \(person) to agree on their screen"
            case .device: "Now agree on the other device too"
            default: "Waiting for the owner to agree on their screen"
            }
        case .admitting: "The owner's device is adding this one"
        case .opening: "Opening the encrypted copy"
        case .sending: "Sending the encrypted copy"
        case .syncing: "Sending and reading changes"
        case .finishing: "Finishing an earlier change"
        case .ending: "Ending the earlier set-up"
        case .kit: "Looking for the encrypted copy"
        case .code: "Waiting for GitHub"
        }
    }
}

// MARK: What a run is about

extension SyncWords {
    /// What the recovery key is good for, and what else it takes.
    package static func key(_ name: String, hosted: Bool) -> String {
        "If every device is lost, this key opens the last encrypted copy of \(name). "
            + (hosted ? "You also sign in with the account that owns it." : "You also need a code from whoever runs the server.")
    }

    private static let keys = "Old issues keep their keys, and new ones get a longer key."

    /// What a copy opened with a recovery key is, and what it isn't.
    package static let recovering = "It opens as a new workspace that only this Mac has. People, issues, comments and Trash are in it. The history of who changed what isn't. \(keys) The encrypted copy on the server stays as it is, and so do other devices."

    /// What someone gives up when this Mac goes on alone. Nil when it can't tell what it
    /// was in the group.
    package static func leaving(_ status: SyncStatus?) -> String {
        if let status, status.publishedGeneration == 0 {
            return "Everything here stays, and nothing was shared. You can turn on sync again later. \(keys)"
        }
        return "Everything here stays, sent or not. " + (status?.owner == true
            ? "This Mac gets no more changes. Only it can add and remove devices, so nobody can do that afterwards."
            : "This Mac gets no more changes, and coming back needs a new invitation."
                + (status == nil ? " If sync was turned on here, nobody can add or remove devices afterwards." : "")) + " \(keys)"
    }

    /// Where the key is that opens the encrypted copy without any of the devices.
    package static func keeper(_ state: SyncModel.State) -> String {
        let use = "opens the last encrypted copy if every device is lost."
        switch state {
        case .unavailable: return "This build can't sync, so there is no encrypted copy to open."
        case .reading: return "Looking at what this Mac keeps."
        case .blocked(let failure): return Self.failure(failure)
        case .on(let status) where !status.retired:
            guard status.owner else {
                return "Whoever turned on sync saved it, on \(status.members.first(where: \.owner)?.label ?? "another device"). It \(use)"
            }
            if status.publishedGeneration == 0 { return "You saved it, but there is no complete encrypted copy to open yet." }
            if status.rotationPending { return "The new key you saved isn't in use yet. Keep both files until it is." }
            return status.keyLost ? "The file of the current key is lost. Make a new one." : "The key you saved \(use)"
        case .off, .halted, .on: return "You save one when you turn on sync. It \(use)"
        }
    }

    /// Which devices can read a workspace, as far as this Mac knows.
    package static func readers(_ state: SyncModel.State) -> String {
        switch state {
        case .reading: return "Looking at what this Mac keeps."
        case .blocked(let failure): return Self.failure(failure)
        case .on(let status) where status.retired: return "Only this Mac gets changes now. Other devices keep the copy they had."
        case .on(let status) where status.publishedGeneration > 0:
            return list(status.everyone.map { $0.label ?? "a device without a name" }) + "."
        case .unavailable, .off, .halted, .on: return "Only this Mac."
        }
    }

    /// What this does and doesn't do, while it is at work.
    package static func nature(_ purpose: SyncRun.Purpose, _ name: String) -> String {
        switch purpose {
        case .turnOn: "\(name) is encrypted on this Mac before anything leaves it."
        case .device, .person: "Nothing is shared until both screens show the same six words."
        case .remove: "Until this is finished, the device may still read new changes."
        case .recipients: "Your edits go out only after you agree."
        case .finish: "Formola sends the new encrypted copy now."
        case .newKey: "The encrypted copy is made again so that only the new key opens it."
        case .checkKey, .updateKey: "This happens on this Mac alone."
        case .end: "Every device keeps its own full copy."
        case .join: "The workspace arrives encrypted and opens only on this Mac."
        case .recover: "The encrypted copy opens on this Mac alone. The server never sees your key."
        case .signIn: "GitHub proves who you are. No workspace opens and no issues are sent."
        case .automatic, .quiet: ""
        }
    }

    /// What the operator of a server runs to admit a workspace, or to let its owner read
    /// the encrypted copy back.
    package static func operatorCommand(_ purpose: SyncRun.Purpose, handle: String) -> String {
        "formola-self-host \(purpose == .recover ? "recovery" : "ticket") DATABASE \(handle)"
    }
}

// MARK: How a run ended

extension SyncWords {
    package struct Ending: Equatable {
        package let title, detail: String
    }

    /// What is true now that a run is over. `name` is the workspace it was about.
    @MainActor package static func ending(of run: SyncRun, in name: String) -> Ending? {
        switch run.outcome {
        case nil: return nil
        case .done where run.late:
            return Ending(title: run.purpose == .recover ? "Recovered" : "You're in",
                          detail: "Everything is on this Mac now, but it isn't open. Choose it from your list of workspaces.")
        case .done: return run.purpose == .finish ? finished(run, name) : done(run.purpose, run.status, name)
        case .failed(let failure):
            if let ending = halfDone(run) ?? notBegun(run, failure) { return ending }
            if run.purpose == .updateKey, run.savedKey {
                return Ending(title: "The updated file was saved", detail: "Formola stopped after that. The key in it is the same, so you can keep it or delete it.")
            }
            let earlier = earlier(failure, run, name)
            if run.isUnclear || failure.reason == .unknown && earlier == nil {
                return Ending(title: "Formola couldn't confirm this", detail: out(run) + unclear(failure, run))
            }
            let why = (run.hosted ? declined(failure.reason, run) : nil)
                ?? earlier ?? refusal(failure.reason, run, name) ?? Self.failure(failure)
            // The server refuses this device only as long as nobody added it.
            return Ending(title: undone(run.purpose), detail: out(run) + why + unused(run, failure) + (failure.reason == .revoked ? "" : seen(run)))
        }
    }

    /// The server may have done it, or this Mac can't read what it kept. Neither is a
    /// reason to say that nothing happened.
    @MainActor private static func unclear(_ failure: SyncFailure, _ run: SyncRun) -> String {
        if run.isUnclear {
            return (failure.reason == .cancelled ? "" : Self.failure(failure) + " ") + "Formola can't tell yet how far this got."
                + (run.savedKey ? " Keep the file of the key you just saved until it can." : "")
        }
        if run.purpose == .end {
            return "Sync may be off on the server already, but its answer never arrived here. Turn it off once more to be sure."
        }
        return Self.failure(failure) + unused(run, failure) + seen(run)
    }

    /// The server has part of it, or gets it without anyone asking again. Saying that
    /// nothing changed would be wrong.
    @MainActor private static func halfDone(_ run: SyncRun) -> Ending? {
        guard let status = run.status, run.isHalfDone else { return nil }
        let server = server(status.origin, hosted: status.hosted)
        if status.stopped { return Ending(title: "Stopped", detail: out(run) + takingBack(status, server)) }
        switch status.change {
        case .adds(let member)?:
            return Ending(title: "Not finished yet",
                          detail: "\(device(member)) is still being added. Formola goes on with that the next time it syncs, and tells you if it doesn't work out. If you changed your mind, remove it afterwards.")
        case .removes(let member)?:
            return Ending(title: "Removal pending", detail: out(run) + (status.rotationPending
                ? "Until you choose Finish, \(inside(member)) may still read new changes. The new key is saved, so keep its file."
                : "\(device(member)) may still read new changes until Formola finishes this with \(server)."))
        case nil where status.rotationPending:
            return Ending(title: "The new key isn't in use yet",
                          detail: out(run) + "It's saved, but \(server) doesn't have the copy it opens yet. Keep both files, then choose Finish.")
        case nil: return nil
        }
    }

    /// Only one change to the group goes on at a time, and an earlier one still does. What
    /// was asked for now has to wait, and nobody does it later by itself.
    @MainActor private static func notBegun(_ run: SyncRun, _ failure: SyncFailure) -> Ending? {
        guard let status = run.status, status.checkpointPending, !run.isHalfDone, !run.isUnclear, !run.signedOut else { return nil }
        let title: String
        switch run.purpose {
        case .remove:
            let names = status.members.filter { run.targets.contains($0.device) }.map(device)
            title = names.count == 1 ? "\(names[0]) wasn't removed" : "\(names.count) devices weren't removed"
        case .newKey: title = "No new key was made"
        case .device, .person: title = undone(run.purpose)
        default: return nil
        }
        return Ending(title: title, detail: out(run) + ahead(status, failure))
    }

    /// The change that stands in front of what someone asked for, and what they can do.
    private static func ahead(_ status: SyncStatus, _ failure: SyncFailure) -> String {
        let change = switch status.change {
        case _ where status.stopped: "\(server(status.origin, hosted: status.hosted)) hasn't said yet whether it had the change you stopped."
        case .adds(let member)?: "Formola is still adding \(inside(member))."
        case .removes(let member)?: "Formola is still removing \(inside(member))."
        case nil: status.rotationPending ? "The new recovery key you saved isn't in use yet." : "Formola is still sending a new encrypted copy."
        }
        let why = [.conflict, .cancelled, .unknown].contains(failure.reason) ? "" : " " + Self.failure(failure)
        return change + why + (status.rotationPending && !status.stopped
            ? " Choose Finish first, then try this again." : " Try this again once that is finished.")
    }

    /// Devices go one at a time, so some can be out although the run failed.
    @MainActor private static func out(_ run: SyncRun) -> String {
        guard !run.removed.isEmpty else { return "" }
        let names = run.removed.enumerated().map { $1 ?? ($0 == 0 ? "One device" : "one device") }
        return "\(list(names)) \(names.count == 1 ? "is" : "are") out already. "
    }

    /// Its file would only confuse someone later.
    @MainActor private static func unused(_ run: SyncRun, _ failure: SyncFailure) -> String {
        let isShared = run.status?.retired == false
        // Someone made another new key before the one they had saved came into use.
        let earlier = run.purpose == .newKey && dropped(run.before, run.status)
        guard run.savedKey else {
            return earlier ? " The new key you saved before this opens nothing. Delete its file." : ""
        }
        switch run.purpose {
        // A key that no longer fits says so itself.
        case .turnOn where failure.reason == .conflict: return ""
        case .turnOn where !isShared || isEarlier(run): return " The key you just saved opens nothing. Delete its file."
        case .newKey where isShared, .remove where isShared:
            return (earlier ? " Neither of the new keys you saved is in use. Delete both files" : " The key you just saved isn't in use. Delete its file")
                + (run.status?.keyLost == true ? "." : " and keep the \(earlier ? "one from before" : "earlier one").")
        default: return ""
        }
    }

    /// Someone started over and stopped before the new group took the place of the one
    /// they had begun with.
    @MainActor private static func isEarlier(_ run: SyncRun) -> Bool {
        run.savedKey && run.before != nil && run.before?.handle == run.status?.handle
    }

    /// The words matched here, so the owner's device may have let this one in all the same.
    @MainActor private static func seen(_ run: SyncRun) -> String {
        run.purpose == .join && run.agreed ? " The owner may still see this Mac in the list of devices and can remove it there." : ""
    }

    /// What Formola's service means. It knows accounts, and codes from nobody.
    @MainActor private static func declined(_ reason: SyncFailure.Reason, _ run: SyncRun) -> String? {
        if run.signedOut { return "Your sign-in on this Mac ended, so nothing was done. Sign in again, then go on." }
        return switch (run.purpose, reason) {
        case (.turnOn, .revoked): "Setting it up took too long, so its place on Formola's server ran out. Start over with a new key."
        case (.turnOn, .limit):
            "Formola's server has no free place. An account can have two workspaces there, and one you just turned off can take a few days to make room. Go on working on this Mac, or use a server of your own."
        case (.device, .revoked) where !run.invited, (.person, .revoked) where !run.invited:
            "Formola's server doesn't know that account code. Have them sign in, then read you the code again."
        case (.device, .limit) where !run.invited, (.person, .limit) where !run.invited:
            "That account is in eight workspaces on Formola's server, which is the most. An owner has to remove them from one first."
        case (.join, .revoked) where !run.agreed:
            "The server refused this invitation. It may be used, stopped or too old, or made for another account. Ask for a new one."
        case (.recover, .revoked):
            "Either another account owns the workspace this key is for, or its sync was turned off, so the server no longer hands out the copy. If another account owns it, sign in with that one and open your key again."
        case (.end, .conflict): "Something changed meanwhile, or published copies of issues are still online. Take those down first, then try again."
        case (.signIn, .authentication): nil
        case (_, .authentication): "This belongs to a different account than the one signed in now. Sign in with that one, then try again."
        default: nil
        }
    }

    /// Nothing new begins while another server may still hold a part of this workspace.
    @MainActor private static func earlier(_ failure: SyncFailure, _ run: SyncRun, _ name: String) -> String? {
        guard run.step == .ending, failure.reason != .cancelled, let status = run.status else { return nil }
        let why = switch failure.reason {
        case .authentication where status.hosted: "Sign in with the account you began with, then start over."
        case .unknown: "It may have ended already, but the server's answer never arrived here. Start over once more to be sure."
        default: Self.failure(failure)
        }
        return "The earlier set-up has to end on \(server(status.origin, hosted: status.hosted)) first. \(why) You can also keep \(name) on this Mac only."
    }

    private static func undone(_ purpose: SyncRun.Purpose) -> String {
        switch purpose {
        case .turnOn: "Sync isn't on yet"
        case .device: "No device was added"
        case .person(let person): "\(person) was not added"
        case .remove: "Removing didn't finish"
        case .recipients: "Your edits still wait here"
        case .finish: "The change isn't finished"
        case .newKey: "The new key isn't in use"
        case .checkKey: "This key wasn't confirmed"
        case .updateKey: "No new file was saved"
        case .end: "Sync is still on"
        case .join: "This Mac didn't join"
        case .recover: "Nothing was recovered"
        case .signIn: "You're not signed in"
        case .automatic, .quiet: "That didn't work"
        }
    }

    /// One refusal means different things when joining, recovering or inviting.
    @MainActor private static func refusal(_ reason: SyncFailure.Reason, _ run: SyncRun, _ name: String) -> String? {
        switch (run.purpose, reason) {
        case (.turnOn, .cancelled) where run.status?.retired == false && isEarlier(run):
            "The set-up you began earlier still waits, with the key you saved then. You can finish it any time."
        // The key is saved from here on, and sending may have begun.
        case (.turnOn, .cancelled) where run.status?.retired == false:
            "Your recovery key is saved, but the encrypted copy isn't complete on the server, so nothing syncs yet. You can finish any time."
        case (.turnOn, .cancelled):
            run.status == nil ? "Nothing was sent. \(name) is only on this Mac." : "Nothing was sent, and sync stays off."
        case (.turnOn, .conflict): "\(name) changed while you saved the key, so that key doesn't fit. Delete it and start again."
        case (.turnOn, .limit): "This server has no room for another workspace. Go on working on this Mac, or choose another server."
        case (.turnOn, .expired): "Setting it up took too long, so its place on the server ran out. Start again and save the new key."

        case (.device, .cancelled), (.person, .cancelled): "Nothing was shared. Start again for a new invitation."
        case (.device, .expired), (.person, .expired): "Nobody joined in time, so nothing was shared. Start again for a new invitation."
        case (.device, .revoked) where !run.invited, (.person, .revoked) where !run.invited:
            run.status.map { lost(reason, name, server($0.origin, hosted: $0.hosted)) }
        case (.device, .revoked), (.person, .revoked): "The other side stopped, so nothing was shared. Start again for a new invitation."
        case (.device, .unverified), (.person, .unverified), (.device, .authentication), (.person, .authentication):
            "The other device couldn't prove it's the invited one, so nothing was shared."
        case (.device, .conflict), (.person, .conflict): "\(name) changed while the other device joined. Start again for a new invitation."
        case (.device, .limit), (.person, .limit): "This workspace has no room for another device. Remove one first."

        case (.join, .cancelled): "This Mac got no issues."
        case (.join, .expired): "The invitation ran out. Ask for a new one."
        case (.join, .revoked):
            run.agreed ? "The other side stopped, so nothing was shared. Ask for a new invitation."
                : "The server refused this invitation. It may be used, stopped or too old. Ask for a new one."
        case (.join, .continuity): "This server doesn't know the invitation. Check the address, or ask for a new one."
        case (.join, .unverified), (.join, .authentication):
            "The two devices couldn't verify each other, so nothing was shared. Ask for a new invitation."
        case (.join, .limit): "The workspace has no room for another device. Its owner can remove one first."

        case (.recover, .cancelled): "The encrypted copy stays as it is, and nothing changed on this Mac."
        case (.recover, .revoked), (.recover, .authentication):
            "The server refused. Codes work once and for 5 minutes. Get a new one, then try again."
        case (.recover, .continuity):
            "The server has an older copy than this file knows of, probably from a backup. An earlier file of the same key can still open it."
        case (.recover, .crypto), (.recover, .unverified): "The copy on the server doesn't fit this key."

        case (.signIn, .cancelled): "Nothing changed. Formola works without an account."
        case (.signIn, .expired): "The code ran out. Start again for a new one."
        case (.signIn, .conflict): "This account was closed, and the server is still erasing what it had. That can take a few days. Sign in again after that."
        case (.signIn, .limit): "Formola's service has no room for new accounts right now. Go on working on this Mac."

        case (.remove, .cancelled) where !run.removed.isEmpty: "No other device was removed."
        case (.recipients, .cancelled): "Nobody new gets them until you agree."
        case (.recipients, .domain): "Something was written on this Mac meanwhile, so nothing was sent. Look at who gets it again."
        case (.newKey, .cancelled) where run.status?.keyLost == true:
            "Nobody can open the newest encrypted copy until you make a new key."
        case (.newKey, .cancelled): "Your key opens the encrypted copy as before."
        case (.checkKey, .waiting), (.updateKey, .waiting):
            "This is the new key you saved. It isn't in use yet, so keep both files until it is."
        case (.checkKey, .conflict), (.updateKey, .conflict): run.status.map { "The key fits. " + ahead($0, SyncFailure(reason)) }
        case (.checkKey, .continuity), (.checkKey, .crypto), (.checkKey, .domain), (.checkKey, .unverified),
             (.updateKey, .continuity), (.updateKey, .crypto), (.updateKey, .domain), (.updateKey, .unverified):
            failure(SyncFailure(.kit))
        case (.remove, .revoked), (.newKey, .revoked), (.finish, .revoked), (.device, .continuity), (.person, .continuity),
             (.remove, .continuity), (.newKey, .continuity), (.finish, .continuity):
            run.status.map { lost(reason, name, server($0.origin, hosted: $0.hosted)) }
        default: nil
        }
    }

    private static let isInUse = "The new recovery key is in use"
    private static let oldKey = "The old one opens only copies made before now. Delete it."

    /// A change that waited came through: what it was, and which key counts from now on.
    @MainActor private static func finished(_ run: SyncRun, _ name: String) -> Ending {
        let what: String? = switch run.before?.change {
        case .adds(let member)?: "\(device(member)) was added"
        case .removes(let member)?: "\(device(member)) was removed"
        case nil: nil
        }
        guard run.before?.rotationPending == true else {
            let ending = done(.finish, run.status, name)
            return what.map { Ending(title: $0, detail: ending.detail) } ?? ending
        }
        return Ending(title: what ?? isInUse, detail: what == nil ? oldKey : "\(isInUse). \(oldKey)")
    }

    private static func done(_ purpose: SyncRun.Purpose, _ status: SyncStatus?, _ name: String) -> Ending {
        switch purpose {
        case .turnOn: Ending(title: "\(name) is syncing", detail: "This Mac is the only device so far. Add one when you need it.")
        case .device:
            Ending(title: "The device was added",
                   detail: "It gets every issue in \(name) and stays up to date by itself. History from before isn't included.")
        case .person(let person):
            Ending(title: "\(person) was added",
                   detail: "They can see and change every issue in \(name). Remove people in Settings, under Account.")
        case .remove:
            Ending(title: "Removed", detail: "It can't read what is written from now on. The copy it already has stays there until someone deletes it.")
        case .recipients: Ending(title: "Your edits can go now", detail: "Formola sends them to everyone in \(name).")
        case .finish: Ending(title: "Finished", detail: "\(name) syncs as usual.")
        case .newKey: Ending(title: isInUse, detail: oldKey)
        case .checkKey:
            if let status, let floor = status.verifiedKitFloor, floor < status.publishedGeneration {
                Ending(title: "The key is right, its file is older",
                       detail: "It opens \(name). Save an updated file so it also recognizes the newest encrypted copy.")
            } else {
                Ending(title: "The key is right", detail: "It opens the newest encrypted copy of \(name)"
                       + (status?.publishedSeconds.map { ", from \(when(Date(timeIntervalSince1970: Double($0))))." } ?? "."))
            }
        case .updateKey: Ending(title: "Saved", detail: "Use this file from now on. The key in it is the same.")
        case .end: Ending(title: "Sync is off", detail: "Every device keeps its own full copy of \(name).")
        case .join:
            Ending(title: "You're in",
                   detail: "Every issue is on this Mac now and stays up to date by itself. History from before you joined isn't included.")
        case .recover: Ending(title: "Recovered", detail: "It is a workspace of its own now. Turn on sync to use it on more devices.")
        case .signIn: Ending(title: "Signed in", detail: "Signing in opened no workspace and sent no issues.")
        case .automatic, .quiet: Ending(title: "Done", detail: "")
        }
    }
}
