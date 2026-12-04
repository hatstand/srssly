import Foundation

// The synced values of each model, apart from bookkeeping, for comparing and
// merging. Both sync paths (CloudKit and the relay) use these.

/// The synced values of a subscription.
public struct SubscriptionFields: Codable, Equatable, Sendable {
    public var feedURL: String
    public var siteURL: String?
    public var title: String
    public var folder: String?
    public var sortKey: String
    public var cacheMode: String
    public var addedAt: Date

    /// Three-way merge: each side keeps the fields it changed since `base`.
    /// When both changed the same field, `localWinsTies` decides.
    static func merge(base: Self?, local: Self, remote: Self, localWinsTies: Bool) -> Self {
        guard let base else { return localWinsTies ? local : remote }
        var m = remote
        func pick<T: Equatable>(_ kp: WritableKeyPath<Self, T>) {
            m[keyPath: kp] = ThreeWay.pick(base: base[keyPath: kp], local: local[keyPath: kp], remote: remote[keyPath: kp], localWinsTies: localWinsTies)
        }
        pick(\.feedURL); pick(\.siteURL); pick(\.title); pick(\.folder)
        pick(\.sortKey); pick(\.cacheMode); pick(\.addedAt)
        return m
    }
}

/// The synced values of an article's state.
public struct ArticleStateFields: Codable, Equatable, Sendable {
    public var isRead: Bool
    public var isStarred: Bool

    static func merge(base: Self?, local: Self, remote: Self, localWinsTies: Bool) -> Self {
        guard let base else { return localWinsTies ? local : remote }
        return Self(
            isRead: ThreeWay.pick(base: base.isRead, local: local.isRead, remote: remote.isRead, localWinsTies: localWinsTies),
            isStarred: ThreeWay.pick(base: base.isStarred, local: local.isStarred, remote: remote.isStarred, localWinsTies: localWinsTies)
        )
    }
}

enum ThreeWay {
    static func pick<T: Equatable>(base: T, local: T, remote: T, localWinsTies: Bool) -> T {
        if local == base { return remote }
        if remote == base { return local }
        if local == remote { return local }
        return localWinsTies ? local : remote
    }
}
