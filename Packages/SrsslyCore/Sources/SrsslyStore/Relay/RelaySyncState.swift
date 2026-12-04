import Foundation
import SwiftData

/// A model whose record syncs through the relay.
protocol RelaySynced: PersistentModel {
    var relayVersion: Int64 { get set }
    var relayBase: Data? { get set }
    var relayRecord: RelayRecord { get }
    /// Merges the relay's copy, at `version`, into this model.
    func mergeRelay(_ remote: RelayRecord, version: UInt64)
}

extension RelaySynced {
    /// The record as last seen on the relay, if it has been.
    var relayBaseRecord: RelayRecord? {
        relayBase.flatMap { try? RelayRecord(decoding: $0) }
    }

    /// True when this has changes the relay hasn't seen, including never
    /// having been sent.
    var relayIsDirty: Bool {
        relayBase == nil || relayBase != (try? relayRecord.baseData)
    }

    /// The relay now holds `record` at `version` (after a write or a fetch).
    func markRelaySynced(_ record: RelayRecord, version: UInt64) {
        relayVersion = Int64(version)
        relayBase = try? record.baseData
    }
}

extension Subscription: RelaySynced {
    var relayRecord: RelayRecord {
        RelayRecord(.subscription(id, SubscriptionFields(self)), modifiedAt: modifiedAt)
    }
}

extension ArticleState: RelaySynced {
    var relayRecord: RelayRecord {
        RelayRecord(.articleState(key: articleKey, ArticleStateFields(self)), modifiedAt: updatedAt)
    }
}

extension RelayRecord {
    /// The encoded content without `modifiedAt`, which merges move on
    /// their own: equal for equal synced values.
    var baseData: Data {
        get throws { try RelayRecord(content, modifiedAt: Date(timeIntervalSince1970: 0)).encoded() }
    }
}

/// What the relay sync keeps between launches, apart from the per-record
/// versions and bases on the models: one JSON file on this device.
struct RelaySyncState: Codable, Equatable {
    /// Where the next `/changes` fetch starts; nil fetches everything.
    var cursor: String?
    /// The keyring record's body, sealed, to open record keys at launch.
    var keyring: Data?
    /// Records that couldn't be opened yet (e.g. fetched before the keyring
    /// that opens them), retried when the keyring changes.
    var setAside: [RelayChange] = []
    /// Names of records deleted here that the relay hasn't heard about yet.
    var deletions: Set<String> = []

    static func load(from url: URL) -> RelaySyncState {
        (try? JSONDecoder().decode(Self.self, from: Data(contentsOf: url))) ?? RelaySyncState()
    }

    func save(to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONEncoder().encode(self).write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }
}

/// One record as the relay serves it; an empty body is a tombstone.
public struct RelayChange: Codable, Equatable, Sendable {
    public var id: Data
    public var version: UInt64
    public var body: Data
}
