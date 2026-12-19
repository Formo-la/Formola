import AppKit
import FormolaInterface
import FormolaModel
#if DEBUG
@testable import FormolaProcess
#else
import FormolaProcess
#endif
import SwiftUI

@main
struct FormolaApp: App {
    @NSApplicationDelegateAdaptor(Delegate.self) private var delegate
    @State private var app = Launch.app()

    var body: some Scene {
        FormolaScenes(app: app, delegate: delegate)
    }
}

/// Constants of the signed parent target. Distribution (W11) supplies the real team;
/// until then the helper can't be verified and Formola says so instead of opening data.
enum Signing {
    static let team = "0000000000"
    static let helper = "la.formo.formola.helper"
}

enum Launch {
    @MainActor static func app() -> AppModel {
        let environment = ProcessInfo.processInfo.environment
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Formola", isDirectory: true)
        #if DEBUG
        let root = environment["FORMOLA_DEVELOPMENT_HOME"].map { URL(fileURLWithPath: $0, isDirectory: true) } ?? support
        #else
        let root = support
        #endif
        let home = root.appendingPathComponent("Workspaces", isDirectory: true)
        let profile = root.appendingPathComponent("Profile", isDirectory: true)
        for folder in [root, home, profile] {
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                     attributes: [.posixPermissions: 0o700])
        }
        let canonicalHome = home.resolvingSymlinksInPath()
        let canonicalProfile = profile.resolvingSymlinksInPath()
        #if DEBUG
        // Development builds only: a locally built helper. Release builds can't compile this path.
        if let helper = environment["FORMOLA_DEVELOPMENT_HELPER"] {
            return AppModel(installation: Installation(executable: URL(fileURLWithPath: helper), home: canonicalHome),
                            profile: canonicalProfile)
        }
        #endif
        do {
            let installation = try Installation(bundle: .main, team: Signing.team, helperIdentifier: Signing.helper,
                                                home: canonicalHome)
            return AppModel(installation: installation, profile: canonicalProfile)
        } catch {
            return AppModel(refused: error, profile: canonicalProfile)
        }
    }
}
