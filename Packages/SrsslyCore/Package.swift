// swift-tools-version: 6.2
import PackageDescription

// Logic that doesn't need UIKit lives here so it can be tested with `swift test`
// on a Mac, without a simulator.
//  - SrsslyCore: pure logic (parsing, normalisation, scheduling), and the
//    per-feed logic shared with the web client: the site scripts
//    (Resources/sites.js links to sites/sites.js) and the Rust extractor.
//  - SrsslyStore: SwiftData models and the persistent container.
let package = Package(
    name: "SrsslyCore",
    defaultLocalization: "en",
    platforms: [.iOS(.v26), .macOS(.v26)],
    products: [
        .library(name: "SrsslyCore", targets: ["SrsslyCore"]),
        .library(name: "SrsslyStore", targets: ["SrsslyStore"]),
    ],
    dependencies: [
        // HTML parsing (a port of jsoup). Pinned exactly: Package.resolved
        // isn't committed, and a parser sees untrusted pages.
        .package(url: "https://github.com/scinfu/SwiftSoup.git", exact: "2.14.3"),
        // The app's Rust library; scripts/build-rust-ios.sh generates it.
        .package(path: "../SrsslyKeys"),
    ],
    targets: [
        .target(
            name: "SrsslyCore",
            dependencies: ["SwiftSoup", .product(name: "SrsslyKeys", package: "SrsslyKeys")],
            resources: [.process("Resources")]
        ),
        .target(name: "SrsslyStore", dependencies: ["SrsslyCore"]),
        .testTarget(name: "SrsslyCoreTests", dependencies: ["SrsslyCore", "SwiftSoup"], resources: [.copy("Fixtures")]),
        // Fixtures: real pages saved from sites, for regression tests.
        .testTarget(name: "SrsslyStoreTests", dependencies: ["SrsslyStore", "SwiftSoup"], resources: [.copy("Fixtures")]),
    ]
)
