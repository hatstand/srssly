import Foundation
import SrsslyCore
import SwiftData

// Models in this file stay on the device. They are a cache of what the feeds
// returned and can be rebuilt by fetching again.

/// An item from a feed.
@Model
public final class Article {
    #Index<Article>([\.publishedAt], [\.subscriptionID, \.publishedAt])

    /// `ArticleKey` for this item; joins to the synced `ArticleState`.
    @Attribute(.unique) public var key: String
    public var subscriptionID: UUID
    public var guid: String?
    public var title: String
    public var linkString: String?
    public var author: String?
    public var publishedAt: Date
    public var summaryHTML: String?
    public var contentHTML: String?
    /// The item's image enclosures (`ParsedItem.imageEnclosures`), shown
    /// after its content. Use `imageEnclosures`.
    public var imageEnclosureStrings: [String] = []
    public var fetchedAt: Date

    // Offline cache bookkeeping, maintained by `OfflineCacher`.

    /// When the article's page and images were saved, or nil if they
    /// haven't been (yet).
    public var offlineCachedAt: Date?
    /// Failed attempts to cache; gives up after a few.
    public var offlineAttempts: Int = 0
    public var offlineError: String?
    /// File name of the saved page in `OfflineCache`, for full-page articles.
    public var offlinePageFile: String?
    /// File names in `OfflineCache` of the images and stylesheets this
    /// article uses. Files can be shared between articles.
    public var offlineResources: [String] = []
    public var offlineBytes: Int = 0
    /// Images a site script found on the page that the feed leaves out (e.g.
    /// SMBC's bonus panel), as JSON `[ImageReference]`. Use `extraImages`.
    public var extraImagesData: Data?
    /// Whether the site script hides those images behind a button. True by
    /// default because, before site scripts, only SMBC's (hidden) bonus
    /// panel was ever stored.
    public var extraImagesHidden: Bool = true

    /// Images to show after the feed's content, with their hover text.
    public var extraImages: [ImageReference] {
        get { extraImagesData.flatMap { try? JSONDecoder().decode([ImageReference].self, from: $0) } ?? [] }
        set { extraImagesData = newValue.isEmpty ? nil : try? JSONEncoder().encode(newValue) }
    }

    public init(
        key: String,
        subscriptionID: UUID,
        guid: String?,
        title: String,
        link: URL?,
        author: String? = nil,
        publishedAt: Date,
        summaryHTML: String? = nil,
        contentHTML: String? = nil,
        imageEnclosures: [URL] = [],
        fetchedAt: Date = .now
    ) {
        self.key = key
        self.subscriptionID = subscriptionID
        self.guid = guid
        self.title = title
        self.linkString = link?.absoluteString
        self.author = author
        self.publishedAt = publishedAt
        self.summaryHTML = summaryHTML
        self.contentHTML = contentHTML
        self.imageEnclosureStrings = imageEnclosures.map(\.absoluteString)
        self.fetchedAt = fetchedAt
    }

    public var link: URL? { linkString.flatMap(URL.init(string:)) }

    public var imageEnclosures: [URL] {
        get { imageEnclosureStrings.compactMap(URL.init(string:)) }
        set { imageEnclosureStrings = newValue.map(\.absoluteString) }
    }
}

/// Per-device bookkeeping for fetching one subscription.
@Model
public final class FeedFetchState {
    @Attribute(.unique) public var subscriptionID: UUID
    public var etag: String?
    public var lastModified: String?
    /// Hash of the last response body, for servers that ignore conditional GET
    /// (all the FeedBurner feeds do).
    public var contentHash: String?
    public var lastAttemptAt: Date?
    public var lastSuccessAt: Date?
    public var lastError: String?
    public var consecutiveFailures: Int = 0
    /// Date of the newest item seen, to spot dormant feeds.
    public var latestItemAt: Date?
    /// How to cache this feed's articles when its subscription is on
    /// `automatic`, from `CacheModeDetector` at the last update.
    public var detectedCacheModeRaw: String?

    public var detectedCacheMode: CacheMode? { detectedCacheModeRaw.flatMap(CacheMode.init(rawValue:)) }

    public init(subscriptionID: UUID) {
        self.subscriptionID = subscriptionID
    }
}
