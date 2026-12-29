import Foundation
import SwiftData
import Testing
@testable import SrsslyStore

struct RelaySyncPullTests {
    let relay = FakeRelay()
    let container = try! SrsslyStore.makeContainer(inMemory: true)
    let directory = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    let subID = UUID()

    func makeSync() -> RelaySync {
        RelaySync(container: container, client: relay.client, keys: FakeKeys(), stateDirectory: directory)
    }

    /// A record as another device would write it, sealed under `keyring`.
    func putRemote(_ record: RelayRecord, keyring: UInt8 = 1) throws {
        relay.put(id: FakeSealer.id(record.name), body: Data([keyring]) + (try record.encoded()))
    }

    func subscription(title: String, folder: String? = nil, url: String = "https://a.test/feed") -> RelayRecord {
        RelayRecord(.subscription(subID, SubscriptionFields(
            feedURL: url, siteURL: nil, title: title, folder: folder,
            sortKey: "n", cacheMode: "automatic", addedAt: Date(timeIntervalSince1970: 1)
        )), modifiedAt: .now)
    }

    func localSubscriptions() throws -> [Subscription] {
        try ModelContext(container).fetch(FetchDescriptor<Subscription>())
    }

    @Test func fetchesOtherDevicesRecordsOnce() async throws {
        relay.put(id: RelaySync.keyringID, body: Data([1]))
        try putRemote(subscription(title: "A"))
        try putRemote(RelayRecord(.articleState(key: "\(subID):x", ArticleStateFields(isRead: true, isStarred: true)), modifiedAt: .now))

        let sync = makeSync()
        try await sync.pull()
        let sub = try #require(try localSubscriptions().first)
        #expect(sub.id == subID && sub.title == "A" && sub.relayVersion == 2 && !sub.relayIsDirty)
        let state = try #require(try ModelContext(container).fetch(FetchDescriptor<ArticleState>()).first)
        #expect(state.isRead && state.isStarred)
        #expect(await sync.state.cursor == "3")
        // Nothing to send: it all came from the relay.
        try await sync.push()
        #expect(!relay.requests.contains("POST /v1/records"))
    }

    @Test func recordsFetchedBeforeTheirKeyringWaitForIt() async throws {
        try putRemote(subscription(title: "A"), keyring: 2)
        let sync = makeSync()
        try await sync.pull()
        #expect(try localSubscriptions().isEmpty)
        #expect(await sync.state.setAside.count == 1)

        relay.put(id: RelaySync.keyringID, body: Data([2]))
        try await sync.pull()
        #expect(try localSubscriptions().first?.title == "A")
        #expect(await sync.state.setAside.isEmpty)
    }

    @Test func aURLChangedElsewhereIsFetchedAfresh() async throws {
        relay.put(id: RelaySync.keyringID, body: Data([1]))
        try putRemote(subscription(title: "A"))
        let sync = makeSync()
        try await sync.pull()

        let setup = ModelContext(container)
        let fetched = FeedFetchState(subscriptionID: subID)
        (fetched.etag, fetched.lastModified, fetched.contentHash, fetched.lastAttemptAt) = ("e", "m", "h", .now)
        setup.insert(fetched)
        try setup.save()
        func state() throws -> FeedFetchState {
            try #require(try ModelContext(container).fetch(FetchDescriptor<FeedFetchState>()).first)
        }

        // A new title leaves what's known of the feed alone.
        try putRemote(subscription(title: "B"))
        try await sync.pull()
        #expect(try state().etag == "e")

        try putRemote(subscription(title: "B", url: "https://b.test/feed"))
        try await sync.pull()
        #expect(try localSubscriptions().first?.feedURLString == "https://b.test/feed")
        let reset = try state()
        #expect(reset.etag == nil && reset.lastModified == nil && reset.contentHash == nil && reset.lastAttemptAt == nil)
    }

    @Test func aResetFetchesEverythingAndKeepsLocalEdits() async throws {
        relay.put(id: RelaySync.keyringID, body: Data([1]))
        try putRemote(subscription(title: "A"))
        let sync = makeSync()
        try await sync.pull()

        let edit = ModelContext(container)
        try edit.fetch(FetchDescriptor<Subscription>()).first!.folder = "News"
        try edit.save()
        try putRemote(subscription(title: "Renamed"))
        relay.floor = 100

        try await sync.pull()
        let sub = try #require(try localSubscriptions().first)
        #expect(sub.title == "Renamed" && sub.folder == "News" && sub.relayIsDirty)
        #expect(await sync.state.cursor == "3")
    }
}
