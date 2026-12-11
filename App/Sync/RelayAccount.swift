import AuthenticationServices
import Foundation
import OSLog
import SrsslyKeys
import SrsslyStore
import SwiftData
import SwiftUI

/// This device's sync account: setting it up with a passkey, unlocking it
/// at launch from the sealed root in the Keychain, and the `RelaySync` that
/// runs once there is one.
@MainActor @Observable
final class RelayAccount {
    enum Status: Equatable {
        case signedOut
        case working
        case signedIn
        case failed(String)
    }

    private(set) var status: Status = .signedOut
    private(set) var sync: RelaySync?
    /// The start of the account ID, to tell accounts apart.
    private(set) var accountLabel: String?
    /// How the latest sync went; nil until the first one starts.
    private(set) var syncStatus: RelaySyncStatus?

    @ObservationIgnored private let container: ModelContainer
    @ObservationIgnored private let store: any RelayCredentialStore
    @ObservationIgnored private let log = Logger(subsystem: "com.purplehatstands.srssly", category: "relay-account")

    init(container: ModelContainer, store: any RelayCredentialStore = KeychainCredentialStore()) {
        self.container = container
        self.store = store
        do {
            guard let credentials = try store.load() else { return }
            let session = try sessionFromDeviceSeal(
                keysJson: credentials.keysJSON, sealedRoot: credentials.sealedRoot,
                deviceSecret: credentials.deviceKey.secret(for: credentials.sealContext),
                context: credentials.sealContext)
            begin(session)
        } catch {
            log.error("Unlocking the sync account failed: \(error, privacy: .public)")
            status = .failed("Couldn't unlock sync on this device.")
        }
    }

    /// Creates an account with a new passkey and uploads everything here.
    func signUp(controller: AuthorizationController, invite: String) async {
        status = .working
        do {
            let passkey = try await Passkeys.register(with: controller)
            let account = try createAccount(credentialId: passkey.credentialID, prfOutput: passkey.prfOutput, label: "Passkey")
            let client = Self.client(account.session)
            try await client.createAccount(keysJSON: account.keysJson, invite: invite)
            let keyring = try account.session.createRecordKeys().keyringBody()
            try await client.createKeyring(keyring)
            try remember(account.session, keysJSON: account.keysJson)
            begin(account.session, keyring: keyring)
        } catch {
            fail(error)
        }
    }

    /// Joins an existing account with one of its passkeys, then fetches
    /// everything and merges it with what's here.
    func signIn(controller: AuthorizationController) async {
        status = .working
        do {
            let passkey = try await Passkeys.signIn(with: controller)
            let keysJSON = try await RelayClient(signer: nil).keysForPasskey(credentialID: passkey.credentialID)
            let session = try unlockWithPasskey(
                keysJson: keysJSON, credentialId: passkey.credentialID, prfOutput: passkey.prfOutput)
            try remember(session, keysJSON: keysJSON)
            begin(session)
        } catch let error as RelayError where error.code == "not_found" {
            status = .failed("No sync account uses that passkey.")
        } catch {
            fail(error)
        }
    }

    /// Keeps the root sealed to a new key in this device's Secure Enclave.
    func remember(_ session: Session, keysJSON: String) throws {
        let deviceKey = try DeviceKey.generate()
        let seal = try deviceKey.newSeal()
        try store.save(RelayCredentials(
            accountID: session.accountId(), deviceKey: deviceKey,
            sealedRoot: session.sealForDevice(deviceSecret: seal.secret, context: seal.context),
            sealContext: seal.context, keysJSON: keysJSON))
    }

    func begin(_ session: Session, keyring: Data? = nil) {
        let sync = RelaySync(
            container: container, client: Self.client(session),
            keys: SessionKeys(session: session), stateDirectory: .applicationSupportDirectory)
        self.sync = sync
        accountLabel = String(session.accountId().map { String(format: "%02x", $0) }.joined().prefix(8))
        status = .signedIn
        Task {
            await sync.observeStatus { [weak self] status in
                Task { @MainActor in self?.syncStatus = status }
            }
            if let keyring { try? await sync.useKeyring(keyring) }
            await sync.start()
        }
    }

    func fail(_ error: Error) {
        log.error("Sync account: \(error, privacy: .public)")
        if let error = error as? ASAuthorizationError, error.code == .canceled {
            status = .signedOut
        } else if let error = error as? RelayError, error.code == "registration_closed" {
            status = .failed("The sync server isn't taking new accounts. Enter an invite code.")
        } else {
            status = .failed(error.localizedDescription)
        }
    }

    static func client(_ session: Session) -> RelayClient {
        RelayClient(signer: SessionSigner(session: session))
    }
}
