import SrsslyKeys
import SwiftUI

/// App settings, shown as a sheet from the main toolbar.
struct SettingsView: View {
    @AppStorage(OfflineSettings.allowsCellularKey) private var allowsCellular = false
    @AppStorage(AppBadge.enabledKey) private var badgeEnabled = true
    /// Nil until checked; false when iOS won't show the badge.
    @State private var badgeAllowed: Bool?
    @AppStorage(ArticleAlerts.enabledKey) private var alertsEnabled = false
    @State private var alertsAllowed: Bool?
    @Environment(\.dismiss) private var dismiss
    @Environment(\.modelContext) private var context
    @Environment(\.relayAccount) private var relayAccount

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Toggle("Download on Mobile Data", isOn: $allowsCellular)
                } header: {
                    Text("Offline Reading")
                } footer: {
                    Text("Recent articles, their images and, for feeds that only send a summary, the full page are saved for reading offline. This happens on Wi-Fi unless you allow mobile data. Feeds always refresh on any network.")
                }
                Section {
                    Toggle("Unread Count on App Icon", isOn: $badgeEnabled)
                    if badgeEnabled, badgeAllowed == false {
                        Link("Allow Badges in Settings", destination: URL(string: UIApplication.openNotificationSettingsURLString)!)
                    }
                    Toggle("Alerts for New Articles", isOn: $alertsEnabled)
                    if alertsEnabled, alertsAllowed == false {
                        Link("Allow Alerts in Settings", destination: URL(string: UIApplication.openNotificationSettingsURLString)!)
                    }
                } header: {
                    Text("Notifications")
                } footer: {
                    Text("The count updates when feeds refresh in the background and when you leave the app. Alerts sum up each background refresh that finds new articles.")
                }
                if let relayAccount { SyncSettingsSection(account: relayAccount) }
                Section("About") {
                    // From the Rust key core, so this also shows it is linked in.
                    LabeledContent("Key Format", value: String(SrsslyKeys.formatVersion()))
                }
            }
            .task(id: badgeEnabled) {
                if badgeEnabled { await AppBadge.requestAuthorization() }
                badgeAllowed = await AppBadge.isAllowed()
                await AppBadge.update(container: context.container)
            }
            .task(id: alertsEnabled) {
                if alertsEnabled { await ArticleAlerts.requestAuthorization() }
                alertsAllowed = await ArticleAlerts.isAllowed()
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
    }
}

#Preview {
    SettingsView()
}
