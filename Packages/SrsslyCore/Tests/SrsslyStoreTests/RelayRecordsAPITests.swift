import Foundation
import Testing
@testable import SrsslyStore

struct RelayRecordsAPITests {
    @Test func writesSucceedOrConflictOnTheirOwn() async throws {
        let relay = FakeRelay()
        let (a, b) = (Data(repeating: 1, count: 32), Data(repeating: 2, count: 32))
        relay.put(id: b, body: Data([9]))
        let results = try await relay.client.writeRecords([
            RelayWrite(id: a, expectedVersion: 0, body: Data([1, 2, 3])),
            RelayWrite(id: b, expectedVersion: 0, body: Data([4])),
        ])
        #expect(results == [
            .ok(id: a, version: 2),
            .conflict(RelayChange(id: b, version: 1, body: Data([9]))),
        ])
        #expect(relay.records[a]?.body == Data([1, 2, 3]))
    }

    @Test func base64URLIsUnpadded() {
        let data = Data([0xfb, 0xff, 0xfe, 0x01])
        #expect(data.base64URL == "-__-AQ")
        #expect(Data(base64URL: "-__-AQ") == data)
        #expect(Data(base64URL: "not base64!") == nil)
    }
}

struct RelayChangesAPITests {
    @Test func pagesThroughTheFeed() async throws {
        let relay = FakeRelay()
        for i in 1...3 { relay.put(id: Data(repeating: UInt8(i), count: 32), body: Data([UInt8(i)])) }
        let first = try await relay.client.changes(after: nil, limit: 2)
        #expect(first.changes.map(\.version) == [1, 2] && first.more)
        let rest = try await relay.client.changes(after: first.cursor, limit: 2)
        #expect(rest.changes == [RelayChange(id: Data(repeating: 3, count: 32), version: 3, body: Data([3]))])
        #expect(!rest.more && rest.cursor == "3")
    }

    @Test func tombstonesHaveEmptyBodies() async throws {
        let relay = FakeRelay()
        relay.put(id: Data(repeating: 1, count: 32), body: Data())
        #expect(try await relay.client.changes(after: nil).changes.isEmpty)
        #expect(try await relay.client.changes(after: "0").changes.first?.body == Data())
    }

    @Test func anUnusableCursorNeedsAReset() async throws {
        let relay = FakeRelay()
        relay.floor = 5
        await #expect(throws: RelayError(status: 410, code: "reset_required", message: "")) {
            try await relay.client.changes(after: "1")
        }
    }
}
