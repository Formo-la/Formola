import Foundation
import FormolaProcess

/// Where this workspace's changes are, in one line, with what a person can do about it.
package struct SyncGlance: Equatable {
    /// `still` is set up but not talking to its server now. `waiting` has edits to send.
    package enum Tone { case quiet, still, waiting, working, good, attention }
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
            return needsSignIn ? signedOut(edits, name)
                : SyncGlance(.still, "Disconnected. Edits stay here.",
                             "This Mac no longer talks to \(server).\(edits) Other devices go on syncing.", .reconnect)
        }
        if background != nil {
            return waiting == 0
                ? SyncGlance(.working, "Checking changes", "Reading changes from your other devices before calling it synced.", .stop)
                : SyncGlance(.working, "Sending \(SyncWords.changes(waiting))", "Sending this Mac's changes and checking for new ones.", .stop)
        }
        if status.paused {
            return SyncGlance(.still, waiting == 0 ? "Sync paused" : "Sync paused · \(waiting) waiting",
                              "Nothing sends or arrives while paused. Edits stay on this Mac.", .resume)
        }
        if needsSignIn { return signedOut(edits, name) }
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
            return SyncGlance(.still, "Not checked yet", "This Mac hasn't compared \(name) with \(server) yet.", .syncNow)
        }
        return SyncGlance(.good, justChecked ? "Synced · just now" : "Synced · \(SyncWords.when(checked))",
                          "This Mac checked for changes then. Other devices may be offline.", .syncNow)
    }

    private func signedOut(_ edits: String, _ name: String) -> SyncGlance {
        if let otherAccount {
            let login = otherAccount.login.map { "@\($0)" } ?? "the one signed in now"
            return SyncGlance(.still, "Another account is signed in",
                              "\(name) belongs to a different account than \(login), so nothing is sent.\(edits) Sign in with its own to go on.", .signIn)
        }
        return SyncGlance(.still, "Signed out. Edits stay here.",
                          "This Mac isn't signed in to Formola's server any more.\(edits) Sign in with GitHub to go on.", .signIn)
    }

    private func summary(_ problem: SyncFailure, _ status: SyncStatus, server: String, edits: String, name: String) -> SyncGlance {
        switch problem.reason {
        case .offline:
            return SyncGlance(.still, "Connection lost. Edits stay here.",
                              "Couldn't reach \(server).\(edits) They send when the connection returns.", .tryAgain)
        case .revoked:
            return SyncGlance(.attention, "This Mac can't sync \(name) any more",
                              "It was removed from the group. Everything on this Mac stays, sent or not. Keep it as a workspace of your own, or ask the owner for a new invitation.", .separate)
        case .authentication where status.hosted, .expired where status.hosted:
            return SyncGlance(.still, "Signed out. Edits stay here.",
                              "\(server) didn't accept this Mac's sign-in.\(edits) Sign in with GitHub to go on.", .signIn)
        case .throttled:
            return SyncGlance(.still, "Sync paused. \(server) asked for a break.",
                              "It takes changes again in about \(SyncWords.span(problem.seconds ?? 60)).\(edits) Formola tries again by itself.", .tryAgain)
        case .limit:
            return SyncGlance(.still, "Sync paused. \(server) is full.",
                              "It has no more room for \(name).\(edits) Formola tries again later.", .tryAgain)
        case .large:
            return SyncGlance(.attention, "Sync paused. \(name) is too large.",
                              "One encrypted copy holds at most 32 MB.\(edits) Everything stays on this Mac.", .tryAgain)
        case .continuity, .crypto:
            return SyncGlance(.attention, "Sync paused. Could not verify these changes.",
                              SyncWords.failure(problem) + " Everything on this Mac stays.", .separate)
        default:
            return SyncGlance(.still, "Sync paused", SyncWords.failure(problem) + edits, .tryAgain)
        }
    }
}
