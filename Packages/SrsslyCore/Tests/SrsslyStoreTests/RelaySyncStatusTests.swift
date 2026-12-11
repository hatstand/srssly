import Foundation
import Testing
@testable import SrsslyStore

struct RelaySyncStatusTests {
    let relay = FakeRelay()
    let directory = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)

    /// Runs one sync and returns every status it reported.
    func statuses() async throws -> [RelaySyncStatus] {
        let sync = RelaySync(
            container: try SrsslyStore.makeContainer(inMemory: true), client: relay.client,
            keys: FakeKeys(), stateDirectory: directory)
        let seen = Seen()
        await sync.observeStatus { seen.append($0) }
        await sync.sync()
        return seen.all
    }

    @Test func reportsSyncingThenSynced() async throws {
        let seen = try await statuses()
        #expect(seen.count == 2)
        #expect(seen.first == .syncing)
        guard case .synced = seen.last else {
            Issue.record("expected synced, got \(String(describing: seen.last))")
            return
        }
    }

    @Test func reportsWhyItFailed() async throws {
        relay.unavailable = true
        #expect(try await statuses() == [.syncing, .failed("The sync server answered http_503.")])
    }

    final class Seen: @unchecked Sendable {
        private let lock = NSLock()
        private var statuses: [RelaySyncStatus] = []
        var all: [RelaySyncStatus] { lock.withLock { statuses } }
        func append(_ status: RelaySyncStatus) { lock.withLock { statuses.append(status) } }
    }
}
