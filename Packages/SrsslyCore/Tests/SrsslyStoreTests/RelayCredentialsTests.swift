import Foundation
import Security
import Testing
@testable import SrsslyStore

struct RelayCredentialsTests {
    private let credentials = RelayCredentials(
        accountID: Data(repeating: 7, count: 16), deviceKey: .generateSoftware(), sealedRoot: Data(0..<61),
        sealContext: Data(repeating: 4, count: 65), keysJSON: #"{"version":4}"#
    )

    @Test func inMemoryStoreRoundTrips() throws {
        let store = InMemoryCredentialStore()
        #expect(try store.load() == nil)
        try store.save(credentials)
        #expect(try store.load() == credentials)
        try store.delete()
        #expect(try store.load() == nil)
    }

    /// The real keychain. `swift test` runs unsigned, and the data-protection
    /// keychain needs an entitlement, so this runs only where that works
    /// (the app's own tests, a signed test host).
    @Test(.enabled(if: KeychainCredentialStoreProbe.available))
    func keychainStoreRoundTrips() throws {
        let store = KeychainCredentialStore(service: "com.purplehatstands.srssly.tests.\(UUID())")
        defer { try? store.delete() }
        #expect(try store.load() == nil)
        try store.save(credentials)
        #expect(try store.load() == credentials)
        var changed = credentials
        changed.keysJSON = #"{"version":4,"revision":1}"#
        try store.save(changed)
        #expect(try store.load() == changed)
        try store.delete()
        #expect(try store.load() == nil)
        try store.delete()
    }
}

enum KeychainCredentialStoreProbe {
    /// Whether this process may use the data-protection keychain. It has
    /// to write: without the entitlement a lookup still reports "not found",
    /// and only the add fails.
    static let available: Bool = {
        let store = KeychainCredentialStore(service: "com.purplehatstands.srssly.tests.probe.\(UUID())")
        do {
            try store.save(RelayCredentials(
                accountID: Data(), deviceKey: .software(Data()), sealedRoot: Data(), sealContext: Data(), keysJSON: ""))
            try store.delete()
            return true
        } catch let error as KeychainError {
            return error.status != errSecMissingEntitlement
        } catch {
            return true
        }
    }()
}
