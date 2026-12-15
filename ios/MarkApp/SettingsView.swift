import SwiftUI
import UniformTypeIdentifiers

struct SettingsView: View {
    @Environment(VaultStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    @State private var showRecoveryKey = false
    @State private var importKeyDraft = ""
    @State private var keyNotice: String?
    @State private var showFolderPicker = false

    var body: some View {
        @Bindable var bindable = store
        NavigationStack {
            Form {
                Section("Aspetto") {
                    Picker("Tema", selection: $bindable.appearance) {
                        ForEach(AppAppearance.allCases) { mode in
                            Text(mode.label).tag(mode)
                        }
                    }
                    .onChange(of: store.appearance) { _, _ in store.savePreferences() }

                    VStack(alignment: .leading) {
                        HStack {
                            Text("Dimensione testo")
                            Spacer()
                            Text("\(Int(store.editorFontSize)) pt").foregroundStyle(.secondary)
                        }
                        Slider(value: $bindable.editorFontSize, in: 13...24, step: 1)
                            .onChange(of: store.editorFontSize) { _, _ in store.savePreferences() }
                    }
                }

                Section("Cartella delle note") {
                    LabeledContent("Cartella", value: store.vaultName)
                    Text(store.vaultURL.path)
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                    Button {
                        showFolderPicker = true
                    } label: {
                        Label("Apri cartella (iCloud Drive / File)…", systemImage: "folder")
                    }
                }

                Section {
                    LabeledContent("ID chiave", value: store.vaultIdentity.keyId)
                        .font(.footnote.monospaced())

                    Toggle("Mostra Recovery Key", isOn: $showRecoveryKey)

                    if showRecoveryKey {
                        Text(store.vaultIdentity.recoveryKey)
                            .font(.caption2.monospaced())
                            .textSelection(.enabled)
                        Button {
                            UIPasteboard.general.string = store.vaultIdentity.recoveryKey
                            keyNotice = "Recovery Key copiata negli appunti."
                        } label: {
                            Label("Copia Recovery Key", systemImage: "doc.on.doc")
                        }
                    }

                    TextField("Importa Recovery Key dal Mac (MARK-PQ-KEY-…)", text: $importKeyDraft)
                        .font(.caption.monospaced())
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()

                    Button("Importa chiave post-quantistica") {
                        do {
                            try store.importVaultRecoveryKey(importKeyDraft)
                            importKeyDraft = ""
                            keyNotice = "Chiave post-quantistica importata nel Portachiavi."
                        } catch {
                            keyNotice = "Chiave non valida: \(error.localizedDescription)"
                        }
                    }
                    .disabled(importKeyDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)

                    if let keyNotice {
                        Text(keyNotice).font(.footnote).foregroundStyle(.secondary)
                    }
                } header: {
                    Text("Note Protette Post-Quantistiche")
                } footer: {
                    Text("Algoritmi: ML-KEM-1024 (FIPS 203) + X25519 + Argon2id + AES-256-GCM. Condividendo la stessa Recovery Key tra macOS, iPhone e iPad puoi sbloccare le note con Touch ID e Face ID ovunque.")
                }
            }
            .navigationTitle("Impostazioni")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fine") { dismiss() }
                }
            }
            .sheet(isPresented: $showFolderPicker) {
                FolderPicker { url in
                    store.switchVault(to: url)
                }
            }
        }
    }
}

struct FolderPicker: UIViewControllerRepresentable {
    let onPick: (URL) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onPick: onPick) }

    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        picker.delegate = context.coordinator
        picker.allowsMultipleSelection = false
        return picker
    }

    func updateUIViewController(_ uiViewController: UIDocumentPickerViewController, context: Context) {}

    final class Coordinator: NSObject, UIDocumentPickerDelegate {
        let onPick: (URL) -> Void
        init(onPick: @escaping (URL) -> Void) { self.onPick = onPick }
        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
            if let first = urls.first {
                onPick(first)
            }
        }
    }
}
