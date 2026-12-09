// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "vbie_flutter",
    platforms: [.iOS("13.0")],
    products: [.library(name: "vbie-flutter", targets: ["vbie_flutter"])],
    targets: [
        .target(name: "vbie_flutter", dependencies: ["VbieFFI"],
                linkerSettings: [.linkedLibrary("vbie_ffi")]),
        .binaryTarget(name: "VbieFFI", path: "Frameworks/VbieFFI.xcframework"),
    ]
)
