// swift-tools-version: 6.0
import PackageDescription

// The helper adapter and the interface model build and test everywhere. The
// SwiftUI and AppKit shell builds only on macOS.
var products: [Product] = [.library(name: "FormolaProcess", targets: ["FormolaProcess"])]
var targets: [Target] = [
    .target(name: "FormolaProcess"),
    .target(name: "FormolaModel", dependencies: ["FormolaProcess"]),
    // Two pretend Macs, their people and a local server. Only tests depend on it.
    .target(name: "SyncFixtures", dependencies: ["FormolaModel", "FormolaProcess"], path: "Tests/SyncFixtures"),
    .testTarget(name: "SessionTests", dependencies: ["FormolaProcess", "SyncFixtures"]),
    .testTarget(name: "ModelTests", dependencies: ["FormolaModel", "FormolaProcess", "SyncFixtures"]),
]
#if os(macOS)
products.append(.executable(name: "Formola", targets: ["Formola"]))
targets += [
    .target(name: "FormolaInterface", dependencies: ["FormolaModel", "FormolaProcess"],
            resources: [.copy("Fonts")]),
    .executableTarget(name: "Formola", dependencies: ["FormolaInterface", "FormolaModel", "FormolaProcess"]),
    .testTarget(name: "InterfaceTests", dependencies: ["FormolaInterface", "FormolaModel", "FormolaProcess", "SyncFixtures"]),
]
#endif

let package = Package(
    name: "FormolaProcess",
    platforms: [.macOS(.v14)],
    products: products,
    targets: targets
)
