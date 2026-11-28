import Foundation

/// A real feed or page saved in Tests/Fixtures, for regression tests.
func fixture(_ name: String) throws -> Data {
    try Data(contentsOf: URL(filePath: #filePath).deletingLastPathComponent()
        .appending(path: "../Fixtures/\(name)").standardizedFileURL)
}
