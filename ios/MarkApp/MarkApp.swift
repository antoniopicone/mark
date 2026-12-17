import SwiftUI

@main
struct MarkApp: App {
    @State private var store = VaultStore()

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environment(store)
        }
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Nuova nota") {
                    store.createNewNote()
                }
                .keyboardShortcut("n", modifiers: .command)
            }
            CommandMenu("Vista") {
                Button(store.isPreviewMode ? "Mostra sorgente" : "Mostra anteprima") {
                    store.isPreviewMode.toggle()
                }
                .keyboardShortcut("e", modifiers: .command)
            }
        }
    }
}
