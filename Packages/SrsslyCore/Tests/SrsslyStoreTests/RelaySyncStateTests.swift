import Foundation
import Testing
@testable import SrsslyStore

struct RelaySyncStateTests {
    @Test func aNewSubscriptionIsDirtyUntilSynced() {
        let sub = Subscription(feedURL: URL(string: "https://a.test/feed")!, title: "A")
        sub.addedAt = Date(timeIntervalSince1970: 1_700_000_000.123_456)
        #expect(sub.relayIsDirty)
        sub.markRelaySynced(sub.relayRecord, version: 7)
        #expect(sub.relayVersion == 7)
        // Sub-millisecond precision the JSON drops isn't a change.
        #expect(!sub.relayIsDirty)
        #expect(sub.relayBaseRecord?.content == sub.relayRecord.content)
    }

    @Test func editsAndOnlyEditsMakeItDirty() {
        let state = ArticleState(articleKey: "s:a")
        state.markRelaySynced(state.relayRecord, version: 1)
        state.updatedAt = .now.addingTimeInterval(60)
        #expect(!state.relayIsDirty)
        state.isStarred = true
        #expect(state.relayIsDirty)
    }

    @Test func stateRoundTripsThroughItsFile() throws {
        let url = FileManager.default.temporaryDirectory.appending(path: "\(UUID())/RelaySyncState.json")
        #expect(RelaySyncState.load(from: url) == RelaySyncState())
        let state = RelaySyncState(
            cursor: "AQ", keyring: Data([1, 2]),
            setAside: [RelayChange(id: Data(repeating: 3, count: 32), version: 4, body: Data([5]))]
        )
        try state.save(to: url)
        #expect(RelaySyncState.load(from: url) == state)
    }
}
