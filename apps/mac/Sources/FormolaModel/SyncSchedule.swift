/// When this Mac next contacts a server: two seconds after an edit and ten at the latest,
/// at once when someone looks again or the network is back, and never just to look.
/// The timing rule of `crates/formola-sync/src/schedule.rs`, held to the same cases in
/// `contracts/sync/triggers.json`. Times are milliseconds on a rising clock.
struct SyncSchedule {
    enum Event: String, Decodable {
        case commit, focus, reconnect, startWithWork, syncNow, resume, pause, signOut, relink
    }

    private var paused = false
    private var unlinked = false
    private var busy = false
    private var followUp = false
    private var start: UInt64?
    private var wanted: UInt64?
    private var throttle: UInt64 = 0

    mutating func signal(_ event: Event, at now: UInt64) {
        switch event {
        case .pause: paused = true
        case .signOut: unlinked = true
        case .resume: paused = false
        case .relink: unlinked = false
        default: break
        }
        // A new pause or sign-out takes back even a run approved meanwhile. Anything else
        // while paused neither takes it back nor asks for more.
        if paused, !unlinked, event != .pause { return }
        if paused || unlinked {
            wanted = nil
            start = nil
            followUp = false
        } else if busy {
            followUp = true
        } else if event == .commit {
            let first = start ?? now
            start = first
            if wanted.map({ $0 > now }) ?? true { wanted = min(now + 2000, first + 10000) }
        } else {
            wanted = now
        }
    }

    /// One run the person asked for while paused.
    mutating func once(at now: UInt64) -> Bool {
        guard paused, !unlinked, !busy, wanted == nil else { return false }
        wanted = now
        return true
    }

    /// The server asked for a break.
    mutating func hold(until when: UInt64) { throttle = max(throttle, when) }

    /// Drops what was wanted, when nothing but a person can help.
    mutating func forget() {
        wanted = nil
        start = nil
        followUp = false
    }

    var due: UInt64? { wanted.map { max($0, throttle) } }

    mutating func begin(at now: UInt64) -> Bool {
        guard !busy, let due, due <= now else { return false }
        start = nil
        wanted = nil
        busy = true
        return true
    }

    mutating func finish(at now: UInt64) {
        busy = false
        if followUp { wanted = now }
        followUp = false
    }
}
