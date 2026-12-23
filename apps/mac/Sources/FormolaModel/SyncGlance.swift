import Foundation
import FormolaProcess

/// Where this workspace's changes are, in one line, with what a person can do about it.
package struct SyncGlance: Equatable {
    /// `still` is set up but not talking to its server now. `waiting` has edits to send.
    package enum Tone { case quiet, still, waiting, working, good, attention }
    package enum Action: Equatable {
        case turnOn, turnOff, finishSetUp, signIn, reconnect, resume, syncNow, tryAgain, stop
        case reviewRecipients, finishChange, newKey, separate, open(String)

        package var title: String {
            switch self {
            case .turnOn: "Turn on sync"
            case .turnOff: "Turn off sync"
            case .finishSetUp: "Finish"
            case .signIn: "Sign in"
            case .reconnect: "Reconnect"
            case .resume: "Resume sync"
            case .syncNow: "Sync now"
            case .tryAgain: "Try again"
            case .stop: "Stop"
            case .reviewRecipients: "Look at who gets them"
            case .finishChange: "Finish"
            case .newKey: "Make a new key"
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
        let alone = run.flatMap { $0.isLeft && !$0.isOver ? $0 : nil }
        return SyncFacts(
            state: state, name: workspace?.name ?? "This workspace", saved: workspace?.savedOnce == true,
            sample: workspace?.settings?.sample == true, syncing: background != nil,
            alone: alone.map(SyncWords.step(of:)), waiting: waiting, progress: progress, problem: obstacle,
            welcome: welcome, needsSignIn: needsSignIn, otherAccount: otherAccount, needsReview: needsRecipientReview,
            conflicts: conflicts, checked: checked, justChecked: justChecked).glance
    }
}

/// What this Mac knows about a workspace and its server, as far as one line needs it.
struct SyncFacts {
    var state: SyncModel.State
    var name = "This workspace"
    /// A change was confirmed on this Mac since it was opened.
    var saved = false
    var sample = false
    /// A run by itself is open.
    var syncing = false
    /// What a run someone started is doing, when its window is closed.
    var alone: String?
    var waiting = 0
    var progress: SyncStatus.Progress?
    var problem: SyncFailure?
    /// When the server takes changes again, if it said so.
    var welcome: Date?
    var needsSignIn = false
    /// Who is signed in instead of the account the workspace belongs to.
    var otherAccount: AccountFacts.Identity?
    var needsReview = false
    var conflicts: SyncStatus.Conflicts?
    var checked: Date?
    var justChecked = false

    private static let onOnesOwn = "Everything on this Mac stays, sent or not. Keep it as a workspace of your own, and do that before you use a new invitation."
    private var home: String { saved ? "Saved on this Mac" : "On this Mac" }
    /// " 3 changes wait here." after a sentence, or nothing.
    private var edits: String { waiting == 0 ? "" : " \(SyncWords.changes(waiting)) \(waiting == 1 ? "waits" : "wait") here." }

    var glance: SyncGlance {
        switch state {
        case .unavailable:
            return SyncGlance(.quiet, home, "\(name) lives only on this Mac. This build can't sync.")
        case .reading: return SyncGlance(.quiet, home, "\(name) is on this Mac.")
        case .off where sample:
            return SyncGlance(.quiet, home, "The sample stays on this Mac. Create your own workspace to use it on more devices.")
        case .off:
            return SyncGlance(.quiet, home, "\(name) lives only on this Mac. Turn on sync to use it on your other devices.", .turnOn)
        case .halted:
            return SyncGlance(.attention, "Finish turning on sync",
                              "Setting it up stopped before anything was sent. \(name) is only on this Mac.", .finishSetUp)
        case .blocked(let failure):
            return SyncGlance(.attention, "Sync paused", SyncWords.failure(failure) + " Your issues stay on this Mac.",
                              failure.reason == .continuity || failure.reason == .revoked ? .separate : .tryAgain)
        case .on(let status):
            let server = SyncWords.server(status.origin, hosted: status.hosted)
            var glance = here(status, server)
            if !status.retired { glance.server = server }
            return glance
        }
    }

    private func here(_ status: SyncStatus, _ server: String) -> SyncGlance {
        if status.retired {
            return SyncGlance(.quiet, home, "Sync was turned off for \(name). Every device keeps its own copy.", .turnOn)
        }
        if let alone { return SyncGlance(.working, alone, "Formola finishes what you started. You can go on working.") }
        if status.publishedGeneration == 0 {
            return SyncGlance(.attention, "Finish turning on sync",
                              "The encrypted copy isn't on \(server) yet, so nothing syncs. Your recovery key is saved.", .finishSetUp)
        }
        if syncing {
            return waiting == 0
                ? SyncGlance(.working, "Checking changes", "Reading changes from your other devices before calling it synced.", .stop)
                : SyncGlance(.working, "Sending \(SyncWords.changes(waiting))", "Sending this Mac's changes and checking for new ones.", .stop)
        }
        // With a server that no longer knows the group, or only an older one, nothing here
        // can go on, whatever else waits.
        if let problem, [.revoked, .continuity].contains(problem.reason) {
            return needsSignIn ? signedOut : stopped(by: problem, status, server)
        }
        if status.stopped { return stopping(status, server) }
        if case .removes(let members)? = status.change { return removing(members, status, server) }
        if status.unlinked {
            return needsSignIn ? signedOut
                : SyncGlance(.still, "Disconnected. Edits stay here.",
                             "This Mac no longer talks to \(server).\(edits) Other devices go on syncing.\(why(status, server))", .reconnect)
        }
        if status.paused {
            return SyncGlance(.still, waiting == 0 ? "Sync paused" : "Sync paused · \(waiting) waiting",
                              (status.owner && progress?.state == .held
                                ? "\(server) has no more room until this Mac sends a new encrypted copy. Resume sync so it can."
                                : "Nothing sends or arrives while paused. Edits stay on this Mac.") + why(status, server), .resume)
        }
        if needsSignIn { return signedOut }
        if let problem { return stopped(by: problem, status, server) }
        if needsReview {
            return SyncGlance(.attention, "Look at who gets your edits",
                              "Someone new can read \(name). \(SyncWords.changes(waiting)) made here \(waiting == 1 ? "waits" : "wait") until you've looked.",
                              .reviewRecipients)
        }
        if status.rotationPending {
            return SyncGlance(.attention, "Finish changing the recovery key",
                              "The new key is saved, but \(server) doesn't have the matching copy yet.", .finishChange)
        }
        if progress?.state == .held, !status.owner { return held(status) }
        if case .adds(let member)? = status.change {
            return SyncGlance(.waiting, "Adding \(SyncWords.device(member))",
                              "\(server) doesn't have the new encrypted copy yet. Formola sends it the next time it syncs.", .syncNow)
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
        if status.keyLost {
            return SyncGlance(.attention, "Make a new recovery key",
                              "The file of the current one is lost, so nobody can open the encrypted copy of \(name) if every device is gone.", .newKey)
        }
        guard let checked else {
            return SyncGlance(.still, "Not checked yet", "This Mac hasn't compared \(name) with \(server) yet.", .syncNow)
        }
        return SyncGlance(.good, justChecked ? "Synced · just now" : "Synced · \(SyncWords.when(checked))",
                          "This Mac checked for changes then. Other devices may be offline.", .syncNow)
    }

    /// Until the server has it, whoever leaves can go on reading. Nothing else matters more.
    private func removing(_ members: [SyncStatus.Member], _ status: SyncStatus, _ server: String) -> SyncGlance {
        change(status, server, "Removal pending",
               "\(SyncWords.devices(members)) may still read new changes until Formola finishes this with \(server).",
               status.rotationPending ? .finishChange : nil)
    }

    /// Someone took a change back, and only the server can say whether that came in time.
    private func stopping(_ status: SyncStatus, _ server: String) -> SyncGlance {
        change(status, server, "Taking a change back", SyncWords.takingBack(status, server))
    }

    /// What a change that waits here needs before it can go on, and what a person can do.
    private func change(_ status: SyncStatus, _ server: String, _ text: String, _ detail: String,
                        _ own: SyncGlance.Action? = nil) -> SyncGlance {
        let away: SyncGlance.Action? = needsSignIn || isRefused(status) ? .signIn : status.unlinked ? .reconnect : nil
        let pause = status.paused && away == nil ? " Sync is paused, so that waits until you say so." : ""
        return SyncGlance(.attention, text, detail + pause + why(status, server), away ?? own ?? (problem == nil ? .syncNow : .tryAgain))
    }

    /// Why the last try didn't work, after something that matters more.
    private func why(_ status: SyncStatus, _ server: String) -> String {
        guard let problem else { return "" }
        if isRefused(status) { return " \(server) didn't accept this Mac's sign-in." }
        // Nobody typed a code here, and nobody was invited.
        let unfit: [SyncFailure.Reason] = [.authentication, .expired, .invalid, .domain]
        return " " + SyncWords.failure(unfit.contains(problem.reason) ? SyncFailure(.unverified) : problem)
    }

    /// Formola's service doesn't take the sign-in this Mac still has.
    private func isRefused(_ status: SyncStatus) -> Bool {
        status.hosted && [.authentication, .expired].contains(problem?.reason)
    }

    /// Only the owner's device can let more changes in.
    private func held(_ status: SyncStatus) -> SyncGlance {
        let owner = status.members.first(where: \.owner)?.label ?? "the owner's device"
        return SyncGlance(.still, "Waiting for \(owner)",
                          "It has to finish the encrypted copy before more changes can go out. Open Formola there.\(edits)", .syncNow)
    }

    private var signedOut: SyncGlance {
        if let otherAccount {
            let login = otherAccount.login.map { "@\($0)" } ?? "the one signed in now"
            return SyncGlance(.still, "Another account is signed in",
                              "\(name) belongs to a different account than \(login), so nothing is sent.\(edits) Sign in with its own to go on.", .signIn)
        }
        return SyncGlance(.still, "Signed out. Edits stay here.",
                          "This Mac isn't signed in to Formola's server any more.\(edits) Sign in with GitHub to go on.", .signIn)
    }

    private func stopped(by problem: SyncFailure, _ status: SyncStatus, _ server: String) -> SyncGlance {
        switch problem.reason {
        case .offline:
            return SyncGlance(.still, "Connection lost. Edits stay here.",
                              "Couldn't reach \(server).\(edits) They send when the connection returns.", .tryAgain)
        case .revoked where status.owner:
            return SyncGlance(.attention, "\(server) doesn't know \(name) any more", SyncWords.lost(problem.reason, name, server), .turnOff)
        case .continuity where status.owner:
            return SyncGlance(.attention, "Sync paused. \(server) has an older copy.", SyncWords.lost(problem.reason, name, server), .turnOff)
        case .revoked:
            return SyncGlance(.attention, "This Mac can't sync \(name) any more",
                              "Its owner removed this Mac or turned sync off for every device, or \(server) lost its data. \(Self.onOnesOwn)", .separate)
        case _ where isRefused(status):
            return SyncGlance(.still, "Signed out. Edits stay here.",
                              "\(server) didn't accept this Mac's sign-in.\(edits) Sign in with GitHub to go on.", .signIn)
        case .throttled:
            let until = welcome.map { "It takes changes again at \(SyncWords.when($0)).\(edits) Formola goes on by itself then." }
            return SyncGlance(.still, "Sync paused. \(server) asked for a break.",
                              until ?? "Formola tries again later, with your next change.\(edits)", .tryAgain)
        case .limit:
            return SyncGlance(.still, "Sync paused. \(server) is full.",
                              "It has no more room for \(name).\(edits) Formola tries again later.", .tryAgain)
        case .large:
            return SyncGlance(.attention, "Sync paused. \(name) is too large.",
                              "One encrypted copy holds at most 32 MB.\(edits) Everything stays on this Mac.", .tryAgain)
        case .waiting where !status.owner: return held(status)
        case .continuity:
            return SyncGlance(.attention, "Sync paused. Could not verify these changes.",
                              "\(server) may be back from an older backup, or this Mac missed too many changes to the devices. \(Self.onOnesOwn)", .separate)
        case .unverified, .crypto, .invalid, .domain, .authentication, .expired:
            return SyncGlance(.attention, "Sync paused. Could not verify these changes.",
                              SyncWords.failure(SyncFailure(.unverified)) + " Everything on this Mac stays.", .tryAgain)
        default:
            return SyncGlance(.still, "Sync paused", SyncWords.failure(problem) + edits, .tryAgain)
        }
    }
}
