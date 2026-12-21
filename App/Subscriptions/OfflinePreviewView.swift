import SrsslyCore
import SrsslyStore
import SwiftData
import SwiftUI

/// The feed's latest article as the reader will show it once saved with
/// `mode`, so the offline setting's effect is visible before choosing it.
/// The linked page is downloaded once, when a mode needs it, and kept
/// while the settings are open so switching modes is instant.
struct OfflinePreviewView: View {
    let subscription: Subscription
    let mode: CacheMode

    @Query private var latest: [Article]
    @State private var page: FetchedResource?
    @State private var pageError: String?
    @State private var html: String?

    private static let fetcher = HTTPResourceFetcher()

    init(subscription: Subscription, mode: CacheMode) {
        self.subscription = subscription
        self.mode = mode
        let id = subscription.id
        var newest = FetchDescriptor<Article>(
            predicate: #Predicate { $0.subscriptionID == id },
            sortBy: [SortDescriptor(\.publishedAt, order: .reverse)]
        )
        newest.fetchLimit = 1
        _latest = Query(newest)
    }

    var body: some View {
        if let article = latest.first {
            ReaderWebView(content: .html(html ?? "", base: article.link), cache: nil)
                .frame(height: 420)
                .overlay { if html == nil { ProgressView() } }
                .task(id: "\(article.key) \(mode.rawValue)") { await render(article) }
            if let pageError, OfflinePreview.needsPage(mode) {
                Text("The page didn't load (\(pageError)), so this is the feed's content.")
                    .font(.footnote)
                    .foregroundStyle(.orange)
            }
        } else {
            Text("No articles yet.")
                .foregroundStyle(.secondary)
        }
    }

    private func render(_ article: Article) async {
        if OfflinePreview.needsPage(mode), page == nil, pageError == nil, let link = article.link {
            do throws(ResourceFetchError) {
                // Asked for while looking at it, so on any network.
                let site = SiteScripts.bundled.site(article: link, feed: subscription.feedURL)
                page = try await Self.fetcher.fetch(
                    link, allowsCellular: true, acceptsErrorStatus: site?.pagesHaveErrorStatus ?? false
                )
            } catch {
                // Switching modes mid-download cancels it; that's no error.
                guard !Task.isCancelled else { return }
                pageError = String(describing: error)
            }
        }
        let item = ReaderDocument.Item(article: article, subscription: subscription)
        let mode = mode
        let page = page
        // Extracting from a big page can take a moment.
        let rendered = await Task.detached(priority: .userInitiated) {
            OfflinePreview.html(
                item, mode: mode,
                page: page.map { String(decoding: $0.data, as: UTF8.self) },
                pageURL: page?.finalURL
            )
        }.value
        // A later mode may already be showing.
        if !Task.isCancelled { html = rendered }
    }
}
