import Foundation
import SwiftUI

struct NoteItem: Identifiable, Hashable {
    var id: String { relPath }
    let relPath: String
    let url: URL
    let folder: String
    let title: String
    var isLocked: Bool
    var isPostQuantum: Bool
    var modifiedAt: Date
}

enum AppAppearance: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }
    var label: String {
        switch self {
        case .system: return "Sistema"
        case .light: return "Chiaro"
        case .dark: return "Scuro"
        }
    }
    var colorScheme: ColorScheme? {
        switch self {
        case .system: return nil
        case .light: return .light
        case .dark: return .dark
        }
    }
}

/// Central vault state shared across iPhone and iPad views, backed by `mark-core` (Rust/UniFFI).
@Observable
@MainActor
final class VaultStore {
    var vaultURL: URL
    var vaultName: String = "Note"
    var notes: [NoteItem] = []
    var contents: [String: String] = [:]
    var selectedPath: String?
    var activePlainText: String = ""
    var isPreviewMode: Bool = false
    var searchQuery: String = ""
    var selectedTag: String? = nil
    var pinnedPaths: Set<String> = []
    var appearance: AppAppearance = .system
    var editorFontSize: Double = 16.0

    // Protected note session state (plain text lives only in memory while unlocked).
    var unlockedPaths: Set<String> = []
    private var unlockedPasswords: [String: String] = [:]
    var unlockError: String? = nil
    var statusNotice: String? = nil
    var vaultIdentity: FfiVaultIdentity

    private var saveTask: Task<Void, Never>?
    private var activeSecurityScope = false
    private let bookmarkKey = "mark.vault.bookmark"
    private let pinnedKey = "mark.vault.pinned"

    init() {
        self.vaultIdentity = KeychainService.shared.loadOrCreateIdentity()
        if let saved = UserDefaults.standard.array(forKey: "mark.vault.pinned") as? [String] {
            self.pinnedPaths = Set(saved)
        }
        if let rawApp = UserDefaults.standard.string(forKey: "mark.appearance"),
           let app = AppAppearance(rawValue: rawApp) {
            self.appearance = app
        }
        let savedFont = UserDefaults.standard.double(forKey: "mark.fontSize")
        if savedFont >= 12 && savedFont <= 26 {
            self.editorFontSize = savedFont
        }

        if let data = UserDefaults.standard.data(forKey: "mark.vault.bookmark"),
           let resolved = Self.resolveBookmark(data) {
            self.vaultURL = resolved.url
            self.activeSecurityScope = resolved.scoped
        } else {
            self.vaultURL = Self.defaultVaultURL()
        }
        self.vaultName = vaultURL.lastPathComponent
        ensureDefaultNoteIfEmpty()
        reloadVault()
    }

    private static func defaultVaultURL() -> URL {
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first!
        let dir = docs.appendingPathComponent("Mark", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private static func resolveBookmark(_ data: Data) -> (url: URL, scoped: Bool)? {
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: data, options: [], relativeTo: nil, bookmarkDataIsStale: &stale) else {
            return nil
        }
        let scoped = url.startAccessingSecurityScopedResource()
        return (url, scoped)
    }

    func switchVault(to folderURL: URL) {
        if activeSecurityScope {
            vaultURL.stopAccessingSecurityScopedResource()
            activeSecurityScope = false
        }
        let scoped = folderURL.startAccessingSecurityScopedResource()
        if let bm = try? folderURL.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil) {
            UserDefaults.standard.set(bm, forKey: bookmarkKey)
        }
        vaultURL = folderURL
        vaultName = folderURL.lastPathComponent
        activeSecurityScope = scoped
        selectedPath = nil
        unlockedPaths.removeAll()
        unlockedPasswords.removeAll()
        reloadVault()
    }

    private func ensureDefaultNoteIfEmpty() {
        let fm = FileManager.default
        let items = (try? fm.contentsOfDirectory(atPath: vaultURL.path)) ?? []
        if items.filter({ $0.hasSuffix(".md") }).isEmpty {
            let welcome = """
            # Benvenuto in Mark

            Mark salva le tue note come semplici file `.md`, compatibili con **macOS**, **iOS** e **iPadOS** (anche tramite iCloud Drive).

            - [x] Supporto Markdown & `#tag`
            - [x] Formule LaTeX come $E = mc^2$
            - [ ] Proteggi una nota con cifratura **Post-Quantistica** (`ML-KEM-1024 + X25519 + Argon2id`)

            #benvenuto #mark
            """
            let url = vaultURL.appendingPathComponent("Benvenuto.md")
            try? welcome.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    func reloadVault() {
        let fm = FileManager.default
        var found: [NoteItem] = []
        var loadedContents: [String: String] = [:]

        if let enumerator = fm.enumerator(
            at: vaultURL,
            includingPropertiesForKeys: [.isRegularFileKey, .contentModificationDateKey],
            options: [.skipsHiddenFiles]
        ) {
            for case let fileURL as URL in enumerator {
                guard fileURL.pathExtension.lowercased() == "md" else { continue }
                let rel = fileURL.path.replacingOccurrences(of: vaultURL.path + "/", with: "")
                let text = (try? String(contentsOf: fileURL, encoding: .utf8)) ?? ""
                let lockInfo = inspectLockedNote(content: text)
                let folder = (rel as NSString).deletingLastPathComponent
                let title = ((rel as NSString).lastPathComponent as NSString).deletingPathExtension
                let vals = try? fileURL.resourceValues(forKeys: [.contentModificationDateKey])
                found.append(NoteItem(
                    relPath: rel,
                    url: fileURL,
                    folder: folder,
                    title: title,
                    isLocked: lockInfo != nil,
                    isPostQuantum: lockInfo?.isPostQuantum ?? false,
                    modifiedAt: vals?.contentModificationDate ?? .distantPast
                ))
                loadedContents[rel] = text
            }
        }

        found.sort { a, b in
            let pa = pinnedPaths.contains(a.relPath)
            let pb = pinnedPaths.contains(b.relPath)
            if pa != pb { return pa }
            return a.title.localizedStandardCompare(b.title) == .orderedAscending
        }
        self.notes = found
        self.contents = loadedContents

        if let sel = selectedPath, loadedContents[sel] != nil {
            if !unlockedPaths.contains(sel) {
                activePlainText = loadedContents[sel] ?? ""
            }
        } else if let first = found.first {
            selectNote(first.relPath)
        }
    }

    func selectNote(_ relPath: String) {
        flushSave()
        selectedPath = relPath
        unlockError = nil
        let raw = contents[relPath] ?? ""
        if isNoteLocked(content: raw) && !unlockedPaths.contains(relPath) {
            activePlainText = ""
        } else if !unlockedPaths.contains(relPath) {
            activePlainText = raw
        }
    }

    var selectedNote: NoteItem? {
        guard let p = selectedPath else { return nil }
        return notes.first { $0.relPath == p }
    }

    var isSelectedNoteLockedAndSealed: Bool {
        guard let p = selectedPath, let raw = contents[p] else { return false }
        return isNoteLocked(content: raw) && !unlockedPaths.contains(p)
    }

    var isSelectedNoteUnlocked: Bool {
        guard let p = selectedPath else { return false }
        return unlockedPaths.contains(p)
    }

    var selectedLockInfo: FfiLockInfo? {
        guard let p = selectedPath, let raw = contents[p] else { return nil }
        return inspectLockedNote(content: raw)
    }

    var allTags: [FfiTagCount] {
        let inputs = contents.map { FfiNoteInput(path: $0.key, content: $0.value) }
        return aggregateVaultTags(notes: inputs)
    }

    var filteredNotes: [NoteItem] {
        var list = notes
        if let tag = selectedTag {
            list = list.filter { item in
                guard let text = contents[item.relPath], !item.isLocked else { return false }
                return extractNoteTags(content: text).contains(tag)
            }
        }
        let q = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        if !q.isEmpty {
            let inputs = contents.map { FfiNoteInput(path: $0.key, content: $0.value) }
            let hitPaths = Set(searchVaultNotes(notes: inputs, query: q).map(\.path))
            list = list.filter { item in
                item.title.localizedCaseInsensitiveContains(q) || hitPaths.contains(item.relPath)
            }
        }
        return list
    }

    var activeHeadings: [FfiHeading] {
        guard !isSelectedNoteLockedAndSealed else { return [] }
        return extractNoteHeadings(content: activePlainText)
    }

    var activeWordCount: UInt32 {
        guard !isSelectedNoteLockedAndSealed else { return 0 }
        return countNoteWords(content: activePlainText)
    }

    func updateActiveText(_ newText: String) {
        activePlainText = newText
        guard let path = selectedPath else { return }
        if !unlockedPaths.contains(path) {
            contents[path] = newText
        }
        scheduleSave()
    }

    private func scheduleSave() {
        saveTask?.cancel()
        saveTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(450))
            guard !Task.isCancelled else { return }
            self?.flushSave()
        }
    }

    func flushSave() {
        saveTask?.cancel()
        saveTask = nil
        guard let path = selectedPath else { return }
        let fileURL = vaultURL.appendingPathComponent(path)
        if unlockedPaths.contains(path) {
            let pass = unlockedPasswords[path]
            if let sealed = try? sealPqNote(plain: activePlainText, passphrase: pass, identitySeed: vaultIdentity.seedBytes) {
                try? sealed.write(to: fileURL, atomically: true, encoding: .utf8)
                contents[path] = sealed
            }
        } else {
            let raw = contents[path] ?? ""
            if !isNoteLocked(content: raw) {
                try? activePlainText.write(to: fileURL, atomically: true, encoding: .utf8)
                contents[path] = activePlainText
            }
        }
    }

    func createNewNote(in folder: String = "") {
        flushSave()
        var base = "Nuova nota"
        var n = 2
        while true {
            let rel = folder.isEmpty ? "\(base).md" : "\(folder)/\(base).md"
            if contents[rel] == nil {
                let url = vaultURL.appendingPathComponent(rel)
                try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                let initial = "# \(base)\n\n"
                try? initial.write(to: url, atomically: true, encoding: .utf8)
                reloadVault()
                selectNote(rel)
                return
            }
            base = "Nuova nota \(n)"
            n += 1
        }
    }

    func renameNote(_ relPath: String, newTitle: String) {
        flushSave()
        let clean = sanitizeNoteName(title: newTitle)
        guard !clean.isEmpty else { return }
        let folder = (relPath as NSString).deletingLastPathComponent
        let newRel = folder.isEmpty ? "\(clean).md" : "\(folder)/\(clean).md"
        guard newRel != relPath, contents[newRel] == nil else { return }
        let fromURL = vaultURL.appendingPathComponent(relPath)
        let toURL = vaultURL.appendingPathComponent(newRel)
        do {
            try FileManager.default.moveItem(at: fromURL, to: toURL)
            if unlockedPaths.remove(relPath) != nil {
                unlockedPaths.insert(newRel)
            }
            if let pass = unlockedPasswords.removeValue(forKey: relPath) {
                unlockedPasswords[newRel] = pass
            }
            if pinnedPaths.remove(relPath) != nil {
                pinnedPaths.insert(newRel)
                persistPins()
            }
            if selectedPath == relPath {
                selectedPath = newRel
            }
            reloadVault()
        } catch {
            statusNotice = "Impossibile rinominare: \(error.localizedDescription)"
        }
    }

    func deleteNote(_ relPath: String) {
        let url = vaultURL.appendingPathComponent(relPath)
        try? FileManager.default.removeItem(at: url)
        unlockedPaths.remove(relPath)
        unlockedPasswords.removeValue(forKey: relPath)
        pinnedPaths.remove(relPath)
        persistPins()
        if selectedPath == relPath {
            selectedPath = nil
            activePlainText = ""
        }
        reloadVault()
    }

    func togglePin(_ relPath: String) {
        if pinnedPaths.contains(relPath) {
            pinnedPaths.remove(relPath)
        } else {
            pinnedPaths.insert(relPath)
        }
        persistPins()
        reloadVault()
    }

    private func persistPins() {
        UserDefaults.standard.set(Array(pinnedPaths), forKey: pinnedKey)
    }

    func savePreferences() {
        UserDefaults.standard.set(appearance.rawValue, forKey: "mark.appearance")
        UserDefaults.standard.set(editorFontSize, forKey: "mark.fontSize")
    }

    // MARK: - Post-Quantum Protected Notes

    func lockActiveNote(password: String) throws {
        guard let path = selectedPath else { return }
        let sealed = try sealPqNote(
            plain: activePlainText,
            passphrase: password.isEmpty ? nil : password,
            identitySeed: vaultIdentity.seedBytes
        )
        let url = vaultURL.appendingPathComponent(path)
        try sealed.write(to: url, atomically: true, encoding: .utf8)
        contents[path] = sealed
        unlockedPaths.insert(path)
        if !password.isEmpty {
            unlockedPasswords[path] = password
        }
        reloadVault()
    }

    func unlockActiveNote(password: String) {
        guard let path = selectedPath, let raw = contents[path] else { return }
        do {
            let plain = try openNoteWithPassword(content: raw, password: password)
            activePlainText = plain
            unlockedPaths.insert(path)
            unlockedPasswords[path] = password
            unlockError = nil
        } catch {
            unlockError = "Password errata o nota non valida."
        }
    }

    func unlockActiveNoteWithBiometrics() async {
        guard let path = selectedPath, let raw = contents[path] else { return }
        let title = selectedNote?.title ?? "nota"
        do {
            let id = try await KeychainService.shared.authenticateWithBiometrics(reason: "Sblocca «\(title)»")
            let plain = try openNoteWithIdentity(content: raw, identitySeed: id.seedBytes)
            activePlainText = plain
            unlockedPaths.insert(path)
            unlockError = nil
        } catch {
            unlockError = error.localizedDescription
        }
    }

    func relockActiveNote() {
        guard let path = selectedPath else { return }
        flushSave()
        unlockedPaths.remove(path)
        unlockedPasswords.removeValue(forKey: path)
        activePlainText = ""
        unlockError = nil
    }

    func removePasswordFromActiveNote() {
        guard let path = selectedPath, unlockedPaths.contains(path) else { return }
        let url = vaultURL.appendingPathComponent(path)
        try? activePlainText.write(to: url, atomically: true, encoding: .utf8)
        unlockedPaths.remove(path)
        unlockedPasswords.removeValue(forKey: path)
        contents[path] = activePlainText
        reloadVault()
    }

    func importVaultRecoveryKey(_ key: String) throws {
        let id = try KeychainService.shared.importRecoveryKey(key)
        self.vaultIdentity = id
    }
}
