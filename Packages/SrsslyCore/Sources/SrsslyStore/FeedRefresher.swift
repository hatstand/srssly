import Foundation
import OSLog
import SrsslyCore
import SwiftData

public struct RefreshSummary: Sendable, Equatable {
    public var attempted = 0
    public var updated = 0
    public var unchanged = 0
    public var failed = 0
    public var newArticles = 0
    /// New articles per subscription ID, leaving out feeds with none.
    public var newArticlesByFeed: [UUID: Int] = [:]

    public init() {}
}

/// How far a refresh has got, for showing while it runs.
public struct RefreshProgress: Sendable, Equatable {
    public struct Failure: Sendable, Equatable {
        public var feed: String
        public var error: String
    }

    /// Feeds this refresh fetches.
    public var total = 0
    /// Feeds fetched so far, failed ones included.
    public var done = 0
    public var newArticles = 0
    /// Names of the feeds being fetched now, oldest first.
    public var fetching: [String] = []
    public var failures: [Failure] = []
    public var isFinished = false

    public init(total: Int = 0) { self.total = total }
}

/// Fetches due feeds in parallel and writes the results to the store.
///
/// Runs on its own model context off the main actor. SwiftData merges the
/// saved changes into the main context, so the UI updates without waiting
/// on this.
public actor FeedRefresher: ModelActor {
    public nonisolated let modelContainer: ModelContainer
    public nonisolated let modelExecutor: any ModelExecutor

    private let fetcher: any FeedFetching
    private let policy: RefreshPolicy
    private let maxConcurrentFetches: Int
    private var inFlight: Task<RefreshSummary, Never>?
    private var progress: RefreshProgress?
    private var observers: [UUID: AsyncStream<RefreshProgress>.Continuation] = [:]
    private let log = Logger(subsystem: "com.purplehatstands.srssly", category: "refresh")

    public init(
        container: ModelContainer,
        fetcher: any FeedFetching = HTTPFeedFetcher(),
        policy: RefreshPolicy = .standard,
        maxConcurrentFetches: Int = 6
    ) {
        modelContainer = container
        modelExecutor = DefaultSerialModelExecutor(modelContext: ModelContext(container))
        self.fetcher = fetcher
        self.policy = policy
        self.maxConcurrentFetches = maxConcurrentFetches
    }

    /// Refreshes every feed that is due, or every feed when `force` is set
    /// (pull to refresh). Concurrent calls share one refresh.
    ///
    /// Cancelling (e.g. when a background task's time runs out) stops
    /// starting new fetches and saves what has arrived so far. Fetches cut
    /// off by the cancellation don't count as failures.
    @discardableResult
    public func refresh(force: Bool = false, now: Date = .now) async -> RefreshSummary {
        let task: Task<RefreshSummary, Never>
        if let inFlight {
            task = inFlight
        } else {
            task = Task { await self.run(force: force, now: now) }
            inFlight = task
        }
        let summary = await withTaskCancellationHandler {
            await task.value
        } onCancel: {
            task.cancel()
        }
        if inFlight == task { inFlight = nil }
        return summary
    }

    /// Progress of each refresh from now on, starting with the one running,
    /// if any. Each refresh ends with an update where `isFinished` is set.
    public func progressUpdates() -> AsyncStream<RefreshProgress> {
        let (stream, continuation) = AsyncStream.makeStream(of: RefreshProgress.self, bufferingPolicy: .bufferingNewest(1))
        let id = UUID()
        observers[id] = continuation
        continuation.onTermination = { _ in Task { await self.removeObserver(id) } }
        if let progress { continuation.yield(progress) }
        return stream
    }

    private func removeObserver(_ id: UUID) { observers[id] = nil }

    private func publish(_ update: (inout RefreshProgress) -> Void) {
        guard var p = progress else { return }
        update(&p)
        progress = p.isFinished ? nil : p
        for observer in observers.values { observer.yield(p) }
    }

    private func run(force: Bool, now: Date) async -> RefreshSummary {
        var summary = RefreshSummary()
        let subscriptions: [Subscription]
        let states: [UUID: FeedFetchState]
        do {
            subscriptions = try modelContext.fetch(FetchDescriptor<Subscription>())
            states = Dictionary(
                try modelContext.fetch(FetchDescriptor<FeedFetchState>()).map { ($0.subscriptionID, $0) },
                uniquingKeysWith: { a, _ in a }
            )
        } catch {
            log.error("Reading subscriptions failed: \(error, privacy: .public)")
            return summary
        }

        var jobs: [(UUID, FetchRequest)] = []
        var names: [UUID: String] = [:]
        for sub in subscriptions {
            guard let url = sub.feedURL else { continue }
            let state = states[sub.id]
            if !force, !Self.awaitsHTTPSUpgrade(url, lastError: state?.lastError), !policy.isDue(
                lastAttempt: state?.lastAttemptAt, consecutiveFailures: state?.consecutiveFailures ?? 0,
                latestItem: state?.latestItemAt, now: now
            ) { continue }
            names[sub.id] = sub.title.isEmpty ? url.host() ?? url.absoluteString : sub.title
            jobs.append((sub.id, FetchRequest(
                url: url, etag: state?.etag, lastModified: state?.lastModified, contentHash: state?.contentHash
            )))
        }
        guard !jobs.isEmpty else { return summary }
        progress = RefreshProgress(total: jobs.count)
        publish { _ in }
        defer { publish { $0.isFinished = true } }

        let byID = Dictionary(subscriptions.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        // Applied as each feed arrives, so progress can count new articles.
        await fetchAll(jobs, started: { id in
            publish { $0.fetching.append(names[id] ?? "") }
        }, finished: { id, result in
            let name = names[id] ?? ""
            defer {
                let newArticles = summary.newArticles
                publish {
                    $0.done += 1
                    if let i = $0.fetching.firstIndex(of: name) { $0.fetching.remove(at: i) }
                    $0.newArticles = newArticles
                }
            }
            summary.attempted += 1
            guard let sub = byID[id] else { return }
            // Cut off by cancellation, so not the feed's fault.
            if Task.isCancelled, case .failure = result { return }
            let state = states[id] ?? {
                let s = FeedFetchState(subscriptionID: id)
                modelContext.insert(s)
                return s
            }()
            apply(result, to: sub, state: state, now: now, summary: &summary)
            if case .failure(let error) = result {
                publish { $0.failures.append(.init(feed: name, error: String(describing: error))) }
            }
        })

        do {
            try modelContext.save()
        } catch {
            log.error("Saving refresh failed: \(error, privacy: .public)")
        }
        log.notice("Refreshed \(summary.attempted) feeds: \(summary.updated) updated, \(summary.unchanged) unchanged, \(summary.failed) failed, \(summary.newArticles) new articles")
        return summary
    }

    /// A plain http feed that hasn't been tried over https yet: it failed
    /// App Transport Security in a build without the upgrade, and may be
    /// backed off for up to a day. Once fetched, it is either on https or
    /// failed with `httpsFailed`, and the usual schedule applies.
    static func awaitsHTTPSUpgrade(_ url: URL, lastError: String?) -> Bool {
        url.scheme?.lowercased() == "http" && !(lastError?.hasPrefix("httpsFailed(") ?? false)
    }

    private func fetchAll(
        _ jobs: [(UUID, FetchRequest)],
        started: (UUID) -> Void,
        finished: (UUID, Result<FetchResult, FetchError>) -> Void
    ) async {
        let fetcher = self.fetcher
        let limit = max(1, maxConcurrentFetches)
        await withTaskGroup(of: (UUID, Result<FetchResult, FetchError>).self) { group in
            var pending = jobs[...]
            func addNext() {
                guard !Task.isCancelled, let (id, request) = pending.popFirst() else { return }
                started(id)
                group.addTask {
                    do throws(FetchError) {
                        return (id, .success(try await fetcher.fetch(request)))
                    } catch {
                        return (id, .failure(error))
                    }
                }
            }
            for _ in 0..<limit { addNext() }
            while let (id, result) = await group.next() {
                finished(id, result)
                addNext()
            }
        }
    }

    private func apply(
        _ result: Result<FetchResult, FetchError>, to sub: Subscription, state: FeedFetchState,
        now: Date, summary: inout RefreshSummary
    ) {
        state.lastAttemptAt = now
        switch result {
        case .failure(let error):
            state.consecutiveFailures += 1
            state.lastError = String(describing: error)
            summary.failed += 1

        case .success(let fetched):
            state.consecutiveFailures = 0
            state.lastError = nil
            state.lastSuccessAt = now
            state.etag = fetched.etag
            state.lastModified = fetched.lastModified
            state.contentHash = fetched.contentHash
            if let movedTo = fetched.movedTo, movedTo != sub.feedURL {
                // Synced, so other devices fetch the new URL too.
                sub.updateFeedURL(movedTo)
            }
            switch fetched.status {
            case .notModified, .unchanged:
                summary.unchanged += 1
            case .updated(let feed):
                summary.updated += 1
                if sub.title.isEmpty, let title = feed.title {
                    sub.title = title
                    sub.modifiedAt = now
                }
                if sub.siteURLString == nil, let site = feed.siteURL {
                    sub.siteURLString = site.absoluteString
                    sub.modifiedAt = now
                }
                let inserted = upsert(feed.items, for: sub.id, state: state, now: now)
                summary.newArticles += inserted
                if inserted > 0 { summary.newArticlesByFeed[sub.id, default: 0] += inserted }
                if !feed.items.isEmpty {
                    let detected = CacheModeDetector.detect(feed.items).rawValue
                    if state.detectedCacheModeRaw != detected { state.detectedCacheModeRaw = detected }
                }
            }
        }
    }

    /// Inserts new items and updates changed ones. Returns the number inserted.
    private func upsert(_ items: [ParsedItem], for subscriptionID: UUID, state: FeedFetchState, now: Date) -> Int {
        let existing: [String: Article]
        do {
            let found = try modelContext.fetch(FetchDescriptor<Article>(
                predicate: #Predicate { $0.subscriptionID == subscriptionID }
            ))
            existing = Dictionary(found.map { ($0.key, $0) }, uniquingKeysWith: { a, _ in a })
        } catch {
            log.error("Reading articles failed: \(error, privacy: .public)")
            return 0
        }

        var inserted = 0
        var seen = Set<String>()
        for item in items {
            let key = ArticleKey.make(
                subscriptionID: subscriptionID, guid: item.guid, link: item.link?.absoluteString,
                title: item.title, published: item.date
            )
            guard seen.insert(key).inserted else { continue }
            let title = item.title ?? item.link?.absoluteString ?? "Untitled"
            if let article = existing[key] {
                // Publishers fix typos and add content after posting.
                if article.title != title { article.title = title }
                if article.summaryHTML != item.summaryHTML { article.summaryHTML = item.summaryHTML }
                if article.contentHTML != item.contentHTML { article.contentHTML = item.contentHTML }
                if article.imageEnclosures != item.imageEnclosures {
                    article.imageEnclosures = item.imageEnclosures
                    // Cache again, to save the new images.
                    article.offlineCachedAt = nil
                    article.offlineAttempts = 0
                }
                if let date = item.date, article.publishedAt != date { article.publishedAt = date }
            } else {
                modelContext.insert(Article(
                    key: key, subscriptionID: subscriptionID, guid: item.guid, title: title, link: item.link,
                    author: item.author,
                    // Undated items sort by when we first saw them.
                    publishedAt: min(item.date ?? now, now),
                    summaryHTML: item.summaryHTML, contentHTML: item.contentHTML,
                    imageEnclosures: item.imageEnclosures, fetchedAt: now
                ))
                inserted += 1
            }
            if let date = item.date, date > (state.latestItemAt ?? .distantPast) {
                state.latestItemAt = min(date, now)
            }
        }
        return inserted
    }
}
