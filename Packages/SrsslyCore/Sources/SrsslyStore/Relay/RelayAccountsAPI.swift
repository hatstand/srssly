import CryptoKit
import Foundation

extension RelayClient {
    /// `POST /v1/accounts`. The client's signer must be the new account's
    /// session: the relay checks the signature against the record it carries.
    /// `invite` is a token from `srssly-relay invite`, when the relay asks
    /// for one.
    public func createAccount(keysJSON: String, invite: String?) async throws {
        // The record goes in exactly as SrsslyKeys wrote it.
        var body = #"{"keys":"# + keysJSON
        if let invite = invite?.trimmingCharacters(in: .whitespacesAndNewlines), !invite.isEmpty {
            body += #","invite":"# + String(decoding: try JSONEncoder().encode(invite), as: UTF8.self)
        }
        body += "}"
        _ = try await send("POST", "/v1/accounts", body: Data(body.utf8))
    }

    /// Writes a new account's keyring record (sealed by SrsslyKeys'
    /// `RecordKeys.keyringBody`), which must not exist yet.
    public func createKeyring(_ body: Data) async throws {
        let results = try await writeRecords([RelayWrite(id: RelaySync.keyringID, expectedVersion: 0, body: body)])
        guard case .ok = results.first else {
            throw RelayError(status: 409, code: "conflict", message: "the account already has a keyring")
        }
    }

    /// `GET /v1/passkeys/{hash}`, unsigned: the key record (`AccountKeys`
    /// JSON) of the account a passkey belongs to. Throws `not_found` for a
    /// passkey no account uses.
    public func keysForPasskey(credentialID: Data) async throws -> String {
        let hash = Data(SHA256.hash(data: credentialID)).base64URL
        let (data, _) = try await send("GET", "/v1/passkeys/\(hash)", signed: false)
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let keys = object["keys"], JSONSerialization.isValidJSONObject(keys)
        else { throw RelayError.malformedResponse }
        return String(decoding: try JSONSerialization.data(withJSONObject: keys), as: UTF8.self)
    }
}
