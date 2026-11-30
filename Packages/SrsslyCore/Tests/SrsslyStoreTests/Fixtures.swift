import Foundation

/// A real feed saved with the core tests' fixtures (SrsslyCoreTests/Fixtures),
/// for regression tests.
func fixture(_ name: String) throws -> Data {
    try Data(contentsOf: URL(filePath: #filePath).deletingLastPathComponent()
        .appending(path: "../SrsslyCoreTests/Fixtures/\(name)").standardizedFileURL)
}
