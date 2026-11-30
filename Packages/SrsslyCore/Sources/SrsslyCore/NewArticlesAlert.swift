import Foundation

/// The text of the optional alert shown when a background refresh finds
/// new articles. One alert sums up the whole refresh, however many feeds
/// it touched. Strings are in this package's Localizable.xcstrings.
public struct NewArticlesAlert: Equatable, Sendable {
    public var title: String
    public var body: String

    /// How many feeds the body names before "and N more".
    static let namedFeeds = 3

    /// `feeds` pairs each feed's title with its number of new articles.
    /// Nil when nothing is new. Feeds with the most new articles are named
    /// first. `locale` only sets how the list of feeds is joined.
    public init?(feeds: [(title: String, count: Int)], locale: Locale = .autoupdatingCurrent) {
        let feeds = feeds.filter { $0.count > 0 }.sorted {
            $0.count != $1.count ? $0.count > $1.count : $0.title < $1.title
        }
        guard !feeds.isEmpty else { return nil }
        let total = feeds.reduce(0) { $0 + $1.count }
        title = String(localized: "\(total) new articles", bundle: .module,
                       comment: "Alert title after a background refresh")

        let names = feeds.map {
            $0.title.isEmpty ? String(localized: "Untitled feed", bundle: .module, comment: "Stands in for a feed with no title") : $0.title
        }
        // "A, B and 2 more" rather than "A, B, C and 1 more".
        var parts = names.count <= Self.namedFeeds ? names : Array(names.prefix(Self.namedFeeds - 1))
        let rest = names.count - parts.count
        if rest > 0 {
            parts.append(String(localized: "\(rest) more", bundle: .module,
                                comment: "Last item in the list of feeds, counting the feeds not named"))
        }
        let list = parts.formatted(.list(type: .and).locale(locale))
        body = String(localized: "From \(list)", bundle: .module,
                      comment: "Alert body; the argument is a list of feed names, like “xkcd, SMBC and 2 more”")
    }
}
