import Foundation
import FormolaProcess

/// This person's name and picture in one workspace, seen by everyone in it. Only they
/// can change them. Neither is a sign-in, and a name never links two people.
extension WorkspaceModel {
    /// The engine refuses anyone else's profile. A new value also settles versions two
    /// of this person's devices left behind.
    private func updateProfile(_ patch: [String: Value], describe: String?) async -> Bool {
        guard let me else { return false }
        let op = newID()
        let observed = (me.observed ?? [:]).filter { patch[$0.key] != nil && me.conflicts.contains($0.key) }
        var params: [String: Value] = ["person": .string(me.person), "expected": .string(me.revision), "patch": .object(patch)]
        if !observed.isEmpty { params["observed"] = .object(observed.mapValues(Value.string)) }
        var saved = false
        switch await send("person.update", engine.write(params, op: op), op: op, summary: describe ?? "Your profile", issue: nil) {
        case .saved:
            saved = true
            if let describe { show(describe) }
        case .failed(let error): show((error as? Failure)?.kind == .stale ? "Your profile changed on another device. Try again." : Words.failure(error))
        case .uncertain: break
        }
        await loadShared()
        return saved
    }

    @discardableResult
    func setMyName(_ name: String) async -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let me, !trimmed.isEmpty, trimmed != me.name || me.conflicts.contains("name") else { return false }
        return await updateProfile(["name": .string(trimmed)], describe: "You're \(trimmed) in \(self.name)")
    }

    /// Nil goes back to initials.
    @discardableResult
    func setMyPicture(_ choice: AvatarChoice?) async -> Bool {
        guard let me, choice?.avatar != me.avatar || me.conflicts.contains("avatar") else { return false }
        return await updateProfile(["avatar": choice.map { .string($0.avatar) } ?? .null], describe: "Picture changed")
    }

    /// Introduces a person who has no name here yet as they were last introduced on this
    /// device. A name they already gave stays.
    func introduce(_ profile: ProfilePreferences) async {
        guard let me, me.unnamed, canWrite, settings?.sample != true else { return }
        var patch: [String: Value] = [:]
        if let name = profile.name, name != me.name { patch["name"] = .string(name) }
        if let avatar = profile.avatar, avatars.contains(where: { $0.avatar == avatar }) { patch["avatar"] = .string(avatar) }
        guard !patch.isEmpty else { return }
        _ = await updateProfile(patch, describe: nil)
    }

    /// Both versions of this person's name or picture, when two of their devices disagree.
    public func profileConflicts() async -> [Conflict] {
        guard let me else { return [] }
        var found: [Conflict] = []
        for field in ["name", "avatar"] where me.conflicts.contains(field) {
            if let conflict = await conflict("person.alternatives", ["person": .string(me.person)], revision: me.revision,
                                             field: field) { found.append(conflict) }
        }
        return found
    }
}

extension DevicePreference where Settings == ProfilePreferences {
    convenience init(profile directory: URL) {
        self.init(.profile(in: directory), defaults: ProfilePreferences(), label: "Profile")
    }
}

/// Each workspace holds its own name and picture. This device remembers the last ones
/// for workspaces made later, and changes no other workspace with them.
extension AppModel {
    @discardableResult
    public func setMyName(_ name: String) async -> Bool {
        guard let workspace, await workspace.setMyName(name) else { return false }
        remember(workspace)
        return true
    }

    @discardableResult
    public func setMyPicture(_ choice: AvatarChoice?) async -> Bool {
        guard let workspace, await workspace.setMyPicture(choice) else { return false }
        remember(workspace)
        return true
    }

    /// The sample's made-up person is nobody's introduction.
    private func remember(_ workspace: WorkspaceModel) {
        guard let me = workspace.me, workspace.settings?.sample != true else { return }
        introduction.update {
            if !me.unnamed { $0.name = me.name }
            $0.avatar = me.avatar
        }
    }

    /// What other devices call this one once it joins a workspace.
    public var deviceName: String { introduction.values.device ?? computer }

    @discardableResult
    public func setDeviceName(_ name: String) -> Bool {
        let trimmed = String(name.trimmingCharacters(in: .whitespacesAndNewlines).prefix(80))
        return introduction.update { $0.device = trimmed.isEmpty || trimmed == computer ? nil : trimmed }
    }
}
