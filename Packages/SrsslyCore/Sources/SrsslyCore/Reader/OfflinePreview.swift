import Foundation

/// What the reader shows for an article once it's saved with each offline
/// setting, so a feed's settings can preview the choice before anything is
/// saved. Nothing comes from the offline cache: images load from the web.
public enum OfflinePreview {
    /// Whether previewing `mode` needs the article's linked page.
    public static func needsPage(_ mode: CacheMode) -> Bool {
        mode == .extractedArticle || mode == .fullPage
    }

    /// The reader HTML for `item` saved with `mode` (already resolved, so not
    /// `.automatic`). `page` is the linked page, fetched from `pageURL`;
    /// without it, the feed's content is shown.
    public static func html(_ item: ReaderDocument.Item, mode: CacheMode, page: String?, pageURL: URL?) -> String {
        let live: ReaderDocument.CacheLookup = { _ in nil }
        guard needsPage(mode), let page, let pageURL else {
            return ReaderDocument.feedContent(item, cached: live)
        }
        let picturesFirst = ArticleExtractor.isPicturePost(feedHTML: item.html)
        if mode == .extractedArticle,
           let article = ArticleExtractor.extract(page, pageURL: pageURL, picturesFirst: picturesFirst) {
            var extracted = item
            extracted.html = article.html
            return ReaderDocument.feedContent(extracted, cached: live)
        }
        // Full Page, or Article on a page with nothing that looks like an
        // article, where the whole page is kept instead.
        return ReaderDocument.savedPage(page, pageURL: pageURL, cached: live)
    }
}
