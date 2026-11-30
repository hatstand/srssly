import SrsslyStore
import SwiftUI

/// Shown at the bottom of the timeline while pull to refresh runs: feeds
/// done out of total, what's being fetched, new articles and failures.
/// Then the outcome, briefly.
struct RefreshStatusBar: View {
    let progress: RefreshProgress
    var showFailures: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(headline).fontWeight(.semibold)
                Spacer()
                if !progress.failures.isEmpty {
                    Button(action: showFailures) {
                        Label("\(progress.failures.count) failed", systemImage: "exclamationmark.triangle.fill")
                    }
                    .foregroundStyle(.orange)
                    .accessibilityHint("Shows which feeds failed")
                }
            }
            if !progress.isFinished {
                ProgressView(value: Double(progress.done), total: Double(max(progress.total, 1)))
                Text(fetching)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
        .font(.footnote)
        .monospacedDigit()
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .glassEffect(in: .rect(cornerRadius: 16))
        .padding(.horizontal)
        .padding(.bottom, 8)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("refresh-status")
    }

    private var headline: String {
        let new = progress.newArticles
        if progress.isFinished {
            return switch new {
            case 0: "No new articles"
            case 1: "1 new article"
            default: "\(new) new articles"
            }
        }
        let counts = "Updating \(progress.done) of \(progress.total)"
        return new > 0 ? "\(counts) · \(new) new" : counts
    }

    /// The oldest feed still going, since it's what the wait is on.
    private var fetching: String {
        guard let first = progress.fetching.first else { return " " }
        let more = progress.fetching.count - 1
        return more > 0 ? "\(first) and \(more) more" : first
    }
}

/// The feeds that failed in a refresh, and why.
struct RefreshFailuresView: View {
    let failures: [RefreshProgress.Failure]
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List(Array(failures.enumerated()), id: \.offset) { _, failure in
                LabeledContent(failure.feed, value: failure.error)
            }
            .navigationTitle("Failed Feeds")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
