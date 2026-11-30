import SrsslyStore
import SwiftData
import SwiftUI

/// Form rows for choosing a feed's folder: pick one of the folders already
/// in use, no folder, or name a new one.
struct FolderPicker: View {
    @Binding var folder: String?
    @Query private var subscriptions: [Subscription]

    @State private var naming = false
    @State private var newName = ""

    /// Folders in use, alphabetically, plus the current choice (a new folder
    /// has no feeds yet).
    private var folders: [String] {
        var names = Set(subscriptions.compactMap(\.folder))
        if let folder { names.insert(folder) }
        return names.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    var body: some View {
        Picker("Folder", selection: $folder) {
            Text("None").tag(String?.none)
            ForEach(folders, id: \.self) { Text($0).tag(Optional($0)) }
        }
        Button("New Folder…") {
            newName = ""
            naming = true
        }
        .alert("New Folder", isPresented: $naming) {
            TextField("Name", text: $newName)
            Button("Create") {
                let trimmed = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty { folder = trimmed }
            }
            Button("Cancel", role: .cancel) {}
        }
    }
}
