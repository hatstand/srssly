import Foundation
import SwiftData

extension Article {
    /// How many of the newest articles the timeline loads. Older ones never
    /// show in the main list, so the badge leaves them out too.
    public static let timelineLimit = 500
}

/// The number of unread articles, for the app icon badge.
public enum UnreadCount {
    /// Unread articles among the newest `window`, so the badge matches the
    /// timeline: an old unread article past the timeline's limit can't be
    /// seen or marked read there, and would keep the badge up forever.
    ///
    /// Read states can name articles this device doesn't have (unsubscribed,
    /// or only ever fetched on another device), so they are matched against
    /// the articles here rather than subtracted from the total.
    public static func count(in context: ModelContext, window: Int = Article.timelineLimit) throws -> Int {
        let readKeys = Set(try context.fetch(FetchDescriptor<ArticleState>(
            predicate: #Predicate { $0.isRead }
        )).map(\.articleKey))
        var newest = FetchDescriptor<Article>(sortBy: [SortDescriptor(\.publishedAt, order: .reverse)])
        newest.fetchLimit = window
        newest.propertiesToFetch = [\.key]
        return try context.fetch(newest).count { !readKeys.contains($0.key) }
    }
}
