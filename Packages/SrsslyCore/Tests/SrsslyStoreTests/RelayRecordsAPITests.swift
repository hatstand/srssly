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
