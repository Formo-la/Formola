// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "FormolaProcess",
    platforms: [.macOS(.v14)],
    products: [.library(name: "FormolaProcess", targets: ["FormolaProcess"])],
    targets: [.target(name: "FormolaProcess"), .testTarget(name: "SessionTests", dependencies: ["FormolaProcess"])]
)
