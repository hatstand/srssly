import Foundation
import SwiftData
import Testing
@testable import SrsslyStore

struct RelaySyncPushTests {
    let relay = FakeRelay()
    let container = try! SrsslyStore.makeContainer(inMemory: true)

    func makeSync() async throws -> RelaySync {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let sync = RelaySync(container: container, client: relay.client, keys: FakeKeys(), stateDirectory: dir)
        try await sync.useKeyring(Data([1]))
        return sync
    }

    @Test func sendsNewModelsOnceAndRecordsTheirVersions() async throws {
        let context = ModelContext(container)
        let sub = Subscription(feedURL: URL(string: "https://a.test/feed")!, title: "A")
        context.insert(sub)
        context.insert(ArticleState(articleKey: "\(sub.id):1", isRead: true))
        try context.save()

        let sync = try await makeSync()
        try await sync.push()
        #expect(relay.records.count == 2)
        let saved = try ModelContext(container).fetch(FetchDescriptor<Subscription>()).first!
        #expect(saved.relayVersion > 0 && !saved.relayIsDirty)

        try await sync.push()
        #expect(relay.requests == ["POST /v1/records"])
    }

    @Test func aConflictMergesBothSidesEdits() async throws {
        let context = ModelContext(container)
        let sub = Subscription(feedURL: URL(string: "https://a.test/feed")!, title: "A")
        context.insert(sub)
        try context.save()
        let sync = try await makeSync()
        try await sync.push()

        // Another device renames it; this one moves it to a folder.
        var theirs = sub.relayRecord
        guard case .subscription(let id, var fields) = theirs.content else { return }
        fields.title = "Renamed"
        theirs = RelayRecord(.subscription(id, fields), modifiedAt: .now)
        relay.put(id: FakeSealer.id(theirs.name), body: Data([1]) + (try theirs.encoded()))
        let edit = ModelContext(container)
        try edit.fetch(FetchDescriptor<Subscription>()).first!.folder = "News"
        try edit.save()

        try await sync.push()
        let stored = try RelayRecord(decoding: Data(relay.records[FakeSealer.id(theirs.name)]!.body.dropFirst()))
        guard case .subscription(_, let merged) = stored.content else { Issue.record(); return }
        #expect(merged.title == "Renamed" && merged.folder == "News")
        let local = try ModelContext(container).fetch(FetchDescriptor<Subscription>()).first!
        #expect(local.title == "Renamed" && local.folder == "News" && !local.relayIsDirty)
    }
}
