import AppKit
import FormolaInterface
import FormolaModel
#if DEBUG || FORMOLA_DEVELOPMENT
@testable import FormolaProcess
#else
import FormolaProcess
#endif
import SwiftUI
import SystemConfiguration

@main
struct FormolaApp: App {
    @NSApplicationDelegateAdaptor(Delegate.self) private var delegate
    @State private var app = Launch.app()

    var body: some Scene {
        FormolaScenes(app: app, delegate: delegate, build: Launch.build)
    }
}

/// Constants of the signed parent target. Distribution (W11) supplies the real team;
/// until then a production build can't verify its helper and opens no data.
enum Signing {
    static let team = "0000000000"
    static let helper = "la.formo.formola.helper"
}

/// Three channels, chosen at compile time:
/// - production: the signed helper and the team constant, nothing else;
/// - development (`-DFORMOLA_DEVELOPMENT`): an unsigned app bundle whose helper and sync
///   component are checked against the digests recorded when the bundle was built, with
///   its own data folder, or the one `FORMOLA_DEVELOPMENT_HOME` names. A second copy
///   opened with another folder stands for another Mac. Staging previews have a
///   fixed, separate home and login keychain item, even with that override set;
/// - debug (`swift run`): a helper named by `FORMOLA_DEVELOPMENT_HELPER`, and a sync
///   component named by `FORMOLA_DEVELOPMENT_SYNC`.
/// Release builds without the flag cannot compile the other two paths.
enum Launch {
    #if FORMOLA_DEVELOPMENT
    private static var staging: Bool { Bundle.main.bundleIdentifier == "la.formo.formola.staging" }
    private static var vault: String { staging ? "la.formo.formola.staging.sync" : DevelopmentVault.service }
    #endif

    static var build: BuildInfo {
        let info = Bundle.main.infoDictionary ?? [:]
        #if FORMOLA_DEVELOPMENT
        let channel = staging ? BuildInfo.Channel.staging : .development
        #elseif DEBUG
        let channel = BuildInfo.Channel.debug
        #else
        let channel = BuildInfo.Channel.production
        #endif
        return BuildInfo(channel: channel, version: info["CFBundleShortVersionString"] as? String ?? "local",
                         commit: info["FormolaCommit"] as? String)
    }

    @MainActor static func app() -> AppModel {
        #if FORMOLA_DEVELOPMENT
        if let index = CommandLine.arguments.firstIndex(of: "--development-smoke"),
           CommandLine.arguments.indices.contains(index + 1) {
            if staging {
                let temporary = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
                let status = smoke(root: temporary)
                try? FileManager.default.removeItem(at: temporary)
                exit(status)
            }
            exit(smoke(root: URL(fileURLWithPath: CommandLine.arguments[index + 1], isDirectory: true)))
        }
        #endif
        let (home, profile) = folders(root: root)
        do {
            let installation = try installation(home: home)
            return AppModel(installation: installation, profile: profile, computer: computer,
                            sync: sync(installation), service: service, personalHandoff: KeychainHandoff(service: service))
        } catch {
            return AppModel(refused: error, profile: profile)
        }
    }

    /// The one place that decides whether this build can sync. A release can't until
    /// someone independent has reviewed the encryption (SY-08), and then answers with
    /// `SyncWorker(signed:)` here. Previews carry a component for test workspaces.
    private static func sync(_ installation: Installation) -> SyncWorker? {
        #if FORMOLA_DEVELOPMENT
        guard let digest = Bundle.main.infoDictionary?["FormolaSyncSHA256"] as? String else { return nil }
        let worker = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/formola-sync")
        return SyncWorker(development: installation, worker: worker, digest: digest, service: vault)
        #elseif DEBUG
        return ProcessInfo.processInfo.environment["FORMOLA_DEVELOPMENT_SYNC"].map {
            SyncWorker(development: installation, worker: URL(fileURLWithPath: $0), digest: nil)
        }
        #else
        return nil
        #endif
    }

    /// Only paired origins recorded in the development bundle can enable hosted access.
    private static var service: SyncServer? {
        #if FORMOLA_DEVELOPMENT
        let info = Bundle.main.infoDictionary ?? [:]
        guard let accounts = info["FormolaAccountsOrigin"] as? String,
              let relay = info["FormolaRelayOrigin"] as? String else { return nil }
        return .hosted(accounts: accounts, relay: relay)
        #else
        return nil
        #endif
    }

    /// What its owner calls this Mac. Shown to others only after they saw it themselves.
    private static var computer: String {
        (SCDynamicStoreCopyComputerName(nil, nil) as String?).flatMap { $0.isEmpty ? nil : $0 } ?? "This Mac"
    }

    /// Development data never shares a folder with a production installation.
    private static var root: URL {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        #if FORMOLA_DEVELOPMENT
        if staging { return support.appendingPathComponent("Formola Staging", isDirectory: true) }
        #endif
        #if FORMOLA_DEVELOPMENT || DEBUG
        if let custom = ProcessInfo.processInfo.environment["FORMOLA_DEVELOPMENT_HOME"] {
            return URL(fileURLWithPath: custom, isDirectory: true)
        }
        return support.appendingPathComponent("Formola Development", isDirectory: true)
        #else
        return support.appendingPathComponent("Formola", isDirectory: true)
        #endif
    }

    private static func folders(root: URL) -> (home: URL, profile: URL) {
        let home = root.appendingPathComponent("Workspaces", isDirectory: true)
        let profile = root.appendingPathComponent("Profile", isDirectory: true)
        for folder in [root, home, profile] {
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                     attributes: [.posixPermissions: 0o700])
        }
        return (canonical(home), canonical(profile))
    }

    private static func installation(home: URL) throws -> Installation {
        #if FORMOLA_DEVELOPMENT
        return try developmentInstallation(home: home)
        #else
        #if DEBUG
        if let helper = ProcessInfo.processInfo.environment["FORMOLA_DEVELOPMENT_HELPER"] {
            return Installation(executable: URL(fileURLWithPath: helper), home: home)
        }
        #endif
        return try Installation(bundle: .main, team: Signing.team, helperIdentifier: Signing.helper, home: home)
        #endif
    }

    #if FORMOLA_DEVELOPMENT
    /// The bundled helper must match the SHA-256 recorded in Info.plist at build time.
    /// This detects a swapped or damaged helper. It is not production custody: the bundle
    /// is ad-hoc signed and not notarized.
    private static func developmentInstallation(home: URL) throws -> Installation {
        if staging && service == nil { throw ProcessFailure.untrusted }
        let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/formola")
        guard let expected = Bundle.main.infoDictionary?["FormolaHelperSHA256"] as? String,
              let checked = try? DevelopmentHelper(file: helper, digest: expected).verifiedFile()
        else { throw ProcessFailure.untrusted }
        return Installation(executable: checked, home: home)
    }

    /// Agrees to nothing.
    private final class Nobody: SyncDialogue {}

    /// Opens the sample through the bundled helper and exits. CI runs this on every build.
    private static func smoke(root: URL) -> Int32 {
        let (home, _) = folders(root: root)
        do {
            let installation = try developmentInstallation(home: home)
            let registration = try installation.syntheticSample()
            let session = try installation.connect(workspace: registration.workspace,
                                                   expectedIncarnation: registration.incarnation)
            let page = try session.request("issue.list", ["groupBy": .string("status"), "limit": .integer(100)],
                                           as: ListPage.self)
            session.close()
            // The sync component starts, and reads an invitation without contacting anyone.
            guard let sync = sync(installation) else { throw ProcessFailure.untrusted }
            let read = try sync.read(invitation: String(repeating: "A", count: 52), with: Nobody())
            print("{\"smoke\":\"passed\",\"workspace\":\"\(registration.name)\",\"open\":\(page.counts?.open ?? -1),\"sync\":\(read.origin == nil)}")
            return page.items.isEmpty ? 1 : 0
        } catch {
            print("{\"smoke\":\"failed\",\"error\":\"\(error)\"}")
            return 1
        }
    }
    #endif
}
