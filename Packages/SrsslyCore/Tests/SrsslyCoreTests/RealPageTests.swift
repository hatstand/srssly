import Foundation
import SwiftSoup
import Testing
@testable import SrsslyCore

/// Regressions from real pages and feeds (see `Fixture`) that used to come
/// out wrong: The Oatmeal showed its feed thumbnail, Penny Arcade the whole
/// page instead of the comic.
@Suite struct RealPageTests {
    private func images(_ article: ArticleExtractor.Article?) throws -> [String] {
        let article = try #require(article)
        return try SwiftSoup.parseBodyFragment(article.html).select("img").array().map { try $0.attr("src") }
    }

    @Test func pennyArcadeComicPageGivesThePanelsNotTheNews() throws {
        let page = try Fixture.string("pennyarcade-comic-victor-von-dumb.html")
        let url = URL(string: "https://www.penny-arcade.com/comic/2026/11/27/victor-von-dumb")!
        let article = ArticleExtractor.extract(page, pageURL: url, picturesFirst: true)
        #expect(try images(article) == (1...3).map { "https://assets.penny-arcade.com/comics/panels/20261127-L8U35n9m-p\($0)@2x.jpg" })
        #expect(article?.html.contains("Disney") == false, "the news post beside the comic")
    }

    @Test func pennyArcadeFeedTellsComicsFromNews() throws {
        let feed = try FeedParser.parse(try Fixture.data("pennyarcade-feed.xml"))
        let comics = feed.items.filter { $0.link?.path.hasPrefix("/comic/") == true }
        let news = feed.items.filter { $0.link?.path.hasPrefix("/news/") == true }
        #expect(!comics.isEmpty && !news.isEmpty)
        #expect(comics.allSatisfy { ArticleExtractor.isPicturePost(feedHTML: $0.contentHTML ?? $0.summaryHTML) })
        // Two news posts are a line or two ("So, nothing matters?", a store
        // drop); the rest have text.
        #expect(news.filter { ArticleExtractor.isPicturePost(feedHTML: $0.contentHTML ?? $0.summaryHTML) }.count == 2)
        #expect(SiteScripts.bundled.site(article: comics[0].link, feed: nil)?.cacheMode == .extractedArticle)
    }

    @Test func theOatmealPostGivesItsStripWithoutThumbnails() throws {
        let page = try Fixture.string("theoatmeal-blog-science_book_news.html")
        let url = URL(string: "https://theoatmeal.com/blog/science_book_news")!
        let images = try images(ArticleExtractor.extract(page, pageURL: url, picturesFirst: true))
        #expect(images == (1...27).map { "https://s3.amazonaws.com/theoatmeal-img/blog/science_book_news/\($0).png" })
    }

    @Test func theOatmealComicGivesTheComic() throws {
        let page = try Fixture.string("theoatmeal-comic-oracle_scars.html")
        let url = URL(string: "https://theoatmeal.com/comics/oracle_scars")!
        let images = try images(ArticleExtractor.extract(page, pageURL: url, picturesFirst: true))
        #expect(images.first == "https://s3.amazonaws.com/theoatmeal-img/comics/oracle_scars/oracle_scars.png")
        #expect(!images.contains { $0.contains("/thumbnails/") })
    }

    /// Saved from a browser (images point at the saved copy's files).
    @Test func phoronixGivesTheArticleNotTheAuthorBio() throws {
        let page = try Fixture.string("phoronix-news-Linux-7.5-Zlib-Update.html")
        let url = URL(string: "https://www.phoronix.com/news/Linux-7.5-Zlib-Update")!
        let article = try #require(ArticleExtractor.extract(page, pageURL: url))
        #expect(article.html.contains("Zlib 1.1.3 debuted back in July of 1998"))
        #expect(article.html.contains("long overdue Zlib DEFLATE upgrade"))
        #expect(!article.html.contains("principal author"), "the author bio below the article")
        #expect(!article.html.contains("Related News"))
    }
}
