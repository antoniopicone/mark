import SwiftUI

struct ContentView: View {
    @Environment(VaultStore.self) private var store
    @Environment(\.colorScheme) private var scheme

    @State private var showSettings = false
    @State private var columnVisibility: NavigationSplitViewVisibility = .all

    var body: some View {
        @Bindable var bindable = store
        NavigationSplitView(columnVisibility: $columnVisibility) {
            List(selection: Binding(
                get: { store.selectedPath },
                set: { path in
                    if let path {
                        store.selectNote(path)
                    }
                }
            )) {
                if !store.allTags.isEmpty {
                    Section("Tag") {
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 8) {
                                tagChip(title: "Tutte", active: store.selectedTag == nil) {
                                    store.selectedTag = nil
                                }
                                ForEach(store.allTags, id: \.tag) { item in
                                    tagChip(title: "#\(item.tag) (\(item.count))", active: store.selectedTag == item.tag) {
                                        store.selectedTag = (store.selectedTag == item.tag) ? nil : item.tag
                                    }
                                }
                            }
                            .padding(.vertical, 2)
                        }
                        .listRowInsets(EdgeInsets(top: 6, leading: 12, bottom: 6, trailing: 12))
                    }
                }

                Section(store.vaultName) {
                    ForEach(store.filteredNotes) { note in
                        noteRow(note)
                            .tag(note.relPath)
                            .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                                Button(role: .destructive) {
                                    store.deleteNote(note.relPath)
                                } label: {
                                    Label("Elimina", systemImage: "trash")
                                }
                            }
                            .contextMenu {
                                Button {
                                    store.togglePin(note.relPath)
                                } label: {
                                    Label(
                                        store.pinnedPaths.contains(note.relPath) ? "Rimuovi in evidenza" : "Metti in evidenza",
                                        systemImage: store.pinnedPaths.contains(note.relPath) ? "pin.slash" : "pin"
                                    )
                                }
                                Button(role: .destructive) {
                                    store.deleteNote(note.relPath)
                                } label: {
                                    Label("Elimina nota", systemImage: "trash")
                                }
                            }
                    }
                }
            }
            .listStyle(.sidebar)
            .searchable(text: $bindable.searchQuery, prompt: "Cerca nelle note")
            .navigationTitle("Mark")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        showSettings = true
                    } label: {
                        Image(systemName: "gearshape")
                    }
                    .accessibilityLabel("Impostazioni")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        store.createNewNote()
                    } label: {
                        Image(systemName: "square.and.pencil")
                    }
                    .accessibilityLabel("Nuova nota")
                }
            }
            .refreshable {
                store.reloadVault()
            }
        } detail: {
            EditorView()
        }
        .tint(MarkTheme.accent(scheme))
        .preferredColorScheme(store.appearance.colorScheme)
        .sheet(isPresented: $showSettings) {
            SettingsView()
        }
    }

    private func noteRow(_ note: NoteItem) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    if store.pinnedPaths.contains(note.relPath) {
                        Image(systemName: "pin.fill")
                            .font(.caption2)
                            .foregroundStyle(MarkTheme.accent(scheme))
                    }
                    Text(note.title)
                        .font(.body)
                        .lineLimit(1)
                }
                if !note.folder.isEmpty {
                    Text(note.folder)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
            Spacer()
            if note.isLocked {
                Image(systemName: note.isPostQuantum ? "lock.shield.fill" : "lock.fill")
                    .font(.caption)
                    .foregroundStyle(MarkTheme.accent(scheme))
            }
        }
    }

    private func tagChip(title: String, active: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.caption.weight(active ? .semibold : .regular))
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(active ? MarkTheme.accent(scheme) : MarkTheme.soft(scheme), in: Capsule())
                .foregroundStyle(active ? .white : MarkTheme.ink(scheme))
        }
        .buttonStyle(.plain)
    }
}
