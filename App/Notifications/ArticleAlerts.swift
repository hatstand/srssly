import OSLog
import SrsslyCore
import SrsslyStore
import SwiftData
import UserNotifications

/// Optional alerts when a background refresh finds new articles, such as
/// "3 new articles, from xkcd and SMBC". Off by default: the badge is the
/// quiet default. Alerts are made on the device; no server is involved.
enum ArticleAlerts {
    static let enabledKey = "alertsForNewArticles"

    static var isEnabled: Bool { UserDefaults.standard.bool(forKey: enabledKey) }

    /// Groups the alerts into one stack in Notification Center.
    static let threadID = "new-articles"

    private static let log = Logger(subsystem: "com.purplehatstands.srssly", category: "alerts")

    /// Asks for alert permission, keeping the badge. If an earlier prompt
    /// was for the badge only, iOS may not ask again: then `isAllowed()`
    /// stays false and Settings links to the Settings app.
    @MainActor
    static func requestAuthorization() async {
        #if DEBUG
        if SampleData.isRequested { return }
        #endif
        do {
            _ = try await UNUserNotificationCenter.current().requestAuthorization(options: [.badge, .alert])
        } catch {
            log.error("Alert authorization failed: \(error, privacy: .public)")
        }
    }

    static func isAllowed() async -> Bool {
        await UNUserNotificationCenter.current().notificationSettings().alertSetting == .enabled
    }

    /// Posts one alert for everything `summary` found, if alerts are on.
    @MainActor
    static func post(for summary: RefreshSummary, container: ModelContainer) async {
        guard isEnabled, !summary.newArticlesByFeed.isEmpty else { return }
        let titles: [UUID: String]
        do {
            titles = Dictionary(
                try container.mainContext.fetch(FetchDescriptor<Subscription>()).map { ($0.id, $0.title) },
                uniquingKeysWith: { a, _ in a }
            )
        } catch {
            log.error("Reading subscriptions failed: \(error, privacy: .public)")
            return
        }
        let feeds = summary.newArticlesByFeed.map { (title: titles[$0.key] ?? "", count: $0.value) }
        guard let alert = NewArticlesAlert(feeds: feeds) else { return }
        let content = UNMutableNotificationContent()
        content.title = alert.title
        content.body = alert.body
        content.threadIdentifier = threadID
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        do {
            try await UNUserNotificationCenter.current().add(request)
        } catch {
            log.info("Posting the alert failed: \(error, privacy: .public)")
        }
    }
}
