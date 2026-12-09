// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "vbie_flutter",
    platforms: [.iOS("13.0")],
    products: [.library(name: "vbie-flutter", targets: ["vbie_flutter"])],
    targets: [
        // linkedLibrary is required: without it the link fails with `Undefined symbol: _vbie_*`.
        .target(name: "vbie_flutter", dependencies: ["VbieFFI"],
                linkerSettings: [.linkedLibrary("vbie_ffi")]),
        .binaryTarget(name: "VbieFFI", path: "Frameworks/VbieFFI.xcframework"),
    ]
)
