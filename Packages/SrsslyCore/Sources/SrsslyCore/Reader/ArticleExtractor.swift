import Foundation
import SrsslyRust

/// Pulls the article out of a web page, leaving the site's navigation,
/// banners, menus, share buttons and footers behind.
///
/// The extractor is the shared Rust code (rust/srssly-content, a small take
/// on Mozilla's Readability), the same as the web client's. The result is
/// an HTML fragment with absolute URLs that the reader styles itself, so it
/// reads the same on every site and follows dark mode.
public enum ArticleExtractor {
    /// Starts a saved page that holds an extracted article rather than the
    /// whole web page.
    public static let marker = "<!-- srssly:extracted-article -->\n"

    public struct Article: Sendable, Equatable {
        /// The article's content: an HTML fragment with absolute URLs.
        public var html: String
        /// The page's title, if it had one.
        public var title: String?
    }

    /// Whether a post whose feed entry is `feedHTML` is mostly pictures.
    public static func isPicturePost(feedHTML: String?) -> Bool {
        SrsslyRust.isPicturePost(feedHtml: feedHTML)
    }

    /// The article in `html`, or nil if nothing on the page looks like one.
    /// A page with too little text for an article, such as a comic, gives
    /// its pictures. With `picturesFirst` (for picture posts), the
    /// pictures are tried first, so a comic beside a news post gives the
    /// comic.
    public static func extract(_ html: String, pageURL: URL, picturesFirst: Bool = false) -> Article? {
        extractArticle(html: html, pageUrl: pageURL.absoluteString, picturesFirst: picturesFirst)
            .map { Article(html: $0.html, title: $0.title) }
    }

    /// The saved-page form of an extracted article.
    public static func savedPage(_ article: Article) -> Data {
        Data((marker + article.html).utf8)
    }

    /// The article fragment from a saved page, or nil if the page is a
    /// whole web page.
    public static func fragment(fromSavedPage page: String) -> String? {
        page.hasPrefix(marker) ? String(page.dropFirst(marker.count)) : nil
    }
}
