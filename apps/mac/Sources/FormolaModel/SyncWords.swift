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

    package static func span(_ seconds: Int) -> String {
        switch seconds {
        case ..<90: seconds == 1 ? "1 second" : "\(max(seconds, 1)) seconds"
        case ..<5400: "\((seconds + 59) / 60) minutes"
        default: "\((seconds + 3599) / 3600) hours"
        }
    }

    /// What a run is doing, while nothing is asked of the person.
    package static func step(_ step: SyncStep) -> String {
        switch step {
        case .working: "Connecting"
        case .adding: "Preparing the invitation"
        case .invited: "Waiting for the other device. Six words to compare come next."
        case .arrived, .greeting: "The other device is here. Six words to compare come next."
        case .answered: "Waiting for the owner to agree on the other screen"
        case .admitting: "Adding the device"
        case .opening: "Opening the encrypted copy"
        case .sending: "Sending the encrypted copy"
        case .syncing: "Sending and reading changes"
        case .finishing: "Finishing an earlier change"
        case .kit: "Looking for the encrypted copy"
        case .code: "Waiting for GitHub"
        }
    }
}

/// Where this workspace's changes are, in one line, with what a person can do about it.
package struct SyncGlance: Equatable {
    package enum Tone { case quiet, waiting, working, good, attention }
    package enum Action: Equatable {
        case turnOn, finishSetUp, signIn, reconnect, resume, syncNow, tryAgain, stop
        case reviewRecipients, finishChange, separate, open(String)

        package var title: String {
            switch self {
            case .turnOn: "Turn on sync"
            case .finishSetUp: "Finish"
            case .signIn: "Sign in"
            case .reconnect: "Reconnect"
            case .resume: "Resume sync"
            case .syncNow: "Sync now"
            case .tryAgain: "Try again"
            case .stop: "Stop"
            case .reviewRecipients: "Look at who gets them"
            case .finishChange: "Finish"
            case .separate: "Keep as my own"
            case .open: "Review conflict"
            }
        }
    }

    package let tone: Tone
    package let text: String
    package let detail: String
    package var action: Action?
    /// Who keeps the copy. Nil while there is none.
    package var server: String?

    init(_ tone: Tone, _ text: String, _ detail: String, _ action: Action? = nil) {
        self.tone = tone
        self.text = text
        self.detail = detail
        self.action = action
    }
}

extension SyncModel {
    package var server: String? { status.map { SyncWords.server($0.origin, hosted: $0.hosted) } }

    package var glance: SyncGlance {
        var glance = summary
        if let status, !status.retired { glance.server = server }
        return glance
    }

    private var summary: SyncGlance {
        let home = workspace?.savedOnce == true ? "Saved on this Mac" : "On this Mac"
        let name = workspace?.name ?? "This workspace"
        switch state {
        case .unavailable:
            return SyncGlance(.quiet, home, "\(name) lives only on this Mac. This build can't sync.")
        case .reading: return SyncGlance(.quiet, home, "\(name) is on this Mac.")
        case .off where workspace?.settings?.sample == true:
            return SyncGlance(.quiet, home, "The sample stays on this Mac. Create your own workspace to use it on more devices.")
        case .off:
            return SyncGlance(.quiet, home, "\(name) lives only on this Mac. Turn on sync to use it on your other devices.", .turnOn)
        case .halted:
            return SyncGlance(.attention, "Finish turning on sync",
                              "Setting it up stopped before anything was sent. \(name) is only on this Mac.", .finishSetUp)
        case .blocked(let failure):
            return SyncGlance(.attention, "Sync paused", SyncWords.failure(failure) + " Your issues stay on this Mac.",
                              failure.reason == .continuity || failure.reason == .revoked ? .separate : .tryAgain)
        case .on(let status): return summary(status, home: home, name: name)
        }
    }

    private func summary(_ status: SyncStatus, home: String, name: String) -> SyncGlance {
        let server = server ?? "the server"
        let edits = waiting == 0 ? "" : " \(SyncWords.changes(waiting)) \(waiting == 1 ? "waits" : "wait") here."
        if status.retired {
            return SyncGlance(.quiet, home, "Sync was turned off for \(name). Every device keeps its own copy.",
                              status.owner ? .turnOn : .separate)
        }
        if status.publishedGeneration == 0 {
            return SyncGlance(.attention, "Finish turning on sync",
                              "The encrypted copy isn't on \(server) yet, so nothing syncs. Your recovery key is saved.", .finishSetUp)
        }
        if status.unlinked {
            return SyncGlance(.waiting, status.hosted ? "Signed out. Edits stay here." : "Disconnected. Edits stay here.",
                              "This Mac no longer talks to \(server).\(edits) Other devices go on syncing.",
                              status.hosted ? .signIn : .reconnect)
        }
        if background != nil {
            return waiting == 0
                ? SyncGlance(.working, "Checking changes", "Reading changes from your other devices before calling it synced.", .stop)
                : SyncGlance(.working, "Sending \(SyncWords.changes(waiting))", "Sending this Mac's changes and checking for new ones.", .stop)
        }
        if status.paused {
            return SyncGlance(.waiting, waiting == 0 ? "Sync paused" : "Sync paused · \(waiting) waiting",
                              "Nothing sends or arrives while paused. Edits stay on this Mac.", .resume)
        }
        if let problem { return summary(problem, status, server: server, edits: edits, name: name) }
        if needsRecipientReview {
            return SyncGlance(.attention, "Look at who gets your edits",
                              "Someone new can read \(name). \(SyncWords.changes(waiting)) made here \(waiting == 1 ? "waits" : "wait") until you've looked.",
                              .reviewRecipients)
        }
        if status.rotationPending {
            return SyncGlance(.attention, "Finish changing the recovery key",
                              "The new key is saved, but \(server) doesn't have the matching copy yet.", .finishChange)
        }
        if waiting > 0 {
            return SyncGlance(.waiting, "Pending sync · \(waiting)",
                              "\(SyncWords.changes(waiting)) \(waiting == 1 ? "is" : "are") saved on this Mac and \(waiting == 1 ? "hasn't" : "haven't") reached \(server) yet.", .syncNow)
        }
        if let conflicts, let first = conflicts.first.first {
            return SyncGlance(.attention, conflicts.total == 1 ? "Synced · 1 conflict to review" : "Synced · \(conflicts.total) conflicts to review",
                              "\(first.key) has two versions from two devices. Choose one on the issue. Everything else is synced.",
                              .open(first.issue))
        }
        guard let checked else {
            return SyncGlance(.waiting, "Not checked yet", "This Mac hasn't compared \(name) with \(server) yet.", .syncNow)
        }
        return SyncGlance(.good, justChecked ? "Synced · just now" : "Synced · \(SyncWords.when(checked))",
                          "This Mac checked for changes then. Other devices may be offline.", .syncNow)
    }

    private func summary(_ problem: SyncFailure, _ status: SyncStatus, server: String, edits: String, name: String) -> SyncGlance {
        switch problem.reason {
        case .offline:
            return SyncGlance(.waiting, "Connection lost. Edits stay here.",
                              "Couldn't reach \(server).\(edits) They send when the connection returns.", .tryAgain)
        case .revoked:
            return SyncGlance(.attention, "This Mac can't sync \(name) any more",
                              "It was removed from the group. Everything on this Mac stays, sent or not. Keep it as a workspace of your own, or ask the owner for a new invitation.", .separate)
        case .authentication where status.hosted, .expired where status.hosted:
            return SyncGlance(.waiting, "Signed out. Edits stay here.",
                              "Your sign-in on this Mac ended.\(edits) Sign in with GitHub to go on.", .signIn)
        case .throttled, .limit:
            return SyncGlance(.waiting, "Sync paused. \(server) is full.",
                              "It takes no more changes for now.\(edits) Formola tries again later.", .tryAgain)
        case .continuity, .crypto:
            return SyncGlance(.attention, "Sync paused. Could not verify these changes.",
                              SyncWords.failure(problem) + " Everything on this Mac stays.", .separate)
        default:
            return SyncGlance(.waiting, "Sync paused", SyncWords.failure(problem) + edits, .tryAgain)
        }
    }
}
