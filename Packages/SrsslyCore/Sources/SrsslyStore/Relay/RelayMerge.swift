import Foundation
import SrsslyCore

// Merging a record from the relay into a local model: a field-level
// three-way merge against the model's base. Local
// edits that survive leave the model dirty, so they're sent next.

extension RelayRecord {
    /// Whether this record wins a same-field conflict with a local copy
    /// last changed at `local`: the later change wins, and the relay's copy
    /// wins exact ties so devices converge.
    func winsTies(over local: Date) -> Bool { modifiedAt >= local }
}

extension Subscription {
    var syncedFields: SubscriptionFields {
        get { SubscriptionFields(self) }
        set {
            feedURLString = newValue.feedURL
            if let url = URL(string: newValue.feedURL) { canonicalKey = FeedURL.canonicalKey(for: url) }
            siteURLString = newValue.siteURL
            title = newValue.title
            folder = newValue.folder
            sortKey = newValue.sortKey
            cacheModeRaw = newValue.cacheMode
            addedAt = newValue.addedAt
        }
    }

    func mergeRelay(_ remote: RelayRecord, version: UInt64) {
        guard case .subscription(_, let theirs) = remote.content,
              case .subscription(_, let ours) = relayRecord.content else { return }
        var base: SubscriptionFields?
        if case .subscription(_, let fields) = relayBaseRecord?.content { base = fields }
        syncedFields = relayIsDirty
            ? SubscriptionFields.merge(base: base, local: ours, remote: theirs,
                                       localWinsTies: !remote.winsTies(over: modifiedAt))
            : theirs
        modifiedAt = max(modifiedAt, remote.modifiedAt)
        markRelaySynced(remote, version: version)
    }
}

extension ArticleState {
    func mergeRelay(_ remote: RelayRecord, version: UInt64) {
        guard case .articleState(_, let theirs) = remote.content else { return }
        var base: ArticleStateFields?
        if case .articleState(_, let fields) = relayBaseRecord?.content { base = fields }
        let merged = relayIsDirty
            ? ArticleStateFields.merge(base: base, local: ArticleStateFields(self), remote: theirs,
                                       localWinsTies: !remote.winsTies(over: updatedAt))
            : theirs
        (isRead, isStarred) = (merged.isRead, merged.isStarred)
        updatedAt = max(updatedAt, remote.modifiedAt)
        markRelaySynced(remote, version: version)
    }
}
