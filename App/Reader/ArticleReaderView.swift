import SrsslyCore
import SrsslyStore
import SwiftData
import SwiftUI

/// Opening an article from a list: the articles that list showed, in its
/// order, and where to start. The list is copied when opened, so marking
/// articles read doesn't pull them out from under the reader when the list
/// is filtered to unread.
struct ReaderRoute: Hashable {
    var keys: [String]
    var start: String
}

/// Reads the articles of a list one at a time, swiping left for the next
/// (older) one and right for the previous. Each article is marked read as
/// it comes on screen. Swiping past the last one goes back to the list.
struct ArticlePager: View {
    /// The page after the last article; landing on it closes the reader.
    /// Not an article key, which are all URL-derived.
    private static let endPage = "srssly:end"

    let route: ReaderRoute
    let subscriptions: [Subscription]

    @Environment(\.modelContext) private var context
    @Environment(\.dismiss) private var dismiss
    @State private var current: String?
    @State private var articles: [String: Article] = [:]
    @State private var showingWebPage = false

    init(route: ReaderRoute, subscriptions: [Subscription]) {
        self.route = route
        self.subscriptions = subscriptions
        // Starting here also makes the scroll view open on this page.
        _current = State(initialValue: route.start)
    }

    private var keys: [String] {
        var seen = Set<String>()
        return route.keys.filter { seen.insert($0).inserted }
    }

    var body: some View {
        let article = current.flatMap { articles[$0] }
        ScrollView(.horizontal) {
            // Lazy, so only the pages near the current one exist.
            LazyHStack(spacing: 0) {
                ForEach(keys + [Self.endPage], id: \.self) { key in
                    Group {
                        if key == Self.endPage {
                            CaughtUpView()
                        } else if let page = articles[key] {
                            ArticleReaderView(
                                article: page,
                                subscription: subscription(for: page),
                                showingWebPage: showingWebPage && key == current
                            )
                        } else {
                            Color.clear
                        }
                    }
                    .containerRelativeFrame([.horizontal, .vertical])
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.paging)
        .scrollPosition(id: $current)
        .scrollIndicators(.hidden)
        .ignoresSafeArea(edges: .bottom)
        .accessibilityIdentifier("reader-pager")
        .accessibilityValue(current ?? "")
        .navigationTitle(article.flatMap { subscription(for: $0)?.title } ?? "")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            // The feed's name opens its list of articles. Pushed by value,
            // like the reader itself, so it lands on top.
            if let feed = article.flatMap({ subscription(for: $0) }) {
                ToolbarItem(placement: .principal) {
                    NavigationLink(value: AppRoute.articles(feed)) {
                        HStack(spacing: 4) {
                            Text(feed.title).font(.headline).lineLimit(1)
                            Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(feed.title)
                    .accessibilityIdentifier("reader-feed-title")
                    .accessibilityHint("Shows this feed's articles")
                }
            }
            if let link = article?.link {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button(
                        showingWebPage ? "Reader" : "Web Page",
                        systemImage: showingWebPage ? "doc.plaintext" : "safari"
                    ) { showingWebPage.toggle() }
                    ShareLink(item: link)
                }
            }
        }
        .onAppear {
            if articles.isEmpty { articles = fetchArticles() }
        }
        .onChange(of: current, initial: true) { _, key in
            if key == Self.endPage { return dismiss() }
            // The next article opens as a reader, not the last one's web page.
            showingWebPage = false
            // Reading an article marks it read. Synced to other devices.
            if let key { try? ArticleStates.set(read: true, for: [key], in: context) }
        }
    }

    private func subscription(for article: Article) -> Subscription? {
        subscriptions.first { $0.id == article.subscriptionID }
    }

    private func fetchArticles() -> [String: Article] {
        let keys = route.keys
        let found = (try? context.fetch(FetchDescriptor<Article>(predicate: #Predicate { keys.contains($0.key) }))) ?? []
        return Dictionary(found.map { ($0.key, $0) }, uniquingKeysWith: { a, _ in a })
    }
}

/// What the list shows once everything in it is read; also the reader's
/// last page, so swiping past the last article lands somewhere familiar.
struct CaughtUpView: View {
    var body: some View {
        ContentUnavailableView("All Caught Up", systemImage: "checkmark.circle", description: Text("No unread articles."))
    }
}

/// Reads one article: the saved article or page when there is one, else the feed's
/// content (with its image enclosures, hover text and any extra images from site rules), all from
/// the offline cache where possible. A teaser whose page isn't saved yet
/// shows the live page instead. `showingWebPage` shows the live site.
struct ArticleReaderView: View {
    let article: Article
    let subscription: Subscription?
    var showingWebPage = false

    @Environment(\.offlineCacher) private var offlineCacher
    @State private var content: ReaderWebView.Content?

    var body: some View {
        ReaderWebView(content: content ?? .html("", base: nil), cache: offlineCacher?.cache)
            // Rebuilt once caching finishes, which may bring page extras.
            .task(id: ContentKey(showingWebPage: showingWebPage, cachedAt: article.offlineCachedAt)) {
                content = await makeContent()
            }
    }

    private struct ContentKey: Hashable {
        var showingWebPage: Bool
        var cachedAt: Date?
    }

    /// Builds the reader HTML off the main actor; parsing a big page can
    /// take a moment.
    private func makeContent() async -> ReaderWebView.Content {
        let link = article.link
        if showingWebPage, let link { return .url(link.upgradedToHTTPS) }

        let cache = offlineCacher?.cache
        let savedPage = article.offlinePageFile.flatMap { cache?.page(named: $0) }
        let rule = SiteRules.rule(article: link, feed: subscription?.feedURL)
        let byline = [subscription?.title, article.publishedAt.formatted(date: .abbreviated, time: .shortened)]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        let html = article.contentHTML ?? article.summaryHTML
        let enclosures = ReaderDocument.enclosuresToShow(article.imageEnclosures, feedHTML: html, base: link)
        let item = ReaderDocument.Item(
            title: article.title, byline: byline, link: link,
            html: html,
            // The feed's image enclosures (the comic, on Cyanide & Happiness)
            // come first, then images a site rule found on the page.
            extraImages: enclosures.map { ImageReference(url: $0) } + article.extraImages,
            showsImageTitles: rule?.showsImageTitles ?? false,
            hidesExtraImages: rule?.hidesExtraImages ?? false
        )
        let picturesFirst = ArticleExtractor.isPicturePost(feedHTML: item.html)
        let wantsPage = subscription?.cacheMode != .feedContent && enclosures.isEmpty
            && !CacheModeDetector.hasContent(ParsedItem(link: link, contentHTML: item.html))
        let extracts = CacheModeDetector.effectiveMode(
            subscription?.cacheMode ?? .automatic, siteRule: rule?.cacheMode, detected: .extractedArticle
        ) != .fullPage
        return await Task.detached(priority: .userInitiated) {
            let lookup: ReaderDocument.CacheLookup = { url in
                guard let cache, cache.hasResource(url) else { return nil }
                return OfflineFileName.resource(url)
            }
            if let savedPage, let link {
                let page = String(decoding: savedPage, as: UTF8.self)
                // An extracted article, or a whole page saved before
                // extraction existed (or for a feed not set to Full Page)
                // that can be extracted now, reads in the reader's style.
                let article = ArticleExtractor.fragment(fromSavedPage: page)
                    ?? (extracts ? ArticleExtractor.extract(page, pageURL: link, picturesFirst: picturesFirst)?.html : nil)
                if let article {
                    var extracted = item
                    extracted.html = article
                    return .html(ReaderDocument.feedContent(extracted, cached: lookup), base: link)
                }
                return .html(ReaderDocument.savedPage(page, pageURL: link, cached: lookup), base: link)
            }
            let feedContent = ReaderDocument.feedContent(item, cached: lookup)
            // A teaser (a line of text, or a thumbnail of the comic) isn't
            // the article: until the page is saved, show it live, with the
            // teaser if it can't load (offline).
            if wantsPage, let link { return .url(link, fallbackHTML: feedContent) }
            return .html(feedContent, base: link)
        }.value
    }
}
