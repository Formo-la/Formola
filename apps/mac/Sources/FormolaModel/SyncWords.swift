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
        case .crypto: "Formola couldn't verify what the server sent, so it changed nothing."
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
        case .throttled: "The server asked for a break. Try again in \(span(failure.seconds ?? 60))."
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
        if answer.closed { return "Your account is closed. Everything on this Mac stays. You can sign up again in about a day." }
        if answer.owned > 0 {
            return "You still own \(answer.owned == 1 ? "a workspace" : "\(answer.owned) workspaces") on Formola's server. Turn off sync there first, on a device that has it. Every device keeps its copy."
        }
        if answer.copies { return "Published copies of your issues are still online. Unpublish them first." }
        return "Formola needs a fresh sign-in for this. Sign in again, then close it within 5 minutes."
    }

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
        case .kit: "Looking for the encrypted copy"
        case .code: "Waiting for GitHub"
        }
    }
}

// MARK: What a run is about

extension SyncWords {
    /// What this does and doesn't do, while it is at work.
    package static func nature(_ purpose: SyncRun.Purpose, _ name: String) -> String {
        switch purpose {
        case .turnOn: "\(name) is encrypted on this Mac before anything leaves it."
        case .device, .person: "Nothing is shared until both screens show the same six words."
        case .remove: "Their devices get nothing that is written from now on."
        case .recipients, .finish: "Everything stays on this Mac meanwhile."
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
        case nil: nil
        case .done: done(run.purpose, run.status, name)
        case .failed(let failure) where failure.reason == .unknown:
            Ending(title: "Formola couldn't confirm this", detail: Self.failure(failure))
        case .failed(let failure):
            Ending(title: undone(run.purpose),
                   detail: (run.hosted ? declined(failure.reason, run) : nil)
                       ?? refusal(failure.reason, run.purpose, name) ?? Self.failure(failure))
        }
    }

    /// What Formola's service means. It knows accounts, and codes from nobody.
    @MainActor private static func declined(_ reason: SyncFailure.Reason, _ run: SyncRun) -> String? {
        if run.signedOut { return "Your sign-in on this Mac ended, so nothing was done. Sign in again, then go on." }
        return switch (run.purpose, reason) {
        case (.turnOn, .revoked): "Setting it up took too long, so its place on Formola's server ran out. Start over with a new key."
        case (.turnOn, .limit):
            "Formola's server has no free place. An account can have two workspaces there, and one you just turned off can take a day to make room. Go on working on this Mac, or use a server of your own."
        case (.device, .revoked) where !run.invited, (.person, .revoked) where !run.invited:
            "Formola's server doesn't know that account code. Have them sign in, then read you the code again."
        case (.device, .limit) where !run.invited, (.person, .limit) where !run.invited:
            "That account is in eight workspaces on Formola's server, which is the most. An owner has to remove them from one first."
        case (.join, .revoked):
            "The server refused this invitation. It may be used, stopped or too old, or made for another account. Ask for a new one."
        case (.recover, .revoked):
            "Either another account owns the workspace this key is for, or its sync was turned off, so the server no longer hands out the copy. If another account owns it, sign in with that one and open your key again."
        // Between two devices it is about them, and not about the account.
        case (.device, .authentication), (.person, .authentication), (.join, .authentication), (.signIn, .authentication): nil
        case (_, .authentication): "This belongs to a different account than the one signed in now. Sign in with that one, then try again."
        default: nil
        }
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
    private static func refusal(_ reason: SyncFailure.Reason, _ purpose: SyncRun.Purpose, _ name: String) -> String? {
        switch (purpose, reason) {
        case (.turnOn, .cancelled): "Nothing was sent. \(name) is only on this Mac."
        case (.turnOn, .conflict): "\(name) changed while you saved the key, so that key doesn't fit. Delete it and start again."
        case (.turnOn, .limit): "This server has no room for another workspace. Go on working on this Mac, or choose another server."
        case (.turnOn, .expired): "Setting it up took too long, so its place on the server ran out. Start again and save the new key."

        case (.device, .cancelled), (.person, .cancelled): "Nothing was shared. Start again for a new invitation."
        case (.device, .expired), (.person, .expired): "Nobody joined in time, so nothing was shared. Start again for a new invitation."
        case (.device, .revoked), (.person, .revoked): "The other side stopped, so nothing was shared. Start again for a new invitation."
        case (.device, .authentication), (.person, .authentication):
            "The other device couldn't prove it's the invited one, so nothing was shared."
        case (.device, .conflict), (.person, .conflict): "\(name) changed while the other device joined. Start again for a new invitation."
        case (.device, .limit), (.person, .limit): "This workspace has no room for another device. Remove one first."

        case (.join, .cancelled): "This Mac was not added and got no issues."
        case (.join, .expired): "The invitation ran out. Ask for a new one."
        case (.join, .revoked): "The server refused this invitation. It may be used, stopped or too old. Ask for a new one."
        case (.join, .continuity): "This server doesn't know the invitation. Check the address, or ask for a new one."
        case (.join, .authentication): "The two devices couldn't verify each other, so nothing was shared. Ask for a new invitation."
        case (.join, .limit): "The workspace has no room for another device. Its owner can remove one first."

        case (.recover, .cancelled): "The encrypted copy stays as it is, and nothing changed on this Mac."
        case (.recover, .revoked), (.recover, .authentication):
            "The server refused. Codes work once and for 5 minutes. Get a new one, then try again."
        case (.recover, .continuity), (.recover, .crypto): "The copy on the server doesn't fit this key."

        case (.signIn, .cancelled): "Nothing changed. Formola works without an account."
        case (.signIn, .expired): "The code ran out. Start again for a new one."
        case (.signIn, .conflict): "This account is being closed. That can take a day. Sign in again after that."
        case (.signIn, .limit): "Formola's service has no room for new accounts right now. Go on working on this Mac."

        case (.recipients, .cancelled): "Nobody new gets them until you agree."
        case (.checkKey, .conflict): "The key fits, but a change to the group isn't finished. Sync first, then check again."
        case (.checkKey, .continuity), (.checkKey, .crypto), (.checkKey, .domain),
             (.updateKey, .continuity), (.updateKey, .crypto), (.updateKey, .domain): failure(SyncFailure(.kit))
        default: nil
        }
    }

    private static func done(_ purpose: SyncRun.Purpose, _ status: SyncStatus?, _ name: String) -> Ending {
        switch purpose {
        case .turnOn: Ending(title: "\(name) is syncing", detail: "This Mac is the only device so far. Add one when you need it.")
        case .device: Ending(title: "The device was added", detail: "It has everything in \(name) now and stays up to date by itself.")
        case .person(let person):
            Ending(title: "\(person) was added",
                   detail: "They can see and change every issue in \(name). Remove people in Settings, under Account.")
        case .remove:
            Ending(title: "Removed", detail: "It can't read what is written from now on. The copy it already has stays there until someone deletes it.")
        case .recipients: Ending(title: "Sent", detail: "Everyone in \(name) gets your edits.")
        case .finish: Ending(title: "Finished", detail: "\(name) syncs as usual.")
        case .newKey: Ending(title: "The new recovery key is in use", detail: "The old one opens only copies made before now. Delete it.")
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
        case .join: Ending(title: "You're in", detail: "Everything is on this Mac now and stays up to date by itself.")
        case .recover: Ending(title: "Recovered", detail: "It is a workspace of its own now. Turn on sync to use it on more devices.")
        case .signIn: Ending(title: "Signed in", detail: "Signing in opened no workspace and sent no issues.")
        case .automatic, .quiet: Ending(title: "Done", detail: "")
        }
    }
}
