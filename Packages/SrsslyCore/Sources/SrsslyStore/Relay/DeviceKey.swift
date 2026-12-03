import CryptoKit
import Foundation
import Security

/// The P-256 key this device seals the account's root secret to, so the
/// Keychain never holds the raw root (SrsslyKeys' `Session.sealForDevice`).
/// On a device it lives in the Secure Enclave, and what's stored is only a
/// handle that this device's Secure Enclave can use: a copied Keychain item
/// opens nothing anywhere else.
public enum DeviceKey: Codable, Equatable, Sendable {
    case secureEnclave(Data)
    /// A key held in memory, for the simulator (which has no Secure Enclave)
    /// and tests. It protects nothing beyond the Keychain item itself.
    case software(Data)

    /// A new Secure Enclave key, usable after first unlock without Face ID,
    /// so background refresh can sync. The simulator gets a software key.
    public static func generate() throws -> DeviceKey {
        #if targetEnvironment(simulator)
        return generateSoftware()
        #else
        var error: Unmanaged<CFError>?
        guard let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, .privateKeyUsage, &error)
        else { throw error!.takeRetainedValue() as Error }
        let key = try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: access)
        return .secureEnclave(key.dataRepresentation)
        #endif
    }

    public static func generateSoftware() -> DeviceKey {
        .software(P256.KeyAgreement.PrivateKey().rawRepresentation)
    }

    /// A fresh secret to seal the root under, and the context to keep beside
    /// the sealed root (an ephemeral key's public half, which `secret(for:)`
    /// needs to rebuild the secret).
    public func newSeal() throws -> (secret: Data, context: Data) {
        let context = P256.KeyAgreement.PrivateKey().publicKey.x963Representation
        return (try secret(for: context), context)
    }

    /// The secret for the seal whose context is `context`: the ECDH shared
    /// secret between this key and the ephemeral one.
    public func secret(for context: Data) throws -> Data {
        let peer = try P256.KeyAgreement.PublicKey(x963Representation: context)
        let shared: SharedSecret
        switch self {
        case .secureEnclave(let handle):
            shared = try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: handle)
                .sharedSecretFromKeyAgreement(with: peer)
        case .software(let raw):
            shared = try P256.KeyAgreement.PrivateKey(rawRepresentation: raw)
                .sharedSecretFromKeyAgreement(with: peer)
        }
        return shared.withUnsafeBytes { Data($0) }
    }
}
