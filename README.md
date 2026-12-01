<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/mark-on-ink.svg">
    <img src="assets/brand/mark.svg" width="88" height="88" alt="">
  </picture>
</p>

<h1 align="center">mark</h1>

<p align="center">A plain editor for folders of Markdown files.<br>
Each note is a <code>.md</code> file on your disk, so any other app can open it.</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#sync-your-devices">Sync</a> ·
  <a href="#use-it-with-your-ai-tools">MCP server</a>
</p>

## What you get

Mark opens a folder and edits the Markdown files in it. There is no database, no import step and no lock-in.

- **Write in Markdown.** Source mode highlights the syntax as you type, in a monospaced font. `Ctrl+E` switches to a preview that reads like a printed page.
- **Write LaTeX math.** Inline `$...$` and display `$$...$$` formulas render with Unicode math symbols and Greek letters, with superscripts, subscripts and one-line fractions.
- **Multilingual UI.** Available in English and Italian (`System`, `English`, `Italiano` in Settings, Appearance).
- **Make tables.** Write a table in GitHub Markdown, with a `| --- |` row under the header. The preview shows it with its columns aligned. Colons in that row align a column left, center or right. A table that is too wide scrolls sideways.
- **Colour code.** Fenced code blocks show the syntax colours of the most common languages, and of Linux commands.
- **Draw diagrams.** A ```` ```mermaid ```` block shows as a diagram in the preview, drawn on your computer.
- **Format with a click.** A floating toolbar at the bottom of the note stays in view while you scroll. It makes text bold, italic or struck through, adds headings, links, lists, tasks, quotes, code and LaTeX formulas, and inserts images. `Ctrl+B`, `Ctrl+I`, `Ctrl+K` and `Ctrl+Shift+M` work too. Settings, Editor can hide it.
- **Dictate.** The microphone button in the toolbar starts the dictation of your system, and the words go in at the caret. macOS uses its own dictation. Omarchy runs `omarchy-dictation` with the backend from Setup, Defaults, Dictation. Other systems show no button.
- **Lock a note.** The lock button in the toolbar encrypts a note with its own password. A locked note shows nothing until you enter the password, and it syncs encrypted.
- **Paste from anywhere.** Formatted text from a web page or a document pastes as Markdown, with its headings, lists, links and emphasis. A web address pasted over selected text makes a link.
- **Add images.** Drag an image onto a note, paste one, or use the image button in the toolbar. Mark copies it into `attachments/` and links it. The preview shows `![alt](path)` and `![[name.png]]` images, and web images too.
- **Link notes.** Write `[[Note name]]` and `Ctrl`-click to follow it. A link to a missing note creates the note. Renaming a note rewrites the links to it.
- **Find anything.** `Ctrl+O` opens any note by a fuzzy name. `Ctrl+P` runs any command. `Ctrl+Shift+F` searches every note. Tags (`#idea`) get their own list.
- **Keep folders tidy.** Make folders in the file tree, drag notes into them, and use the `+` on a folder to make a note there. To delete a folder, right-click it. The folder moves to `.trash` with its files. To keep a note at the top of the tree, right-click it and select **Pin**. Pins sync with the notes. In the quick switcher, `Drafts/Idea` makes the note in `Drafts`.
- **Back up and sync.** Keep a copy of a notes folder in iCloud Drive, Google Drive, OneDrive, Dropbox, Nextcloud, a Samba share or an SFTP server, with optional encryption, and the same notes on all your computers.
- **Focus.** `Ctrl+.` or the focus button hides everything but the text, dims the other paragraphs and keeps the line you type near the middle.
- **Look at home.** Pick a theme for light mode and one for dark mode from 14 themes, such as White, Black, Nord, Gruvbox, Catppuccin, Tokyo Night, Rosé Pine and Solarized. Pick an accent colour, or type any hex value. "Match system" switches between your two themes. On Omarchy, your Omarchy theme is one of the choices.
- **Stay up to date.** When a new release is out, an **Update** button shows at the top right. Select it, and Mark installs the new version and restarts. This works on Linux, macOS and Windows.
- **Work with AI tools.** A built-in MCP server lets Claude Desktop, Cursor and other MCP clients read and search your notes.

## Install

Download the build for your system from the [latest release](https://github.com/antoniopicone/mark/releases/latest):

| System | File |
| --- | --- |
| Linux, x86-64 | `mark-<version>-linux-x86_64.tar.gz`. Unpack it and run `./install.sh`. |
| macOS, Apple silicon | `mark-<version>-macos-arm64.zip`. The app is not notarized, so right-click it and choose **Open** the first time. |
| Windows, x86-64 | `mark-<version>-windows-x86_64.zip`. The app is not signed, so SmartScreen can warn you. |

Mark is pre-release. To build it yourself, follow the steps below.

### Desktop

You need Rust and, on Linux, the `libxkbcommon` and `wayland` development packages. `rustup` installs the pinned toolchain on the first build.

```sh
git clone https://github.com/antoniopicone/mark
cd mark/desktop
./install.sh        # builds, then installs mark, its icon and a launcher entry for your user
mark ~/notes        # or open Mark from the app launcher
```

The desktop app is built with [Rune](https://github.com/anomalyco/rune), a GPU-rendered Rust UI framework targeting Linux, macOS and Windows. See [`desktop/README.md`](desktop/README.md).

## Use it with your AI tools

Turn on the server in Settings, MCP. Then paste the client configuration from that page into your AI app. With the stdio transport, the AI app starts Mark's helper itself:

```json
{
  "mcpServers": {
    "mark": { "command": "mark", "args": ["mcp", "--folder", "/path/to/notes"] }
  }
}
```

Access is read-only by default. Each tool has its own switch, and hidden folders stay out of listings and search. The HTTP transport serves `http://127.0.0.1:3917/mcp` while the app is open and needs the access token from Settings.

## Sync your devices

The first time Mark opens, it asks where to keep the notes, then where their backup goes. Pick **No backup** when something else backs the folder up already, such as Time Machine, or when the notes folder is in iCloud Drive. To change it later, open Settings, Sync & backup.

- **iCloud Drive, OneDrive, Dropbox.** Mark writes the backup into the folder that the cloud's app keeps in step, and the app uploads it. Mark finds the folder by itself. If the app is not installed, install it and sign in, or choose the folder by hand.
- **Google Drive.** Select **Sign in with Google** and allow Mark in the browser. Mark sees only the files it makes in your Drive.
- **Nextcloud.** Enter the server address and select **Sign in with the browser**. Nextcloud gives Mark an app password, which you can remove in Nextcloud's Settings, Security. A server on your local network can use `http://`.
- **Samba.** Enter the share, such as `smb://nas.local/Backups`, and select **Connect**. The system mounts it, and Mark writes into it.
- **SFTP.** Enter the server and the user. Mark signs in with your SSH key.

- **Encrypt before upload** encrypts each note with AES-256-GCM before upload. The key comes from your passphrase, so the provider stores neither note names nor note text. If you lose the passphrase, nobody can open the remote copy.
- **When to sync** is **On save**, **Every 5 min** or **Manually**. **Sync now** is also in the command palette.
- When two devices change the same note, Mark keeps both versions. The other device's text goes to `<name> (conflict <device>).md` next to the note.
- Images in the notes folder sync too, up to 50 MB each.
- Folders sync too, empty ones included. A note or a folder that you delete on one device moves to `.trash` on the other devices.

Each notes folder syncs to its own backup folder, `Mark/<folder name>/` unless you set another one in **Backup folder**. To sync one notes folder between two devices, give it the same backup folder on both. With no encryption, the backup folder holds the notes as plain `.md` files.

[`SYNC.md`](SYNC.md) describes the remote format, so other tools can read and write it.

## Not in this version

- With "Ask before changes" on, MCP tools that write return an error, because there is no approval prompt yet.
- The macOS and Windows builds come from CI and are not notarized/signed yet.

## In this repository

| Folder | What it holds |
| --- | --- |
| [`desktop/`](desktop) | The desktop app, in Rust with Rune. |
| [`design/`](design) | The design prototype that the app follows. |
| [`assets/`](assets) | The brand marks and the fonts, which keep their SIL Open Font License. |

Mark is MIT licensed.
