import AuthenticationServices
import SwiftUI

/// Settings for end-to-end encrypted sync through the relay.
struct SyncSettingsSection: View {
    let account: RelayAccount
    @Environment(\.authorizationController) private var authorizationController
    @State private var invite = ""

    var body: some View {
        Section {
            switch account.status {
            case .signedIn:
                LabeledContent("Account", value: account.accountLabel ?? "")
                syncStatus
                Button("Sync Now") { Task { await account.sync?.sync() } }
                    .disabled(account.syncStatus == .syncing)
            case .working:
                HStack {
                    ProgressView()
                    Text("Signing in…")
                }
            case .signedOut, .failed:
                if case .failed(let message) = account.status {
                    Text(message).foregroundStyle(.red)
                }
                TextField("Invite Code (if you have one)", text: $invite)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                Button("Sign In with a Passkey") {
                    Task { await account.signIn(controller: authorizationController) }
                }
                Button("Set Up Sync with a New Passkey") {
                    Task { await account.signUp(controller: authorizationController, invite: invite) }
                }
            }
        } header: {
            Text("Encrypted Sync")
        } footer: {
            Text("Subscriptions and read and starred state sync end to end encrypted, unlocked by a passkey. The sync server only sees encrypted data. Sign in on your other devices with the same passkey.")
        }
    }

    @ViewBuilder private var syncStatus: some View {
        switch account.syncStatus {
        case .syncing:
            HStack {
                ProgressView()
                Text("Syncing…")
            }
        case .synced(let date):
            LabeledContent("Last Synced") { Text(date, style: .time) }
        case .failed(let message):
            Text(message).foregroundStyle(.red)
        case nil:
            EmptyView()
        }
    }
}
