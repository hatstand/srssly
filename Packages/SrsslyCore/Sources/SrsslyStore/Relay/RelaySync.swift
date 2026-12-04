import Foundation
import OSLog
import SwiftData

/// Seals and opens records with the account's record keys. The app's
/// implementation wraps SrsslyKeys' `RecordKeys`.
public protocol RecordSealer: Sendable {
    /// The record's ID and sealed body.
    func recordID(name: String) -> Data
    func seal(name: String, content: Data) throws -> (id: Data, body: Data)
    func open(id: Data, body: Data) throws -> Data
}

/// Opens record keys from the keyring record (SrsslyKeys' `Session.openRecordKeys`).
public protocol RelayKeys: Sendable {
    func openKeyring(_ body: Data) throws -> any RecordSealer
}

/// How the latest sync went, for showing in Settings.
public enum RelaySyncStatus: Sendable, Equatable {
    case syncing
    case synced(Date)
    case failed(String)
}

/// Syncs subscriptions and article states through the relay
/// (docs/sync-protocol.md): merges happen here, the relay only sees sealed
/// records.
public actor RelaySync {
    let container: ModelContainer
    let client: RelayClient
    private let keys: any RelayKeys
    let stateURL: URL
    var state: RelaySyncState
    var sealer: (any RecordSealer)?
    let log = Logger(subsystem: "com.purplehatstands.srssly", category: "relay-sync")
    /// The author of this actor's saves, so they aren't sent back.
    static let author = "RelaySync"
    private var running = false
    private var runAgain = false
    private var saveScheduled = false
    private var onStatus: (@Sendable (RelaySyncStatus) -> Void)?
    private nonisolated(unsafe) var saveObserver: (any NSObjectProtocol)?

    public init(container: ModelContainer, client: RelayClient, keys: any RelayKeys, stateDirectory: URL) {
        self.container = container
        self.client = client
        self.keys = keys
        stateURL = stateDirectory.appending(path: "RelaySyncState.json")
        state = RelaySyncState.load(from: stateURL)
        sealer = state.keyring.flatMap { try? keys.openKeyring($0) }
    }

    deinit {
        if let saveObserver { NotificationCenter.default.removeObserver(saveObserver) }
    }

    /// Syncs now, and soon after any local save from then on.
    public func start() async {
        if saveObserver == nil {
            let author = Self.author
            saveObserver = NotificationCenter.default.addObserver(
                forName: ModelContext.didSave, object: nil, queue: nil
            ) { [weak self] note in
                guard (note.object as? ModelContext)?.author != author, let self else { return }
                Task { await self.localSave() }
            }
        }
        await sync()
    }

    /// Calls `handler` as each sync starts and ends.
    public func observeStatus(_ handler: @escaping @Sendable (RelaySyncStatus) -> Void) {
        onStatus = handler
    }

    /// Fetches, then sends. Calls made while one runs fold into one more run.
    public func sync() async {
        if running {
            runAgain = true
            return
        }
        running = true
        defer { running = false }
        onStatus?(.syncing)
        var failure: (any Error)?
        repeat {
            runAgain = false
            failure = nil
            do {
                try await pull()
                try await pushDeletions()
                try await push()
            } catch {
                log.error("Relay sync failed: \(error, privacy: .public)")
                failure = error
            }
        } while runAgain
        if let failure {
            onStatus?(.failed(Self.describe(failure)))
        } else {
            onStatus?(.synced(.now))
        }
    }

    static func describe(_ error: any Error) -> String {
        guard let error = error as? RelayError else { return error.localizedDescription }
        return error.message.isEmpty ? "The sync server answered \(error.code)." : "The sync server said: \(error.message)"
    }

    /// Waits a moment, so a burst of saves (e.g. marking a list read) goes
    /// in one request.
    private func localSave() async {
        guard !saveScheduled else { return }
        saveScheduled = true
        try? await Task.sleep(for: .seconds(2))
        saveScheduled = false
        await sync()
    }

    /// Opens record keys from a keyring body and keeps it for later launches.
    public func useKeyring(_ body: Data) throws {
        sealer = try keys.openKeyring(body)
        state.keyring = body
        try state.save(to: stateURL)
    }

    /// A fresh context for each step, so it never holds values another
    /// context has since changed.
    func newContext() -> ModelContext {
        let context = ModelContext(container)
        context.author = Self.author
        context.autosaveEnabled = false
        return context
    }

    /// Sends every model with changes the relay hasn't seen, merging any
    /// that someone else changed first and sending the merge again.
    func push() async throws {
        guard let sealer else { return }
        for _ in 0..<3 {
            let dirty = try allModels(in: newContext()).filter { $0.relayIsDirty }.map { ($0.relayRecord, $0.relayVersion) }
            if dirty.isEmpty { return }
            for start in stride(from: 0, to: dirty.count, by: RelayClient.maxWrites) {
                var sent: [Data: RelayRecord] = [:]
                let writes = dirty[start..<min(start + RelayClient.maxWrites, dirty.count)].compactMap { record, version in
                    do {
                        let sealed = try sealer.seal(name: record.name, content: record.encoded())
                        sent[sealed.id] = record
                        return RelayWrite(id: sealed.id, expectedVersion: UInt64(version), body: sealed.body)
                    } catch {
                        log.error("Sealing \(record.name, privacy: .private) failed: \(error, privacy: .public)")
                        return nil
                    }
                }
                let results = try await client.writeRecords(writes)
                let context = newContext()
                for result in results {
                    switch result {
                    case .ok(let id, let version):
                        guard let record = sent[id] else { continue }
                        try model(named: record.name, in: context)?.markRelaySynced(record, version: version)
                    case .conflict(let change):
                        guard let record = sent[change.id], let local = try model(named: record.name, in: context) else { continue }
                        // Deleted elsewhere: the delete wins.
                        if change.body.isEmpty {
                            context.delete(local)
                            continue
                        }
                        let remote = try RelayRecord(decoding: sealer.open(id: change.id, body: change.body))
                        local.mergeRelay(remote, version: change.version)
                    }
                }
                try context.save()
            }
        }
    }

    func allModels(in context: ModelContext) throws -> [any RelaySynced] {
        try context.fetch(FetchDescriptor<Subscription>()) + context.fetch(FetchDescriptor<ArticleState>())
    }

    /// The model a record name refers to: a subscription's UUID, or an
    /// article state's key.
    func model(named name: String, in context: ModelContext) throws -> (any RelaySynced)? {
        if let id = UUID(uuidString: name) {
            return try context.fetch(FetchDescriptor<Subscription>(predicate: #Predicate { $0.id == id })).first
        }
        return try context.fetch(FetchDescriptor<ArticleState>(predicate: #Predicate { $0.articleKey == name })).first
    }
}
