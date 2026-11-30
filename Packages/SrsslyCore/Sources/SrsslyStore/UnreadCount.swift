import Foundation
import SwiftData

/// The number of unread articles, for the app icon badge.
public enum UnreadCount {
    /// Articles on this device that aren't marked read.
    ///
    /// Read states can name articles this device doesn't have (unsubscribed,
    /// or only ever fetched on another device), so they are matched against
    /// the articles here rather than subtracted from the total.
    public static func count(in context: ModelContext) throws -> Int {
        let readKeys = Set(try context.fetch(FetchDescriptor<ArticleState>(
            predicate: #Predicate { $0.isRead }
        )).map(\.articleKey))
        let all = try context.fetchCount(FetchDescriptor<Article>())
        guard !readKeys.isEmpty else { return all }
        let read = try context.fetchCount(FetchDescriptor<Article>(
            predicate: #Predicate { readKeys.contains($0.key) }
        ))
        return all - read
    }
}
