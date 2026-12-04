import AuthenticationServices
import CryptoKit
import SrsslyKeys
import SwiftUI

/// Passkeys for the sync relay. Their PRF extension gives the secret that
/// unlocks the account's root (SrsslyKeys' `prfInput`), so a passkey is all
/// a device needs to join.
@MainActor
enum Passkeys {
    /// The relay's host, which serves the app's `webcredentials` association.
    static let relyingParty = "srssly.purplehatstands.com"

    struct Result {
        var credentialID: Data
        var prfOutput: Data
    }

    enum Failure: LocalizedError {
        case unexpectedCredential
        case noPRF

        var errorDescription: String? {
            switch self {
            case .unexpectedCredential: "The passkey request returned something unexpected."
            case .noPRF: "This passkey can't unlock sync. Passkeys saved in iCloud Keychain can."
            }
        }
    }

    private static var provider: ASAuthorizationPlatformPublicKeyCredentialProvider {
        ASAuthorizationPlatformPublicKeyCredentialProvider(relyingPartyIdentifier: relyingParty)
    }

    private static var prf: ASAuthorizationPublicKeyCredentialPRFAssertionInput.InputValues {
        .init(saltInput1: prfInput())
    }

    /// Creates a passkey and evaluates its PRF.
    static func register(with controller: AuthorizationController) async throws -> Result {
        let request = provider.createCredentialRegistrationRequest(
            challenge: random(32), name: "Srssly Sync", userID: random(16))
        request.prf = .inputValues(prf)
        guard case .passkeyRegistration(let credential) = try await controller.performRequest(request) else {
            throw Failure.unexpectedCredential
        }
        if let first = credential.prf?.first {
            return Result(credentialID: credential.credentialID, prfOutput: first.withUnsafeBytes { Data($0) })
        }
        // Some providers only evaluate the PRF when signing in.
        return try await signIn(with: controller, credentialID: credential.credentialID)
    }

    /// Signs in with a passkey (any of this relay's, or just `credentialID`)
    /// and evaluates its PRF.
    static func signIn(with controller: AuthorizationController, credentialID: Data? = nil) async throws -> Result {
        let request = provider.createCredentialAssertionRequest(challenge: random(32))
        if let credentialID {
            request.allowedCredentials = [ASAuthorizationPlatformPublicKeyCredentialDescriptor(credentialID: credentialID)]
        }
        request.prf = .inputValues(prf)
        guard case .passkeyAssertion(let credential) = try await controller.performRequest(request) else {
            throw Failure.unexpectedCredential
        }
        guard let first = credential.prf?.first else { throw Failure.noPRF }
        return Result(credentialID: credential.credentialID, prfOutput: first.withUnsafeBytes { Data($0) })
    }

    /// The relay doesn't check WebAuthn challenges: the account record and
    /// signed requests authenticate. Fresh ones cost nothing.
    private static func random(_ count: Int) -> Data {
        SymmetricKey(size: .init(bitCount: count * 8)).withUnsafeBytes { Data($0) }
    }
}
