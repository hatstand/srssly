import SrsslyStore
import SwiftData
import SwiftUI

/// Screens pushed by value. Every push in this stack must be by value: a
/// value pushed from a screen opened by `NavigationLink { view }` lands
/// underneath that screen, so the tap seems to reopen it.
enum AppRoute: Hashable {
    case subscriptions
    case articles(Subscription)
}

struct ContentView: View {
    // @Query reads synchronously from the local store, so the first frame
    // already has content. Nothing here waits on the network.
    @Query(sort: [SortDescriptor(\Subscription.sortKey), SortDescriptor(\Subscription.title)])
    private var subscriptions: [Subscription]

    @Environment(\.feedRefresher) private var refresher
    @Environment(\.offlineCacher) private var offlineCacher
    @Environment(\.modelContext) private var context
    @State private var showingSettings = false
    @State private var openedFileMessage: String?
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        NavigationStack {
            Group {
                if subscriptions.isEmpty {
                    ContentUnavailableView(
                        "No Subscriptions",
                        systemImage: "dot.radiowaves.up.forward",
                        description: Text("Tap + to add a feed or import an OPML file from another reader.")
                    )
                } else {
                    ArticleTimeline(subscriptions: subscriptions)
                }
            }
            .navigationTitle("Srssly")
            // Registered once here, for the timeline and per-feed lists.
            .navigationDestination(for: ReaderRoute.self) { ArticlePager(route: $0, subscriptions: subscriptions) }
            .navigationDestination(for: Subscription.self) { SubscriptionDetailView(subscription: $0) }
            .navigationDestination(for: AppRoute.self) { route in
                switch route {
                case .subscriptions:
                    SubscriptionsView()
                case .articles(let sub):
                    ArticleTimeline(subscriptions: [sub], only: sub.id).navigationTitle(sub.title)
                }
            }
            .toolbar {
                ToolbarItem(placement: .primaryAction) { AddFeedsButton() }
                ToolbarItemGroup(placement: .topBarLeading) {
                    Button("Settings", systemImage: "gearshape") { showingSettings = true }
                    NavigationLink(value: AppRoute.subscriptions) {
                        Label("Subscriptions", systemImage: "list.bullet")
                    }
                }
            }
        }
        .sheet(isPresented: $showingSettings) { SettingsView() }
        .onAppear { LaunchMetrics.firstContentAppeared() }
        // Ask for badge permission once there is something to count, not
        // at first launch. iOS shows the prompt only once.
        .task(id: subscriptions.isEmpty) {
            if !subscriptions.isEmpty, AppBadge.isEnabled { await AppBadge.requestAuthorization() }
        }
        // An OPML file opened from Files, Google Drive or the share sheet.
        .onOpenURL { url in
            guard url.isFileURL else { return }
            openedFileMessage = OPMLFileImport.run(url, context: context, refresher: refresher)
        }
        .alert(
            openedFileMessage ?? "",
            isPresented: Binding(get: { openedFileMessage != nil }, set: { if !$0 { openedFileMessage = nil } })
        ) {
            Button("OK", role: .cancel) {}
        }
        // Refresh after the first frame, and again on returning to the app.
        // The policy skips feeds fetched in the last few minutes.
        .task(id: scenePhase) {
            guard scenePhase == .active else { return }
            await refresher?.refresh()
            // Then save new articles for offline reading, newest first. Wi-Fi
            // only unless mobile data is allowed in Settings.
            await offlineCacher?.run(allowsCellular: OfflineSettings.allowsCellular)
            // Drop articles of feeds unsubscribed on another device, then
            // the offline files only they used.
            try? SubscriptionCleanup.removeOrphans(in: context)
            await offlineCacher?.prune()
        }
    }
}

#Preview("Empty") {
    ContentView()
        .modelContainer(try! SrsslyStore.makeContainer(inMemory: true))
}

#if DEBUG
#Preview("With articles") {
    ContentView()
        .modelContainer(SampleData.container())
}
#endif
