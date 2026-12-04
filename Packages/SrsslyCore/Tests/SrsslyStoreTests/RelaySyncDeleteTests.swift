import Foundation
import SwiftData
import Testing
@testable import SrsslyStore

struct RelaySyncDeleteTests {
    let relay = FakeRelay()
    let container = try! SrsslyStore.makeContainer(inMemory: true)

    /// A sync whose one subscription is already on the relay.
    func syncedSubscription() async throws -> (RelaySync, Subscription) {
        let sub = Subscription(feedURL: URL(string: "https://a.test/feed")!, title: "A")
        let context = ModelContext(container)
        context.insert(sub)
        try context.save()
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let sync = RelaySync(container: container, client: relay.client, keys: FakeKeys(), stateDirectory: dir)
        try await sync.useKeyring(Data([1]))
        await sync.sync()
        return (sync, sub)
    }

    func localCount() throws -> Int {
        try ModelContext(container).fetchCount(FetchDescriptor<Subscription>())
    }

    @Test func deletingWritesATombstone() async throws {
        let (sync, sub) = try await syncedSubscription()
        try await sync.deleteSubscription(id: sub.id)
        #expect(try localCount() == 0)
        #expect(relay.records[FakeSealer.id(sub.relayRecord.name)]?.body == Data())
        #expect(await sync.state.deletions.isEmpty)
    }

    @Test func aDeleteBeatsAnEditElsewhere() async throws {
        let (sync, sub) = try await syncedSubscription()
        let id = FakeSealer.id(sub.relayRecord.name)
        relay.put(id: id, body: relay.records[id]!.body + Data([0]))
        try await sync.deleteSubscription(id: sub.id)
        #expect(relay.records[id]?.body == Data())
    }

    @Test func fetchedTombstonesDeleteLocally() async throws {
        let (sync, sub) = try await syncedSubscription()
        relay.put(id: FakeSealer.id(sub.relayRecord.name), body: Data())
        await sync.sync()
        #expect(try localCount() == 0)
    }

    @Test func anEditLosesToADeleteElsewhere() async throws {
        let (sync, sub) = try await syncedSubscription()
        relay.put(id: FakeSealer.id(sub.relayRecord.name), body: Data())
        let edit = ModelContext(container)
        try edit.fetch(FetchDescriptor<Subscription>()).first!.title = "B"
        try edit.save()
        try await sync.push()
        #expect(try localCount() == 0)
    }
}
