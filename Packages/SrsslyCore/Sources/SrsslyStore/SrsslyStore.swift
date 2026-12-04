import Foundation
import SwiftData

public enum SrsslyStore {
    /// User-authored state that `RelaySync` syncs through the relay.
    public static var syncedModels: [any PersistentModel.Type] { [Subscription.self, ArticleState.self] }
    /// Kept on this device only.
    public static var localModels: [any PersistentModel.Type] { [Article.self, FeedFetchState.self] }

    /// Builds the app's container: a store for synced models and one for
    /// device-only models.
    ///
    /// Both are plain local SwiftData stores with SwiftData's own CloudKit
    /// mirroring off: `RelaySync` syncs the synced models, end to end
    /// encrypted, in a format other clients can read
    /// (docs/sync-protocol.md).
    public static func makeContainer(inMemory: Bool = false) throws -> ModelContainer {
        let synced = ModelConfiguration(
            "Synced",
            schema: Schema(syncedModels),
            isStoredInMemoryOnly: inMemory,
            cloudKitDatabase: .none
        )
        let local = ModelConfiguration(
            "Local",
            schema: Schema(localModels),
            isStoredInMemoryOnly: inMemory,
            cloudKitDatabase: .none
        )
        return try ModelContainer(
            for: Schema(syncedModels + localModels),
            configurations: [synced, local]
        )
    }
}
