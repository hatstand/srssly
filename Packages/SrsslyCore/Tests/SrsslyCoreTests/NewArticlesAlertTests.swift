import Foundation
import Testing
@testable import SrsslyCore

@Suite struct NewArticlesAlertTests {
    /// British English joins lists without a serial comma.
    let gb = Locale(identifier: "en_GB")

    @Test func nothingNewMeansNoAlert() {
        #expect(NewArticlesAlert(feeds: []) == nil)
        #expect(NewArticlesAlert(feeds: [("xkcd", 0)]) == nil)
    }

    @Test func oneFeed() throws {
        let one = try #require(NewArticlesAlert(feeds: [("xkcd", 1)]))
        #expect(one.title == "1 new article")
        #expect(one.body == "From xkcd")
        #expect(NewArticlesAlert(feeds: [("xkcd", 2)])?.title == "2 new articles")
    }

    @Test func namesBusiestFeedsFirst() {
        let alert = NewArticlesAlert(feeds: [("SMBC", 1), ("xkcd", 0), ("Ars", 4), ("C&H", 1)], locale: gb)
        #expect(alert?.title == "6 new articles")
        #expect(alert?.body == "From Ars, C&H and SMBC")
    }

    @Test func manyFeedsAreSummed() {
        let alert = NewArticlesAlert(feeds: [("A", 1), ("B", 1), ("C", 1), ("D", 1)], locale: gb)
        #expect(alert?.title == "4 new articles")
        #expect(alert?.body == "From A, B and 2 more")
    }

    @Test func untitledFeedsGetAName() {
        #expect(NewArticlesAlert(feeds: [("", 1)])?.body == "From Untitled feed")
    }

    @Test func listJoiningFollowsTheLocale() {
        let us = NewArticlesAlert(feeds: [("A", 1), ("B", 1), ("C", 1)], locale: Locale(identifier: "en_US"))
        #expect(us?.body == "From A, B, and C")
    }
}
