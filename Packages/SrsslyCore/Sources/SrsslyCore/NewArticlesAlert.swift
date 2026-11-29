/// The text of the optional alert shown when a background refresh finds
/// new articles. One alert sums up the whole refresh, however many feeds
/// it touched.
public struct NewArticlesAlert: Equatable, Sendable {
    public var title: String
    public var body: String

    /// How many feeds the body names before "and N more".
    static let namedFeeds = 3

    /// `feeds` pairs each feed's title with its number of new articles.
    /// Nil when nothing is new. Feeds with the most new articles are named
    /// first.
    public init?(feeds: [(title: String, count: Int)]) {
        let feeds = feeds.filter { $0.count > 0 }.sorted {
            $0.count != $1.count ? $0.count > $1.count : $0.title < $1.title
        }
        guard !feeds.isEmpty else { return nil }
        let total = feeds.reduce(0) { $0 + $1.count }
        title = total == 1 ? "1 new article" : "\(total) new articles"

        let names = feeds.map { $0.title.isEmpty ? "Untitled feed" : $0.title }
        // "A, B and 2 more" rather than "A, B, C and 1 more".
        let shown = names.count <= Self.namedFeeds ? names : Array(names.prefix(Self.namedFeeds - 1))
        let rest = names.count - shown.count
        var parts = shown
        if rest > 0 { parts.append("\(rest) more") }
        body = parts.count == 1
            ? "From \(parts[0])"
            : "From " + parts.dropLast().joined(separator: ", ") + " and " + parts.last!
    }
}
