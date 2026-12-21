import Foundation
import SrsslyCore
import SwiftData
import Testing
@testable import SrsslyStore

/// Serves canned resources by URL and records what was asked for.
actor StubResourceFetcher: ResourceFetching {
    var responses: [URL: Result<FetchedResource, ResourceFetchError>] = [:]
    var requests: [(URL, Bool)] = []
    /// HTTP error statuses sent with a page's body.
    var statuses: [URL: Int] = [:]

    func set(_ url: String, html: String, status: Int? = nil) {
        let u = URL(string: url)!
        responses[u] = .success(FetchedResource(data: Data(html.utf8), mimeType: "text/html", finalURL: u))
        statuses[u] = status
    }

    func set(_ url: String, bytes: Int) {
        let u = URL(string: url)!
        responses[u] = .success(FetchedResource(data: Data(repeating: 7, count: bytes), mimeType: "image/png", finalURL: u))
    }

    func set(_ url: String, error: ResourceFetchError) { responses[URL(string: url)!] = .failure(error) }

    func requested() -> [URL] { requests.map(\.0) }
    func cellularFlags() -> [Bool] { requests.map(\.1) }

    func fetch(_ url: URL, allowsCellular: Bool, acceptsErrorStatus: Bool) async throws(ResourceFetchError) -> FetchedResource {
        requests.append((url, allowsCellular))
        guard let response = responses[url] else { throw .http(status: 404) }
        if let status = statuses[url], !acceptsErrorStatus { throw .http(status: status) }
        return try response.get()
    }
}

@MainActor
@Suite struct OfflineCacherTests {
    let container: ModelContainer
    let cache: OfflineCache
    let fetcher = StubResourceFetcher()
    let now = Date(timeIntervalSince1970: 1_800_000_000)

    init() throws {
        container = try SrsslyStore.makeContainer(inMemory: true)
        cache = try OfflineCache(directory: FileManager.default.temporaryDirectory
            .appending(path: "OfflineCacherTests-\(UUID().uuidString)", directoryHint: .isDirectory))
    }

    private func makeCacher(_ policy: OfflineCachePolicy = .standard) -> OfflineCacher {
        OfflineCacher(container: container, cache: cache, fetcher: fetcher, policy: policy)
    }

    @discardableResult
    private func subscription(_ feed: String, mode: CacheMode = .automatic, detected: CacheMode? = nil) throws -> Subscription {
        let sub = Subscription(feedURL: URL(string: feed)!, title: feed)
        sub.cacheMode = mode
        container.mainContext.insert(sub)
        if let detected {
            let state = FeedFetchState(subscriptionID: sub.id)
            state.detectedCacheModeRaw = detected.rawValue
            container.mainContext.insert(state)
        }
        try container.mainContext.save()
        return sub
    }

    @discardableResult
    private func article(_ sub: Subscription, _ guid: String, link: String?, html: String? = nil, age: TimeInterval = 3600) throws -> Article {
        let article = Article(
            key: "\(sub.id.uuidString.lowercased()):\(guid)", subscriptionID: sub.id, guid: guid, title: guid,
            link: link.flatMap(URL.init(string:)), publishedAt: now.addingTimeInterval(-age), summaryHTML: html
        )
        container.mainContext.insert(article)
        try container.mainContext.save()
        return article
    }

    private func stored(_ key: String) throws -> Article {
        try #require(try ModelContext(container).fetch(FetchDescriptor<Article>(predicate: #Predicate { $0.key == key })).first)
    }

    @Test func feedContentDownloadsTheFeedsImages() async throws {
        let sub = try subscription("https://comic.test/rss", detected: .feedContent)
        let a = try article(sub, "1", link: "https://comic.test/1", html: #"<img src="/c/1.png" title="hover">"#)
        await fetcher.set("https://comic.test/c/1.png", bytes: 100)

        let summary = await makeCacher().run(allowsCellular: false, now: now)

        #expect(summary.cached == 1)
        #expect(summary.bytes == 100)
        #expect(await fetcher.requested() == [URL(string: "https://comic.test/c/1.png")!], "the page itself isn't fetched")
        #expect(await fetcher.cellularFlags() == [false])
        let saved = try stored(a.key)
        #expect(saved.offlineCachedAt == now)
        #expect(saved.offlinePageFile == nil)
        #expect(saved.offlineResources == [OfflineFileName.resource(URL(string: "https://comic.test/c/1.png")!)])
        #expect(cache.hasResource(URL(string: "https://comic.test/c/1.png")!))
    }

    /// Regression: Cyanide & Happiness's comic is only an enclosure.
    @Test func cyanideAndHappinessComicIsCachedFromItsEnclosure() async throws {
        let feed = try FeedParser.parse(try fixture("explosm-rss.xml"))
        let item = try #require(feed.items.first)
        let comic = try #require(item.imageEnclosures.first)
        let sub = try subscription("https://explosm.net/rss.xml", detected: CacheModeDetector.detect(feed.items))
        let a = try article(sub, "1", link: item.link?.absoluteString, html: item.summaryHTML)
        a.imageEnclosures = item.imageEnclosures
        try container.mainContext.save()
        await fetcher.set(comic.absoluteString, bytes: 100)

        let summary = await makeCacher().run(allowsCellular: false, now: now)

        #expect(summary.cached == 1)
        #expect(await fetcher.requested() == [comic], "only the comic, not the page")
        #expect(try stored(a.key).offlineResources == [OfflineFileName.resource(comic)])
        #expect(cache.hasResource(comic))
    }

    @Test func fullPageSavesThePageAndItsImages() async throws {
        let sub = try subscription("https://news.test/rss", mode: .fullPage)
        let a = try article(sub, "1", link: "https://news.test/story", html: "Teaser")
        await fetcher.set("https://news.test/story", html: #"<link rel="stylesheet" href="/s.css"><img src="hero.jpg">"#)
        await fetcher.set("https://news.test/hero.jpg", bytes: 50)
        await fetcher.set("https://news.test/s.css", bytes: 10)

        let summary = await makeCacher().run(allowsCellular: true, now: now)

        #expect(summary.cached == 1)
        let saved = try stored(a.key)
        let page = try #require(saved.offlinePageFile)
        #expect(cache.page(named: page).map { String(decoding: $0, as: UTF8.self) }?.contains("hero.jpg") == true)
        #expect(saved.offlineResources.count == 2)
        #expect(await fetcher.cellularFlags().allSatisfy { $0 })
    }

    @Test func summaryFeedsSaveTheExtractedArticleAndOnlyItsImages() async throws {
        let sub = try subscription("https://news.test/rss", detected: .extractedArticle)
        let a = try article(sub, "1", link: "https://news.test/story", html: "Teaser")
        let paragraph = "<p>" + String(repeating: "The story goes on, and on, and on. ", count: 8) + "</p>"
        await fetcher.set("https://news.test/story", html: """
            <html><head><link rel="stylesheet" href="/s.css"></head><body>
            <nav><a href="/">Home</a><img src="/logo.png"></nav>
            <div class="post-content">\(paragraph)<img src="/figure.jpg">\(paragraph)</div>
            <div class="sidebar"><img src="/ad.png"></div>
            </body></html>
            """)
        await fetcher.set("https://news.test/figure.jpg", bytes: 50)

        let summary = await makeCacher().run(allowsCellular: false, now: now)

        #expect(summary.cached == 1)
        #expect(await fetcher.requested().map(\.lastPathComponent) == ["story", "figure.jpg"])
        let saved = try stored(a.key)
        let page = try #require(saved.offlinePageFile.flatMap { cache.page(named: $0) }.map { String(decoding: $0, as: UTF8.self) })
        let fragment = try #require(ArticleExtractor.fragment(fromSavedPage: page))
        #expect(fragment.contains("The story goes on"))
        #expect(!fragment.contains("Home"))
        #expect(saved.offlineResources == [OfflineFileName.resource(URL(string: "https://news.test/figure.jpg")!)])
    }

    @Test func picturePostsKeepTheComicNotTheNewsBesideIt() async throws {
        let sub = try subscription("https://comic.test/rss", detected: .extractedArticle)
        let a = try article(sub, "1", link: "https://comic.test/strip", html: "New Comic: Strip")
        let paragraph = "<p>" + String(repeating: "The story goes on, and on, and on. ", count: 8) + "</p>"
        await fetcher.set("https://comic.test/strip", html: """
            <html><body><div id="comic"><img src="/p1.png"><img src="/p2.png"></div>
            <div class="post-content">\(paragraph)\(paragraph)</div></body></html>
            """)

        await makeCacher().run(allowsCellular: false, now: now)

        let page = try #require(try stored(a.key).offlinePageFile.flatMap { cache.page(named: $0) })
        let fragment = try #require(ArticleExtractor.fragment(fromSavedPage: String(decoding: page, as: UTF8.self)))
        #expect(fragment.contains("p2.png"))
        #expect(!fragment.contains("The story goes on"))
    }

    @Test func pagesWithoutAnArticleAreSavedWhole() async throws {
        let sub = try subscription("https://news.test/rss", detected: .extractedArticle)
        let a = try article(sub, "1", link: "https://news.test/app")
        await fetcher.set("https://news.test/app", html: #"<link rel="stylesheet" href="/s.css"><div id="root">Loading…</div>"#)
        await fetcher.set("https://news.test/s.css", bytes: 10)

        await makeCacher().run(allowsCellular: false, now: now)

        let page = try #require(try stored(a.key).offlinePageFile.flatMap { cache.page(named: $0) })
        #expect(ArticleExtractor.fragment(fromSavedPage: String(decoding: page, as: UTF8.self)) == nil)
        #expect(cache.hasResource(URL(string: "https://news.test/s.css")!))
    }

    @Test func subscriptionChoiceOverridesDetection() async throws {
        let sub = try subscription("https://news.test/rss", mode: .fullPage, detected: .feedContent)
        try article(sub, "1", link: "https://news.test/a")
        await fetcher.set("https://news.test/a", html: "<p>Page</p>")
        await makeCacher().run(allowsCellular: false, now: now)
        #expect(await fetcher.requested() == [URL(string: "https://news.test/a")!])
    }

    @Test func smbcBonusPanelIsFetchedFromThePage() async throws {
        let sub = try subscription("https://www.smbc-comics.com/comic/rss", detected: .feedContent)
        let a = try article(sub, "1", link: "https://www.smbc-comics.com/comic/today",
                            html: #"<img src="https://www.smbc-comics.com/comics/today.png">"#)
        // SMBC really does send every page with a 500.
        await fetcher.set("https://www.smbc-comics.com/comic/today", html: """
        <img title="Hover!" src="/comics/today.png" id="cc-comic">
        <div id="aftercomic" style="display:none"><img src="/comics/todayafter.png"></div>
        """, status: 500)
        await fetcher.set("https://www.smbc-comics.com/comics/today.png", bytes: 30)
        await fetcher.set("https://www.smbc-comics.com/comics/todayafter.png", bytes: 20)

        #expect(await makeCacher().run(allowsCellular: false, now: now).cached == 1)

        let saved = try stored(a.key)
        #expect(saved.offlinePageFile == nil, "feed content is enough; the page is only read for extras")
        #expect(saved.extraImages.map(\.title) == ["Hover!", nil])
        #expect(saved.extraImages.last?.url.lastPathComponent == "todayafter.png")
        #expect(cache.hasResource(URL(string: "https://www.smbc-comics.com/comics/todayafter.png")!))
        #expect(await fetcher.requested().filter { $0.lastPathComponent == "today.png" }.count == 1, "shared image fetched once")
    }

    @Test(arguments: SMBCFixtures.comics)
    func realSMBCPageServedWith500CachesTheBonusPanel(comic: String) async throws {
        let item = try SMBCFixtures.item(comic)
        let link = SMBCFixtures.pageURL(comic)
        let sub = try subscription("https://www.smbc-comics.com/comic/rss", detected: .feedContent)
        let a = try article(sub, comic, link: link.absoluteString, html: item.summaryHTML)
        await fetcher.set(link.absoluteString, html: try SMBCFixtures.page(comic), status: 500)
        let images = SiteScripts.bundled.pageExtras(site: "SMBC", html: try SMBCFixtures.page(comic), pageURL: link).images
        for image in images { await fetcher.set(image.url.absoluteString, bytes: 10) }

        #expect(await makeCacher().run(allowsCellular: false, now: now).cached == 1)

        let saved = try stored(a.key)
        let bonus = try #require(saved.extraImages.last)
        #expect(bonus.url.lastPathComponent.hasSuffix("after.webp"))
        #expect(cache.hasResource(bonus.url), "bonus panel kept for offline reading")
        #expect(saved.extraImagesHidden, "behind the red button, as SMBC's script says")
    }

    @Test func errorStatusPageWithoutTheRulesImagesIsRetried() async throws {
        let sub = try subscription("https://www.smbc-comics.com/comic/rss", detected: .feedContent)
        let a = try article(sub, "1", link: "https://www.smbc-comics.com/comic/down")
        await fetcher.set("https://www.smbc-comics.com/comic/down", html: "<p>Internal Server Error</p>", status: 500)

        #expect(await makeCacher().run(allowsCellular: false, now: now).failed == 1)
        #expect(try stored(a.key).offlineCachedAt == nil)
    }

    @Test func errorStatusFailsWithoutASiteRule() async throws {
        let sub = try subscription("https://news.test/rss", detected: .fullPage)
        let a = try article(sub, "1", link: "https://news.test/a")
        await fetcher.set("https://news.test/a", html: "<p>Oops</p>", status: 500)

        #expect(await makeCacher().run(allowsCellular: false, now: now).failed == 1)
        #expect(try stored(a.key).offlineError?.contains("500") == true)
    }

    @Test func siteRuleOverridesDetection() async throws {
        let sub = try subscription("https://www.penny-arcade.com/feed", detected: .feedContent)
        let a = try article(sub, "1", link: "https://www.penny-arcade.com/comic/x", html: "New Comic: X")
        await fetcher.set("https://www.penny-arcade.com/comic/x", html: "<p>The whole comic</p>")

        await makeCacher().run(allowsCellular: false, now: now)

        #expect(try stored(a.key).offlinePageFile != nil)
    }

    @Test func pageFailuresCountAndEventuallyGiveUp() async throws {
        let sub = try subscription("https://news.test/rss", detected: .fullPage)
        let a = try article(sub, "1", link: "https://news.test/gone")
        await fetcher.set("https://news.test/gone", error: .http(status: 500))
        var policy = OfflineCachePolicy()
        policy.maxAttempts = 2
        let cacher = makeCacher(policy)

        #expect(await cacher.run(allowsCellular: false, now: now).failed == 1)
        #expect(await cacher.run(allowsCellular: false, now: now).failed == 1)
        #expect(await cacher.run(allowsCellular: false, now: now).failed == 0, "gave up after two attempts")
        let saved = try stored(a.key)
        #expect(saved.offlineAttempts == 2)
        #expect(saved.offlineCachedAt == nil)
        #expect(saved.offlineError != nil)
    }

    @Test func missingImagesDontFailTheArticle() async throws {
        let sub = try subscription("https://comic.test/rss", detected: .feedContent)
        let a = try article(sub, "1", link: "https://comic.test/1", html: #"<img src="https://comic.test/missing.png">"#)
        #expect(await makeCacher().run(allowsCellular: false, now: now).cached == 1)
        #expect(try stored(a.key).offlineResources.isEmpty)
    }

    @Test func noAllowedNetworkStopsWithoutCountingFailures() async throws {
        let sub = try subscription("https://news.test/rss", detected: .fullPage)
        let a = try article(sub, "1", link: "https://news.test/a")
        await fetcher.set("https://news.test/a", error: .networkUnavailable)
        var policy = OfflineCachePolicy()
        policy.maxConcurrentArticles = 1

        let summary = await makeCacher(policy).run(allowsCellular: false, now: now)

        #expect(summary.stoppedForNetwork)
        #expect(summary.failed == 0)
        #expect(try stored(a.key).offlineAttempts == 0)
    }

    @Test func newestFirstAndOldArticlesSkipped() async throws {
        let sub = try subscription("https://news.test/rss", detected: .fullPage)
        try article(sub, "old", link: "https://news.test/old", age: 40 * 24 * 3600)
        try article(sub, "older", link: "https://news.test/older", age: 7200)
        try article(sub, "newer", link: "https://news.test/newer", age: 60)
        for path in ["old", "older", "newer"] { await fetcher.set("https://news.test/\(path)", html: "<p>\(path)</p>") }
        var policy = OfflineCachePolicy()
        policy.maxConcurrentArticles = 1

        await makeCacher(policy).run(allowsCellular: false, now: now)

        #expect(await fetcher.requested().map(\.lastPathComponent) == ["newer", "older"])
    }

    @Test func sharedImagesDownloadOnce() async throws {
        let sub = try subscription("https://comic.test/rss", detected: .feedContent)
        try article(sub, "1", link: "https://comic.test/1", html: #"<img src="https://comic.test/logo.png">"#)
        try article(sub, "2", link: "https://comic.test/2", html: #"<img src="https://comic.test/logo.png">"#, age: 7200)
        await fetcher.set("https://comic.test/logo.png", bytes: 5)
        var policy = OfflineCachePolicy()
        policy.maxConcurrentArticles = 1

        #expect(await makeCacher(policy).run(allowsCellular: false, now: now).cached == 2)
        #expect(await fetcher.requested().count == 1)
    }

    @Test func pruneRemovesOldUnstarredAndUnusedFiles() async throws {
        let sub = try subscription("https://comic.test/rss", detected: .feedContent)
        let old = try article(sub, "old", link: "https://comic.test/old", html: #"<img src="https://comic.test/old.png">"#, age: 20 * 24 * 3600)
        let starred = try article(sub, "starred", link: "https://comic.test/s", html: #"<img src="https://comic.test/s.png">"#, age: 20 * 24 * 3600)
        await fetcher.set("https://comic.test/old.png", bytes: 10)
        await fetcher.set("https://comic.test/s.png", bytes: 10)
        container.mainContext.insert(ArticleState(articleKey: starred.key, isStarred: true))
        try container.mainContext.save()
        let cacher = makeCacher()
        #expect(await cacher.run(allowsCellular: false, now: now).cached == 2)

        // Fifteen days later both are past the 30-day limit.
        let freed = await cacher.prune(now: now.addingTimeInterval(15 * 24 * 3600))

        #expect(freed == 10)
        #expect(try stored(old.key).offlineCachedAt == nil)
        #expect(try stored(starred.key).offlineCachedAt != nil)
        #expect(!cache.hasResource(URL(string: "https://comic.test/old.png")!))
        #expect(cache.hasResource(URL(string: "https://comic.test/s.png")!))
        #expect(await cacher.run(allowsCellular: false, now: now.addingTimeInterval(15 * 24 * 3600)).cached == 0,
                "pruned articles aren't downloaded again")
    }

    @Test func pruneKeepsTheCacheUnderItsSizeLimit() async throws {
        let sub = try subscription("https://comic.test/rss", detected: .feedContent)
        let older = try article(sub, "a", link: "https://comic.test/a", html: #"<img src="https://comic.test/a.png">"#, age: 7200)
        let newer = try article(sub, "b", link: "https://comic.test/b", html: #"<img src="https://comic.test/b.png">"#, age: 60)
        await fetcher.set("https://comic.test/a.png", bytes: 60)
        await fetcher.set("https://comic.test/b.png", bytes: 60)
        var policy = OfflineCachePolicy()
        policy.maxTotalBytes = 100
        let cacher = makeCacher(policy)
        await cacher.run(allowsCellular: false, now: now)

        await cacher.prune(now: now)

        #expect(try stored(older.key).offlineCachedAt == nil, "oldest goes first")
        #expect(try stored(newer.key).offlineCachedAt != nil)
        #expect(cache.totalBytes() == 60)
    }
}

@MainActor
@Suite struct DetectedCacheModeTests {
    @Test func refresherRecordsTheDetectedMode() async throws {
        let container = try SrsslyStore.makeContainer(inMemory: true)
        let url = URL(string: "https://teaser.test/feed")!
        container.mainContext.insert(Subscription(feedURL: url, title: "T"))
        try container.mainContext.save()
        let fetcher = StubFetcher()
        await fetcher.set(url, updated([
            ParsedItem(guid: "1", link: URL(string: "https://teaser.test/1"), summaryHTML: "Read more"),
        ]))

        await FeedRefresher(container: container, fetcher: fetcher).refresh()

        let state = try #require(try ModelContext(container).fetch(FetchDescriptor<FeedFetchState>()).first)
        #expect(state.detectedCacheMode == .extractedArticle)
    }
}
