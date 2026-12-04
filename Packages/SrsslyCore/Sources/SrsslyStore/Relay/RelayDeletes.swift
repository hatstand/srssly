import Foundation
import SwiftData

extension RelaySync {
    /// Deletes a subscription here and, from the next sync, on every device.
    public func deleteSubscription(id: UUID) async throws {
        let context = newContext()
        try context.fetch(FetchDescriptor<Subscription>(predicate: #Predicate { $0.id == id })).forEach(context.delete)
        try context.save()
        state.deletions.insert(id.uuidString.lowercased())
        try state.save(to: stateURL)
        await sync()
    }

    /// Writes a tombstone for each deleted record. One that someone changed
    /// since is deleted anyway, at the version the relay reports.
    func pushDeletions() async throws {
        guard let sealer else { return }
        var expected: [String: UInt64] = [:]
        for _ in 0..<3 {
            let names = state.deletions.prefix(RelayClient.maxWrites)
            if names.isEmpty { return }
            let ids = Dictionary(names.map { (sealer.recordID(name: $0), $0) }) { first, _ in first }
            let results = try await client.writeRecords(ids.map {
                RelayWrite(id: $0.key, expectedVersion: expected[$0.value] ?? 0, body: Data())
            })
            for result in results {
                switch result {
                case .ok(let id, _):
                    if let name = ids[id] { state.deletions.remove(name) }
                case .conflict(let change):
                    guard let name = ids[change.id] else { continue }
                    if change.body.isEmpty { state.deletions.remove(name) } else { expected[name] = change.version }
                }
            }
            try state.save(to: stateURL)
        }
    }

    /// Deletes the local models that fetched tombstones refer to. Only IDs
    /// come with a tombstone, so this matches them against local names.
    func applyTombstones(_ tombstones: [RelayChange], in context: ModelContext) throws {
        let ids = Set(tombstones.map(\.id))
        guard !ids.isEmpty, let sealer else { return }
        for model in try allModels(in: context) where ids.contains(sealer.recordID(name: model.relayRecord.name)) {
            context.delete(model)
        }
    }
}
