import SrsslyStore
import SwiftData
import SwiftUI

/// Subscribe to a typed feed or site address, optionally into a folder.
struct AddFeedSheet: View {
    @Environment(\.modelContext) private var context
    @Environment(\.feedRefresher) private var refresher
    @Environment(\.dismiss) private var dismiss

    @State private var address = ""
    @State private var folder: String?
    @State private var message: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Feed or site address", text: $address)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                        .onSubmit(add)
                } footer: {
                    Text("Paste a feed URL, or a site's address to find its feed.")
                }
                Section {
                    FolderPicker(folder: $folder)
                }
            }
            .navigationTitle("Add Feed")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Add", action: add)
                        .disabled(address.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
            .alert(message ?? "", isPresented: Binding(get: { message != nil }, set: { if !$0 { message = nil } })) {
                Button("OK", role: .cancel) {}
            }
        }
    }

    private func add() {
        do {
            guard try SubscriptionImporter.add(typed: address, folder: folder, to: context) != nil else {
                message = "That isn't a web address, or you're already subscribed to it."
                return
            }
            if let refresher { Task { await refresher.refresh() } }
            dismiss()
        } catch {
            message = "Couldn't add the feed: \(error.localizedDescription)"
        }
    }
}
