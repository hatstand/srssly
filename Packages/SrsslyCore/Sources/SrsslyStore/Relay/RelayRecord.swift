import Foundation
import SrsslyCore

/// The plaintext of one sync record: a subscription or an article's state,
/// as the JSON in docs/sync-protocol.md ("Record content"). SrsslyKeys seals
/// it before it leaves the device.
public struct RelayRecord: Equatable, Sendable {
    public enum Content: Equatable, Sendable {
        case subscription(UUID, SubscriptionFields)
        case articleState(key: String, ArticleStateFields)
    }

    public var content: Content
    /// When this was last changed on any device; breaks merge ties.
    public var modifiedAt: Date

    /// Dates are kept to the millisecond, as the JSON carries them.
    public init(_ content: Content, modifiedAt: Date) {
        var content = content
        if case .subscription(let id, var fields) = content {
            fields.addedAt = fields.addedAt.relayRounded
            content = .subscription(id, fields)
        }
        self.content = content
        self.modifiedAt = modifiedAt.relayRounded
    }

    /// The name SrsslyKeys derives the record ID from: a subscription's UUID
    /// in lower case, or an article state's `ArticleKey`.
    public var name: String {
        switch content {
        case .subscription(let id, _): id.uuidString.lowercased()
        case .articleState(let key, _): key
        }
    }

    public func encoded() throws -> Data {
        var wire = Wire(type: "", modifiedAtMs: Self.milliseconds(modifiedAt))
        switch content {
        case .subscription(let id, let f):
            wire.type = "subscription"
            wire.id = id.uuidString.lowercased()
            (wire.feedURL, wire.siteURL, wire.title, wire.folder) = (f.feedURL, f.siteURL, f.title, f.folder)
            (wire.sortKey, wire.cacheMode, wire.addedAtMs) = (f.sortKey, f.cacheMode, Self.milliseconds(f.addedAt))
        case .articleState(let key, let f):
            wire.type = "articleState"
            (wire.key, wire.isRead, wire.isStarred) = (key, f.isRead, f.isStarred)
        }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return try encoder.encode(wire)
    }

    public init(decoding data: Data) throws {
        let w = try JSONDecoder().decode(Wire.self, from: data)
        let modifiedAt = Date(timeIntervalSince1970: Double(w.modifiedAtMs) / 1000)
        switch w.type {
        case "subscription":
            guard let id = w.id.flatMap(UUID.init(uuidString:)), let feedURL = w.feedURL else {
                throw RelayRecordError.missingField
            }
            let fields = SubscriptionFields(
                feedURL: feedURL, siteURL: w.siteURL, title: w.title ?? "", folder: w.folder,
                sortKey: w.sortKey ?? SortKey.middle, cacheMode: w.cacheMode ?? CacheMode.automatic.rawValue,
                addedAt: Date(timeIntervalSince1970: Double(w.addedAtMs ?? 0) / 1000)
            )
            self.init(.subscription(id, fields), modifiedAt: modifiedAt)
        case "articleState":
            guard let key = w.key else { throw RelayRecordError.missingField }
            let fields = ArticleStateFields(isRead: w.isRead ?? false, isStarred: w.isStarred ?? false)
            self.init(.articleState(key: key, fields), modifiedAt: modifiedAt)
        default:
            throw RelayRecordError.unknownType(w.type)
        }
    }

    static func milliseconds(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }

    /// One flat object; optional fields are left out when nil. Times are
    /// Unix milliseconds, which their names say.
    private struct Wire: Codable {
        var type: String
        var id, key, feedURL, siteURL, title, folder, sortKey, cacheMode: String?
        var addedAtMs: Int64?
        var isRead, isStarred: Bool?
        var modifiedAtMs: Int64
    }
}

public enum RelayRecordError: Error, Equatable {
    case missingField
    /// A record type from a newer app: left alone.
    case unknownType(String)
}

extension Date {
    /// This date to the millisecond, as relay records carry it.
    var relayRounded: Date {
        Date(timeIntervalSince1970: Double(RelayRecord.milliseconds(self)) / 1000)
    }
}
