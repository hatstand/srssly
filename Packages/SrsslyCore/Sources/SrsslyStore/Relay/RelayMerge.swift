import Foundation

// Merging a record from the relay into a local model: a field-level
// three-way merge against the model's base, as CloudKit sync does. Local
// edits that survive leave the model dirty, so they're sent next.

extension Subscription {
    func mergeRelay(_ remote: RelayRecord, version: UInt64) {
        guard case .subscription(_, let theirs) = remote.content,
              case .subscription(_, let ours) = relayRecord.content else { return }
        var base: SubscriptionFields?
        if case .subscription(_, let fields) = relayBaseRecord?.content { base = fields }
        syncedFields = relayIsDirty
            ? SubscriptionFields.merge(base: base, local: ours, remote: theirs,
                                       localWinsTies: !CloudMerge.remoteWins(local: modifiedAt, remote: remote.modifiedAt))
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
                                       localWinsTies: !CloudMerge.remoteWins(local: updatedAt, remote: remote.modifiedAt))
            : theirs
        (isRead, isStarred) = (merged.isRead, merged.isStarred)
        updatedAt = max(updatedAt, remote.modifiedAt)
        markRelaySynced(remote, version: version)
    }
}
