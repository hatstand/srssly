import CryptoKit
import Foundation
import Testing
@testable import SrsslyStore

struct DeviceKeyTests {
    @Test func aSealSecretComesBackFromItsContext() throws {
        let key = DeviceKey.generateSoftware()
        let seal = try key.newSeal()
        #expect(seal.secret.count == 32)
        #expect(seal.context.count == 65)
        #expect(try key.secret(for: seal.context) == seal.secret)
        #expect(try key.newSeal().secret != seal.secret)
    }

    @Test func anotherKeyGetsAnotherSecret() throws {
        let seal = try DeviceKey.generateSoftware().newSeal()
        #expect(try DeviceKey.generateSoftware().secret(for: seal.context) != seal.secret)
    }

    @Test func survivesStorage() throws {
        let key = DeviceKey.generateSoftware()
        let seal = try key.newSeal()
        let stored = try JSONDecoder().decode(DeviceKey.self, from: JSONEncoder().encode(key))
        #expect(stored == key)
        #expect(try stored.secret(for: seal.context) == seal.secret)
    }

    @Test func rejectsAMalformedContext() {
        #expect(throws: (any Error).self) { try DeviceKey.generateSoftware().secret(for: Data(repeating: 1, count: 65)) }
    }

    /// Only where this process can make Secure Enclave keys (not CI's
    /// virtual Macs).
    @Test(.enabled(if: SecureEnclaveProbe.key != nil))
    func secureEnclaveKeysWork() throws {
        let key = try #require(SecureEnclaveProbe.key)
        guard case .secureEnclave = key else { Issue.record("not a Secure Enclave key"); return }
        let seal = try key.newSeal()
        #expect(try key.secret(for: seal.context) == seal.secret)
    }
}

enum SecureEnclaveProbe {
    static let key: DeviceKey? = SecureEnclave.isAvailable ? try? DeviceKey.generate() : nil
}
