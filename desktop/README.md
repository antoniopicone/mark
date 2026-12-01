# Mark for the desktop

Mark is a plain editor for folders of Markdown files. Each note is a `.md` file on your disk, so any other app can open it. This is the desktop app, built with [Rune](https://github.com/anomalyco/rune), a GPU-rendered Rust UI framework.

## Build and run

You need the Rust toolchain. `rust-toolchain.toml` pins the version that Rune uses, and `rustup` installs it on the first build. On Linux you also need the `libxkbcommon` and `wayland` development packages.

```sh
cargo run --release              # opens the last folder, or the setup on the first run
cargo run --release -- ~/notes   # opens a folder
cargo run --release -- note.md   # opens a note in its folder
```

To install Mark for your user, with a launcher entry and an icon, run:

```sh
./install.sh
```

The script puts the binary in `~/.local/bin/mark`, the icon in `~/.local/share/icons` and `mark.desktop` in `~/.local/share/applications`.
On macOS it installs `Mark.app` in `/Applications`, or in `~/Applications` if it cannot write there.

### Opening Markdown files

On macOS, `Mark.app` appears in Finder's **Open With** menu for Markdown files. You can also drop files or folders on its icon, in Finder or in the Dock. To open every `.md` file with Mark, select one in Finder, choose **Get Info**, pick Mark under **Open with**, and select **Change All**. On any system, you can drop `.md` files or a folder on the window (on Wayland through `vendor/winit`).

A note opens in the folder you have open if that folder holds it, then in a folder Mark already knows, else in its own folder. Mark reads `.md` files only, so it does not open `.markdown` files.

Sync stays off for a folder that Mark opens only to show a file in it, because that folder can hold files you do not want to upload, such as `~/Downloads`. To turn sync on for it, select **Sync this folder** in Settings, Sync & backup, or in the command palette. This applies to files from Finder, from the command line and from a drop on the window.

### Graphics on macOS

On macOS, Mark draws with Rune's native Metal backend (the `metal-backend` feature). To draw with wgpu instead, for example to find out if a drawing problem comes from the backend, set `RUNE_GPU_BACKEND`. `RUNE_GPU_LOG=1` prints the backend in use.

```sh
RUNE_GPU_BACKEND=wgpu RUNE_GPU_LOG=1 cargo run --release
```

## What it does

### Writing

- Edits the `.md` files of a folder. Saves each note half a second after you stop typing, and on quit.
- Shows source with live Markdown and LaTeX (`$...$`, `$$...$$`) highlighting, or a rendered preview (`Ctrl+E`). The preview keeps each line break as you typed it, in paragraphs, quotes and list items.
- Selects text in the preview: drag across it, or double-click a word, then press `Ctrl+C` (`⌘C` on macOS). A drag runs from one block into the next. The copy is the text as the preview shows it, with list markers, and with tabs between the cells of a table. To copy the Markdown, use source mode.
- Draws LaTeX in the preview with Unicode symbols, and with superscripts and subscripts set smaller above or below the line. Between two symbols, `\_` is a subscript too, because Markdown editors and web pages often write `v_L` as `v\_L`. Inside `\text{…}` and `\mathrm{…}` it stays an underscore. Fractions show on one line, as `a/b`, and the limits of sums and integrals sit beside the sign. Mark does not read the `\(…\)` and `\[…\]` delimiters.
- Has a floating formatting toolbar at the bottom of the note in source mode. It stays in view, and the note scrolls under it. The buttons are bold, italic, strikethrough, heading, link, note link, lists, task, quote, code, LaTeX math, image, pin and lock. `Ctrl+B`, `Ctrl+I`, `Ctrl+K` and `Ctrl+Shift+M` do the same as the corresponding buttons. Turn off Settings, Editor, **Formatting toolbar** to hide it.
- Hides everything but the text in focus mode. Use `Ctrl+.`, the target button in the title bar, or View, Focus in the macOS menu bar. View, Normal leaves it.
- Locks a note with its own password: use the lock button at the end of the toolbar, or "Lock note with a password…" in the command palette. Mark encrypts the note with AES-256-GCM and a key from the password. The file on disk, search, the link index and sync see only the encrypted text. To read the note, enter the password. Each save encrypts the note again. The note locks again when you close its tab or select the lock button. "Remove password" in the command palette saves it as plain text again. If you forget the password, nobody can open the note. `../SYNC.md` describes the format.

- Turns formatted text that you paste into Markdown. A copy from a web page, a document or a mail app keeps its headings, bold, italic, links, lists, quotes, code blocks and tables. A copy with no formatting, such as one from a code editor, pastes as plain text, and so does every paste inside a code block.
- Makes a link when you paste a web address over selected text: `[text](https://…)`.

### Code blocks

A fenced code block that names its language, such as ```` ```python ````, shows in the colours of that language, in the preview and in source mode. Mark colours Python, shell scripts, PowerShell, Java, JavaScript, TypeScript, C, C++, C#, Go, Rust, Swift, Kotlin, PHP, Ruby, Lua, SQL, Dockerfile, JSON, YAML, TOML, INI, HTML, XML, CSS and diffs. Short names such as `py`, `js`, `rs` and `sh` work too. A block with no language, or with another one, stays in one colour, and so does a block longer than 100,000 bytes.

For Linux commands, use `bash`, `sh`, `zsh`, `linux`, `terminal` or `console`. Mark colours each command and its options, also after `sudo`, `xargs`, `env`, `find -exec` or a variable such as `LANG=C`. In a block that starts with a prompt, such as `$ ` or `user@host:~$ `, only the commands take colours, and the lines that they printed stay plain.

The colours come from a small lexer in [src/highlight.rs](src/highlight.rs), with no grammar files. It reads words and their shape, not the full grammar, so an unusual construct can get the wrong colour.

### Diagrams

The preview draws a fenced code block marked `mermaid` as a diagram, in the colours of the theme. Source mode shows its text. [merman](https://github.com/Latias94/merman) lays diagrams out in Rust, with no browser, and Mark sends nothing anywhere. A diagram cannot read files of your computer. A diagram with an error shows what is wrong, above its source. So does a diagram longer than 20,000 bytes.

merman follows Mermaid, but it is another program, so some diagrams can look different from mermaid.js. Mark leaves out its ELK layout, which is under the EPL license, so `layout: elk` does not work. Diagrams are pictures: you cannot select their text, and their links and clicks do nothing.

### Images

- Shows images in the preview: `![alt](path)` relative to the note, `![[name.png]]` anywhere in the folder, and `https://` images. PNG, JPEG, GIF, WebP, BMP, SVG and AVIF work.
- Adds an image when you drop it on a note, paste it, or pick it with the image button in the toolbar (`Ctrl+Shift+I`). Images from outside the folder are copied into `attachments/`. A pasted screenshot is saved as `attachments/Pasted image <date> <time>.png`.
- Takes file drops on Wayland too. Rune's winit gets no file drops from Wayland, so `vendor/winit` adds them. See `vendor/winit/src/platform_impl/linux/wayland/dnd.rs`.

### Links and search

- Links notes with `[[Note name]]`. `Ctrl`-click a link to follow it. A link to a missing note creates the note.
- Rewrites links in other notes when you rename a note.
- Searches every note from the field at the top of the sidebar (`Ctrl+Shift+F`). While the field holds text, the sidebar lists the matches in place of the files.
- Lists the folder's tags (`#tag`) under the files. Select a tag to show only the notes that have it, and more tags for the notes that have all of them. **show all** clears the filter. A tag in a note does the same.
- Lists headings and backlinks.
- Opens any note with the quick switcher (`Ctrl+O`) and runs any command from the palette (`Ctrl+P`).

### Folders

- Makes folders: use the folder button next to the search field, File, New Folder, "New folder" in the command palette, or right-click a folder.
- Creates a note inside a folder: use the `+` on the folder's row, right-click the folder, or type `Folder/Name` in the quick switcher. A path creates the folders it names.
- Moves a note into a folder when you drag it onto the folder. Drop it on the folder name or on empty space to move it to the root. Links that spell out the old folder follow the note.
- Moves deleted notes to `.trash` inside the folder.
- Pins a note to the Pinned group at the top of the tree. Right-click the note and select **Pin**, drag it onto the group, select the pin button in the toolbar, or use "Pin note" in the command palette. The file stays in its folder. The tree shows the folder name next to the pinned note. Pins sync with the notes folder when sync is on. Without sync, they are saved in `state.json`.
- Deletes a folder from its right-click menu. A folder with notes asks first. The folder moves to `.trash` with every file in it, so you can get it back.
- Picks up changes that other apps make to the folder while Mark is open.

### Scrolling

On macOS, a trackpad scroll bounces at the top and bottom, and at the sides of wide code blocks and tables, as in Safari. Content that fits does not bounce, and a mouse wheel stops at the ends. macOS supplies the speed and the momentum, and `vendor/rune` adds the bounce (see `vendor/rune/MARK.md`).

### Look

- Supports English and Italian (`System`, `English`, `Italiano` in Settings, Appearance).
- Has 14 themes in Settings, Appearance: 6 for light mode and 8 for dark mode. You pick one for each mode, and "Match system" switches between them.
- Lets you pick the accent colour from 9 swatches, or type a `#rrggbb` value. An accent that is too dark to read on a dark theme gets lighter for text.
- On Omarchy, offers the current Omarchy theme in both lists and follows theme switches while Mark runs. Without a pick, "Match system" uses the Omarchy theme.

### Window

- On Linux, the title bar has no window buttons. The window manager closes and places the window. To quit, press `Ctrl+Q` or use **Quit** in the command palette.
- On Wayland, a touchpad swipe scrolls a note as far as Chromium scrolls a web page. Rune's winit applies the touchpad value 1:1, so `vendor/winit` scales it by 5.3.
- On macOS the shortcuts use `⌘` in place of `Ctrl`.

On first launch Mark asks where to keep the notes: a new folder in Documents, iCloud Drive or anywhere else, or a folder you have. Then it asks where the backup goes, or no backup. The setup also offers the sample folder, Field Notes, which goes to `~/Documents/Field Notes`, or to Mark's data folder when that folder exists. Settings and open tabs live in `state.json` in Mark's config folder, `~/.config/mark/` on Linux, never in a notes folder.

### Updates

- Mark asks GitHub for the latest release when it starts and every 6 hours. When a newer version is out, an **Update** button shows at the top right of the title bar.
- Select **Update**, and Mark downloads the release file for your system and runs the new binary once to check it. Then it puts the new version in place of the old one and restarts.
  - On Linux, Mark replaces the `mark` binary.
  - On macOS, it replaces `Mark.app`.
  - On Windows, it replaces `mark.exe`.
- If Mark cannot write to its own folder, for example `/usr/bin`, **Update** opens the release page.
- To turn off the check, go to Settings, Files & links, and turn off **Check for updates**. **Check now** asks at once. The check sends no personal data, only the user agent `mark-updater`.
- To print the version, run `mark --version`.

## MCP server

Mark can serve a folder to AI apps that speak the Model Context Protocol, such as Claude Desktop or Cursor. Turn it on in Settings, MCP. Settings, MCP also shows the client configuration to copy.

With the stdio transport, the AI app starts Mark's helper itself:

```json
{ "mcpServers": { "mark": { "command": "mark", "args": ["mcp", "--folder", "/path/to/notes"] } } }
```

With the HTTP transport, Mark serves `http://127.0.0.1:3917/mcp` while the app is open. Each request needs the access token from Settings as a `Bearer` header.

Access is read-only by default. Each tool has its own switch, and hidden folders stay out of listings and search. When "Ask before changes" is on, tools that write return an error, because this version cannot show the approval prompt yet. Turn the option off to allow edits.

## Sync

Settings, Sync & backup connects a notes folder to a backup place: iCloud Drive, Google Drive, OneDrive, Dropbox, Nextcloud, a Samba share or an SFTP server, the places that Cloud Backup in [try-ubuntu](https://github.com/antoniopicone/try-ubuntu) offers. **No backup** turns it off. The first-run setup asks the same question. **Test connection** reads the backup folder and reports what it holds. After it passes, Mark syncs when the folder opens, after you save, every 5 minutes, or only when you select **Sync now**, as you choose. The status bar shows the last sync. Select it to open the sync settings.

- iCloud Drive, OneDrive and Dropbox go through the folder that each cloud's app keeps in step with the cloud. Mark finds it where each app puts it on macOS, Windows and Linux (`~/iCloud`, `~/OneDrive` and so on, where try-ubuntu mounts the clouds). **Choose…** picks another folder.
- Google Drive signs in through the browser (**Sign in with Google**) and Mark talks to the Drive API. It asks for access to the files it makes only (`drive.file`), and a deleted note goes to Drive's trash. Google signs in only registered apps: a build made with `MARK_GOOGLE_CLIENT_ID` and `MARK_GOOGLE_CLIENT_SECRET` set carries its own OAuth client, and a build without them asks for one in the settings. To make one, turn on the Google Drive API in console.cloud.google.com and create an OAuth client of the Desktop app type.
- Nextcloud signs in through the browser with Login Flow v2 and gets an app password. Mark then talks WebDAV to the server, over `https://`, or `http://` on the local network (a NAS, a private address). Mark follows the redirects of the address you type, and uses the account's id for its files, which works when you sign in with an email address.
- A Samba share is a folder once the system mounted it. **Connect** asks Finder (macOS) or GIO (Linux) to mount it. On Windows the share's `\\server\share` path is the folder.
- SFTP runs the system's `sftp` command in batch mode, so it signs in with an SSH key only. A server seen for the first time is remembered in `known_hosts` in Mark's config folder, and a server whose key changed is refused.
- Each notes folder has its own **Backup folder**. Without a value, it is `Mark/<folder name>/`. It cannot be inside the notes folder.
- Notes, images up to 50 MB and folders sync. A file that you delete on one device moves to `.trash` on the others.
- A Nextcloud request that the server does not answer in time is tried again up to 4 times. Transfers run 8 at a time.

Mark keeps a record of the last sync for each folder and place in `sync/` in its config folder. The record lets Mark tell an edit from a delete. See [`../SYNC.md`](../SYNC.md) for the format.

### Menus

On macOS, the menu bar has Settings (`⌘,`) in the Mark menu, a File menu with New Note (`⌘N`), New Folder, Open Folder… and Change Folder…, and a View menu with Normal and Focus (`⌘.`). The menus follow the language in Settings, Appearance, the standard items too. Linux and Windows have no menu bar: the same commands are in the command palette (`Ctrl+P`).

## Not in this version

- Very long notes type slower. A keystroke takes about 2.5 ms at 400 lines and 6 ms at 1,000 lines, but about 30 ms at 3,000 lines, because the text field lays out the whole note on each edit.
- The passphrase and keys you enter are saved in `state.json`, which only your user can read. They are not in the system keychain.
- The macOS and Windows builds come from CI and are not notarized/signed yet.

## Develop

```sh
cargo test                                               # unit tests
cargo run -- --snap shot.png --size 1280x800 --scale 2   # render a frame headless
cargo run -- --snap shot.png --scene dark                # scenes: welcome, preview, dark, focus, settings
cargo run -- --script events.json --snap shot.png --at mark:end   # play input events, then render
```

- A headless run opens the folder in `MARK_FOLDER`. Set `HOME`, `XDG_CONFIG_HOME` and `XDG_DATA_HOME` to an empty folder, so the run does not touch your own settings.
- The sync tests run two devices in memory, in a folder, and against a WebDAV and a Google Drive test server in the test process. `live_nextcloud_login` and `live_nextcloud_login_in_the_app` sign in to a real Nextcloud, approving the sign-in as the browser would, then sync: `MARK_NC_URL=localhost:8080 MARK_NC_USER=admin MARK_NC_PASS=… cargo test live_nextcloud -- --ignored`. `docker run -p 8080:80 -e SQLITE_DATABASE=nc -e NEXTCLOUD_ADMIN_USER=admin -e NEXTCLOUD_ADMIN_PASSWORD=… nextcloud` makes one. Three more tests check a real store, and they only run when you ask for them. Each one reads the settings file in `MARK_LIVE_STATE`, and none of them prints a key:

  ```sh
  MARK_LIVE_STATE=~/.config/mark/state.json cargo test live_ -- --ignored --nocapture
  ```

  `live_store_check` also writes and deletes one small file, `.mark/probe.txt`.
- `MARK_SMOOTHING` picks another text rasterizer, for comparing renders. `ref/` holds renders of the design in Chromium, used as the reference for pixel comparisons.
- `vendor/winit` is Rune's winit with Wayland file drops and the touchpad scroll scale added. `Cargo.toml` points the `winit` patch at it.
