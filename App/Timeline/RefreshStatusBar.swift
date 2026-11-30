import SrsslyStore
import SwiftUI

/// Shown at the bottom of the timeline while pull to refresh runs: feeds
/// done out of total, what's being fetched, new articles and failures.
/// Then the outcome, briefly.
struct RefreshStatusBar: View {
    let progress: RefreshProgress

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(headline).fontWeight(.semibold)
                Spacer()
                if !progress.failures.isEmpty {
                    Label("\(progress.failures.count) failed", systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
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
        .accessibilityElement(children: .combine)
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
