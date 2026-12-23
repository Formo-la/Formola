import AppKit
import FormolaModel
import SwiftUI

/// The only sound and the only haptic in Formola (decision 48). Navigation stays silent.
@MainActor
enum Feedback {
    /// Formola's own switch, under Settings. On unless turned off.
    static let soundKey = "doneSound"

    /// A bump on a Force Touch trackpad when a dragged sub-issue snaps into a new place.
    static func snap() {
        NSHapticFeedbackManager.defaultPerformer.perform(.alignment, performanceTime: .now)
    }

    /// One short sound when the engine confirms an issue is Done. Silent when macOS
    /// "Play user interface sound effects" is off, or Formola's own switch is.
    static func done() {
        guard soundsAllowed else { return }
        guard let sound = NSSound(named: "Pop") else { return }
        sound.volume = 0.35
        sound.play()
    }

    static var soundsAllowed: Bool {
        let own = UserDefaults.standard.object(forKey: soundKey) as? Bool ?? true
        return own && systemInterfaceSounds
    }

    /// macOS keeps this in the global domain; absent means on.
    static var systemInterfaceSounds: Bool {
        let global = UserDefaults.standard.persistentDomain(forName: UserDefaults.globalDomain)
        let value = global?["com.apple.sound.uiaudio.enabled"]
            ?? UserDefaults(suiteName: "com.apple.systemsound")?.object(forKey: "com.apple.sound.uiaudio.enabled")
        if let number = value as? NSNumber { return number.boolValue }
        return true
    }
}

extension WorkspaceModel {
    /// Every status change made in the interface goes through here, so a confirmed Done
    /// gets its sound once and a change that didn't save gets none.
    func mark(_ status: IssueStatus, for ids: [String]) async {
        let saved = await setStatus(status, for: ids)
        if status == .done, saved > 0 { Feedback.done() }
    }
}
