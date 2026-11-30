import Foundation
import SwiftData
import Testing
@testable import SrsslyStore

@MainActor
@Suite struct UnreadCountTests {
    let container: ModelContainer
    var context: ModelContext { container.mainContext }
    let feed = UUID()

    init() throws {
        container = try SrsslyStore.makeContainer(inMemory: true)
    }

    /// Later keys are older.
    private func addArticles(_ keys: [String]) throws {
        for (i, key) in keys.enumerated() {
            context.insert(Article(
                key: key, subscriptionID: feed, guid: key, title: key, link: nil,
                publishedAt: Date(timeIntervalSince1970: 1_800_000_000 - Double(i) * 60)
            ))
        }
        try context.save()
    }

    @Test func emptyStoreIsZero() throws {
        #expect(try UnreadCount.count(in: context) == 0)
    }

    @Test func everyArticleStartsUnread() throws {
        try addArticles(["a", "b", "c"])
        #expect(try UnreadCount.count(in: context) == 3)
    }

    @Test func readArticlesDontCount() throws {
        try addArticles(["a", "b", "c"])
        try ArticleStates.set(read: true, for: ["a", "b"], in: context)
        #expect(try UnreadCount.count(in: context) == 1)

        try ArticleStates.set(read: false, for: ["a"], in: context)
        #expect(try UnreadCount.count(in: context) == 2, "marked unread again")
    }

    @Test func starredButUnreadStillCounts() throws {
        try addArticles(["a"])
        try ArticleStates.set(starred: true, for: ["a"], in: context)
        #expect(try UnreadCount.count(in: context) == 1)
    }

    @Test func readStatesForMissingArticlesAreIgnored() throws {
        try addArticles(["a", "b"])
        // Read on another device, or from a feed since unsubscribed here.
        try ArticleStates.set(read: true, for: ["elsewhere1", "elsewhere2", "a"], in: context)
        #expect(try UnreadCount.count(in: context) == 1)
    }

    @Test func onlyCountsWhatTheTimelineShows() throws {
        try addArticles(["new", "middle", "old"])
        // The timeline's newest two are read; "old" is past its limit.
        try ArticleStates.set(read: true, for: ["new", "middle"], in: context)
        #expect(try UnreadCount.count(in: context, window: 2) == 0)
        #expect(try UnreadCount.count(in: context, window: 3) == 1)

        try ArticleStates.set(read: false, for: ["new"], in: context)
        #expect(try UnreadCount.count(in: context, window: 2) == 1)
    }
}
