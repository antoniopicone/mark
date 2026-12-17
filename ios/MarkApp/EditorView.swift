import SwiftUI

struct EditorView: View {
    @Environment(VaultStore.self) private var store
    @Environment(\.colorScheme) private var scheme

    @State private var showLockSheet = false
    @State private var showOutline = false
    @State private var showRenameAlert = false
    @State private var renameDraft = ""
    @State private var unlockPassword = ""
    @FocusState private var editorFocused: Bool

    var body: some View {
        Group {
            if let note = store.selectedNote {
                if store.isSelectedNoteLockedAndSealed {
                    lockedPanel(note: note)
                } else if store.isPreviewMode {
                    MarkdownPreviewView(
                        text: store.activePlainText,
                        fontSize: store.editorFontSize,
                        onToggleTask: { line in
                            let toggled = toggleMarkdownTask(content: store.activePlainText, line: line)
                            store.updateActiveText(toggled)
                        }
                    )
                } else {
                    sourceEditor
                }
            } else {
                ContentUnavailableView(
                    "Nessuna nota selezionata",
                    systemImage: "doc.text",
                    description: Text("Scegli una nota dalla barra laterale o creane una nuova.")
                )
            }
        }
        .background(MarkTheme.bg(scheme))
        .navigationTitle(store.selectedNote?.title ?? "Mark")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let note = store.selectedNote {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    if !store.isSelectedNoteLockedAndSealed {
                        Button {
                            store.isPreviewMode.toggle()
                        } label: {
                            Image(systemName: store.isPreviewMode ? "chevron.left.forwardslash.chevron.right" : "eye")
                        }
                        .accessibilityLabel(store.isPreviewMode ? "Mostra sorgente" : "Mostra anteprima")

                        Button {
                            showOutline.toggle()
                        } label: {
                            Image(systemName: "list.bullet.indent")
                        }
                        .accessibilityLabel("Struttura")
                    }

                    Menu {
                        Button {
                            renameDraft = note.title
                            showRenameAlert = true
                        } label: {
                            Label("Rinomina nota", systemImage: "pencil")
                        }

                        if store.isSelectedNoteUnlocked {
                            Button {
                                store.relockActiveNote()
                            } label: {
                                Label("Blocca ora", systemImage: "lock.fill")
                            }
                            Button(role: .destructive) {
                                store.removePasswordFromActiveNote()
                            } label: {
                                Label("Rimuovi protezione", systemImage: "lock.open")
                            }
                        } else if !store.isSelectedNoteLockedAndSealed {
                            Button {
                                showLockSheet = true
                            } label: {
                                Label("Proteggi (Post-Quantistico)…", systemImage: "lock.shield")
                            }
                        }

                        Divider()
                        Text("\(store.activeWordCount) parole")
                    } label: {
                        Image(systemName: store.isSelectedNoteUnlocked ? "lock.open.fill" : (note.isLocked ? "lock.fill" : "ellipsis.circle"))
                            .foregroundStyle(store.isSelectedNoteUnlocked ? MarkTheme.accent(scheme) : .primary)
                    }
                }
            }
        }
        .sheet(isPresented: $showLockSheet) {
            LockNoteSheet()
        }
        .sheet(isPresented: $showOutline) {
            OutlineSheet()
                .presentationDetents([.medium, .large])
        }
        .alert("Rinomina nota", isPresented: $showRenameAlert) {
            TextField("Nome file", text: $renameDraft)
            Button("Annulla", role: .cancel) {}
            Button("Rinomina") {
                if let p = store.selectedPath {
                    store.renameNote(p, newTitle: renameDraft)
                }
            }
        } message: {
            Text("Il file verrà salvato come «\(renameDraft).md».")
        }
    }

    private var sourceEditor: some View {
        @Bindable var bindable = store
        return TextEditor(text: Binding(
            get: { bindable.activePlainText },
            set: { bindable.updateActiveText($0) }
        ))
        .font(.system(size: store.editorFontSize, design: .monospaced))
        .foregroundStyle(MarkTheme.ink(scheme))
        .scrollContentBackground(.hidden)
        .padding(.horizontal, 16)
        .padding(.top, 12)
        .focused($editorFocused)
        .toolbar {
            ToolbarItemGroup(placement: .keyboard) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 14) {
                        formatBtn("B", snippet: "**testo**")
                        formatBtn("I", snippet: "*testo*")
                        formatBtn("H", snippet: "\n## ")
                        formatBtn("•", snippet: "\n- ")
                        formatBtn("☑︎", snippet: "\n- [ ] ")
                        formatBtn("`", snippet: "`codice`")
                        formatBtn("[[ ]]", snippet: "[[]]")
                        formatBtn("∑", snippet: "$$x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$$")
                    }
                }
                Spacer()
                Button {
                    editorFocused = false
                } label: {
                    Image(systemName: "keyboard.chevron.compact.down")
                }
            }
        }
    }

    private func formatBtn(_ title: String, snippet: String) -> some View {
        Button(title) {
            store.updateActiveText(store.activePlainText + snippet)
        }
        .font(.system(size: 14, weight: .semibold, design: .monospaced))
        .foregroundStyle(MarkTheme.ink(scheme))
    }

    private func lockedPanel(note: NoteItem) -> some View {
        let info = store.selectedLockInfo
        return VStack(spacing: 16) {
            Image(systemName: "lock.shield.fill")
                .font(.system(size: 44))
                .foregroundStyle(MarkTheme.accent(scheme))

            Text("Questa nota è protetta")
                .font(.title2.weight(.semibold))
                .foregroundStyle(MarkTheme.ink(scheme))

            Text(info?.isPostQuantum == true
                 ? "Post-Quantistico · ML-KEM-1024 + X25519 + Argon2id"
                 : "Formato classico v1 · PBKDF2 + AES-256-GCM")
                .font(.caption.monospaced())
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(MarkTheme.soft(scheme), in: Capsule())
                .foregroundStyle(MarkTheme.accent(scheme))

            if info?.vaultKeyId != nil {
                Button {
                    Task {
                        await store.unlockActiveNoteWithBiometrics()
                    }
                } label: {
                    Label("Sblocca con \(KeychainService.shared.biometryLabel)", systemImage: "faceid")
                        .frame(maxWidth: 320)
                }
                .buttonStyle(.borderedProminent)
                .tint(MarkTheme.accent(scheme))
                .controlSize(.large)
            }

            if info?.hasPassphraseSlot != false {
                HStack(spacing: 8) {
                    SecureField("Password", text: $unlockPassword)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit {
                            store.unlockActiveNote(password: unlockPassword)
                            unlockPassword = ""
                        }
                    Button("Sblocca") {
                        store.unlockActiveNote(password: unlockPassword)
                        unlockPassword = ""
                    }
                    .buttonStyle(.bordered)
                }
                .frame(maxWidth: 320)
            }

            if let err = store.unlockError {
                Text(err)
                    .font(.footnote)
                    .foregroundStyle(.red)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 320)
            }
        }
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct LockNoteSheet: View {
    @Environment(VaultStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var scheme

    @State private var password = ""
    @State private var repeatPassword = ""
    @State private var errorMsg: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Label("ML-KEM-1024 + X25519 + Argon2id + AES-256-GCM", systemImage: "lock.shield.fill")
                        .font(.caption.monospaced())
                        .foregroundStyle(MarkTheme.accent(scheme))
                    Text("La nota verrà cifrata in formato post-quantistico `%MARK-PQ-NOTE v2` con doppio slot: sblocco rapido con \(KeychainService.shared.biometryLabel) e password autonoma.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }

                Section("Password di protezione") {
                    SecureField("Almeno 8 caratteri", text: $password)
                    SecureField("Ripeti password", text: $repeatPassword)
                }

                if let errorMsg {
                    Section {
                        Text(errorMsg).foregroundStyle(.red).font(.footnote)
                    }
                }
            }
            .navigationTitle("Proteggi nota")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Annulla") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Proteggi") {
                        if password.count < 8 {
                            errorMsg = "La password deve avere almeno 8 caratteri."
                            return
                        }
                        if password != repeatPassword {
                            errorMsg = "Le due password non coincidono."
                            return
                        }
                        do {
                            try store.lockActiveNote(password: password)
                            dismiss()
                        } catch {
                            errorMsg = error.localizedDescription
                        }
                    }
                }
            }
        }
    }
}

struct OutlineSheet: View {
    @Environment(VaultStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                if store.activeHeadings.isEmpty {
                    Text("Nessun titolo in questa nota.")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(Array(store.activeHeadings.enumerated()), id: \.offset) { _, h in
                        Text(h.text)
                            .font(h.level == 1 ? .headline : .subheadline)
                            .padding(.leading, CGFloat(max(0, Int(h.level) - 1)) * 14)
                    }
                }
            }
            .navigationTitle("Struttura")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fine") { dismiss() }
                }
            }
        }
    }
}
