import OSLog
import SrsslyStore
import SwiftData
import UserNotifications

/// Shows the number of unread articles on the app icon.
///
/// Asks only for badge permission, so Srssly can never show alerts or play
/// sounds unless that is turned on separately. iOS still words its prompt
/// as "send you notifications".
enum AppBadge {
    static let enabledKey = "badgeShowsUnreadCount"

    /// On unless turned off in Settings.
    static var isEnabled: Bool {
        UserDefaults.standard.object(forKey: enabledKey) as? Bool ?? true
    }

    private static let log = Logger(subsystem: "com.purplehatstands.srssly", category: "badge")

    /// Asks for badge permission. iOS prompts only the first time; after
    /// that this returns the earlier answer without showing anything.
    @MainActor
    static func requestAuthorization() async {
        #if DEBUG
        // The prompt would sit over the UI tests' sample data.
        if SampleData.isRequested { return }
        #endif
        do {
            _ = try await UNUserNotificationCenter.current().requestAuthorization(options: [.badge])
        } catch {
            log.error("Badge authorization failed: \(error, privacy: .public)")
        }
    }

    /// Whether iOS will show the badge: false if the user said no at the
    /// prompt or turned badges off in the Settings app.
    static func isAllowed() async -> Bool {
        await UNUserNotificationCenter.current().notificationSettings().badgeSetting == .enabled
    }

    /// Sets the badge to the current unread count, or clears it when the
    /// badge is turned off. Does nothing visible without permission.
    @MainActor
    static func update(container: ModelContainer) async {
        var count = 0
        if isEnabled {
            do {
                count = try UnreadCount.count(in: container.mainContext)
            } catch {
                log.error("Counting unread failed: \(error, privacy: .public)")
                return
            }
        }
        do {
            try await UNUserNotificationCenter.current().setBadgeCount(count)
        } catch {
            log.info("Setting the badge failed: \(error, privacy: .public)")
        }
    }
}
