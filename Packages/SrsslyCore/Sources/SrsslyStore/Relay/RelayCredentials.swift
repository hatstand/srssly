import Foundation
import Security

/// What this device keeps so it can talk to the sync relay without asking
/// for a passkey again: the account's root secret, sealed to this device's
/// key, and the last key record it verified (docs/sync-protocol.md). The
/// raw root never reaches Swift. It all stays on this device: never synced
/// or backed up.
public struct RelayCredentials: Codable, Equatable, Sendable {
    /// 16 bytes.
    public var accountID: Data
    /// The key `sealedRoot` is sealed to.
    public var deviceKey: DeviceKey
    /// From SrsslyKeys' `Session.sealForDevice(deviceSecret:context:)`. Open
    /// it with `sessionFromDeviceSeal(keysJson:sealedRoot:deviceSecret:context:)`,
    /// passing `deviceKey.secret(for: sealContext)`.
    public var sealedRoot: Data
    /// The context `deviceKey.newSeal()` returned with the secret.
    public var sealContext: Data
    /// The account's key record (`AccountKeys` JSON) as last verified.
    public var keysJSON: String

    public init(accountID: Data, deviceKey: DeviceKey, sealedRoot: Data, sealContext: Data, keysJSON: String) {
        self.accountID = accountID
        self.deviceKey = deviceKey
        self.sealedRoot = sealedRoot
        self.sealContext = sealContext
        self.keysJSON = keysJSON
    }
}

/// Where the credentials live. The app uses `KeychainCredentialStore`;
/// tests and previews use `InMemoryCredentialStore`.
public protocol RelayCredentialStore: Sendable {
    func load() throws -> RelayCredentials?
    func save(_ credentials: RelayCredentials) throws
    func delete() throws
}

public struct KeychainError: Error, Equatable {
    public let status: OSStatus
}

/// One generic-password item in the data-protection keychain, readable after
/// the first unlock (so background refresh can sync) and only on this device.
public struct KeychainCredentialStore: RelayCredentialStore {
    private let service: String

    public init(service: String = "com.purplehatstands.srssly.relay") {
        self.service = service
    }

    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "credentials",
            kSecUseDataProtectionKeychain as String: true,
        ]
    }

    public func load() throws -> RelayCredentials? {
        var query = query
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else { throw KeychainError(status: status) }
        return try JSONDecoder().decode(RelayCredentials.self, from: data)
    }

    public func save(_ credentials: RelayCredentials) throws {
        let data = try JSONEncoder().encode(credentials)
        let update = [kSecValueData as String: data]
        var status = SecItemUpdate(query as CFDictionary, update as CFDictionary)
        if status == errSecItemNotFound {
            var add = query
            add[kSecValueData as String] = data
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(add as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw KeychainError(status: status) }
    }

    public func delete() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw KeychainError(status: status) }
    }
}

/// Credentials in memory only, for tests and previews.
public final class InMemoryCredentialStore: RelayCredentialStore, @unchecked Sendable {
    private let lock = NSLock()
    private var credentials: RelayCredentials?

    public init(_ credentials: RelayCredentials? = nil) {
        self.credentials = credentials
    }

    public func load() throws -> RelayCredentials? { lock.withLock { credentials } }
    public func save(_ credentials: RelayCredentials) throws { lock.withLock { self.credentials = credentials } }
    public func delete() throws { lock.withLock { credentials = nil } }
}
