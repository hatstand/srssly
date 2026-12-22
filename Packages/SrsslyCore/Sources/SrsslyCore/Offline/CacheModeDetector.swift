import CryptoKit
import Foundation
import SrsslyRust

/// Picks how to keep a feed's articles offline when its subscription is set
/// to `CacheMode.automatic`.
///
/// Most feeds either carry the whole post (full-text blogs, and most comics,
/// whose items are just the image) or only a teaser that links out. A feed
/// whose items mostly have real content is `.feedContent`; otherwise the
/// article is extracted from the linked page (`.extractedArticle`). Whole
/// pages (`.fullPage`) are only kept when a site script or the subscription
/// asks for them, e.g. comics whose page *is* the content.
///
/// The decision is the shared Rust code's (rust/srssly-content), the same as
/// the web client's.
public enum CacheModeDetector {
    /// The mode for a feed, from its latest items.
    public static func detect(_ items: [ParsedItem]) -> CacheMode {
        let items = items.map {
            FeedItemContent(
                link: $0.link?.absoluteString, html: $0.contentHTML ?? $0.summaryHTML,
                hasImageEnclosures: !$0.imageEnclosures.isEmpty
            )
        }
        return CacheMode(rawValue: detectCacheMode(items: items)) ?? .feedContent
    }

    /// The mode to use for an item: the subscription's choice; when that is
    /// automatic, a site script's mode; else the mode detected from the feed.
    ///
    /// Detection used to say `.fullPage` for summary-only feeds; that is
    /// read as `.extractedArticle` until the feed is next refreshed.
    public static func effectiveMode(_ chosen: CacheMode, siteRule: CacheMode? = nil, detected: CacheMode) -> CacheMode {
        let mode = effectiveCacheMode(chosen: chosen.rawValue, site: siteRule?.rawValue, detected: detected.rawValue)
        return CacheMode(rawValue: mode) ?? chosen
    }

    /// Whether an item's own HTML is worth reading on its own: long enough
    /// to be the post, or carrying an image (a comic) that isn't just a
    /// thumbnail of what's on the page. An item without a link has nothing
    /// else to read, so it counts.
    public static func hasContent(_ item: ParsedItem) -> Bool {
        detect([item]) == .feedContent
    }
}

/// File names for the offline cache: stable, safe on any file system, and
/// the same for the same URL so shared images download once.
public enum OfflineFileName {
    /// The name for a downloaded resource. Keeps a short extension so the
    /// file's type is obvious when serving it.
    public static func resource(_ url: URL) -> String {
        let ext = url.pathExtension.lowercased()
        let safeExt = ext.count <= 5 && !ext.isEmpty && ext.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber) }) ? "." + ext : ""
        return hash(url.absoluteString) + safeExt
    }

    /// The name for an article's saved page.
    public static func page(articleKey: String) -> String {
        hash(articleKey) + ".html"
    }

    private static func hash(_ s: String) -> String {
        SHA256.hash(data: Data(s.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined()
    }
}
