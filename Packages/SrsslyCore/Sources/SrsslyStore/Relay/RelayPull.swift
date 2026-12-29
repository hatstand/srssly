import Foundation
import SwiftData

extension RelaySync {
    /// The keyring record's ID: 32 zero bytes.
    static let keyringID = Data(count: 32)

    /// Fetches what other devices wrote since the cursor and merges it in.
    /// When the relay can't use the cursor, fetches everything again: the
    /// merge against each model's base keeps local edits.
    func pull() async throws {
        while true {
            let page: RelayChangesPage
            do {
                page = try await client.changes(after: state.cursor)
            } catch let error as RelayError where error.code == "reset_required" {
                log.notice("Relay asked for a full fetch")
                state.cursor = nil
                continue
            }
            try apply(page.changes, restarted: state.cursor == nil)
            state.cursor = page.cursor
            try state.save(to: stateURL)
            if !page.more { return }
        }
    }

    /// Merges a page of changes. In a fetch from no cursor, which may follow
    /// a relay restored from a backup, versions can go backwards, so only an
    /// exact match counts as already seen.
    func apply(_ changes: [RelayChange], restarted: Bool = false) throws {
        var changes = changes
        // Records later in the page may need a new keyring, and those set
        // aside earlier may open with it.
        if let keyring = changes.last(where: { $0.id == Self.keyringID }) {
            do {
                try useKeyring(keyring.body)
                changes = state.setAside + changes
                state.setAside = []
            } catch {
                log.error("Opening the keyring failed: \(error, privacy: .public)")
            }
        }
        let context = newContext()
        try applyTombstones(changes.filter { $0.body.isEmpty }, in: context)
        for change in changes where change.id != Self.keyringID && !change.body.isEmpty {
            guard let sealer, let content = try? sealer.open(id: change.id, body: change.body) else {
                state.setAside.removeAll { $0.id == change.id }
                state.setAside.append(change)
                continue
            }
            let remote: RelayRecord
            do {
                remote = try RelayRecord(decoding: content)
            } catch {
                log.error("Skipping a record this app can't read: \(error, privacy: .public)")
                continue
            }
            // Deleted here; the tombstone is on its way.
            if state.deletions.contains(remote.name) { continue }
            if let local = try model(named: remote.name, in: context) {
                // Our own write, or older than what we have.
                let seen = UInt64(local.relayVersion)
                if seen == change.version || (!restarted && seen > change.version) { continue }
                let oldURL = (local as? Subscription)?.feedURLString
                local.mergeRelay(remote, version: change.version)
                if let sub = local as? Subscription, sub.feedURLString != oldURL {
                    try forgetLastFetch(of: sub.id, in: context)
                }
            } else {
                insert(remote, version: change.version, into: context)
            }
        }
        try context.save()
    }

    /// After another device changed a feed's URL: the old URL's validators
    /// could have the new one answer 304, and the feed is due now.
    private func forgetLastFetch(of id: UUID, in context: ModelContext) throws {
        let states = try context.fetch(FetchDescriptor<FeedFetchState>(predicate: #Predicate { $0.subscriptionID == id }))
        for state in states {
            (state.etag, state.lastModified, state.contentHash) = (nil, nil, nil)
            (state.lastAttemptAt, state.lastError, state.consecutiveFailures) = (nil, nil, 0)
        }
    }

    private func insert(_ record: RelayRecord, version: UInt64, into context: ModelContext) {
        switch record.content {
        case .subscription(let id, let fields):
            guard let url = URL(string: fields.feedURL) else { return }
            let sub = Subscription(feedURL: url, title: fields.title)
            sub.id = id
            sub.syncedFields = fields
            sub.modifiedAt = record.modifiedAt
            sub.markRelaySynced(record, version: version)
            context.insert(sub)
        case .articleState(let key, let fields):
            let state = ArticleState(articleKey: key, isRead: fields.isRead, isStarred: fields.isStarred)
            state.updatedAt = record.modifiedAt
            state.markRelaySynced(record, version: version)
            context.insert(state)
        }
    }
}
