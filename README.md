# Notora

A fast Markdown workspace, part of the NIMVORO utility suite. Notes are plain `.md` files in a folder you choose (a "vault"). Notora opens an existing Obsidian vault too and never changes its `.obsidian` folder.
Tauri 2: a Rust core (files, index, search, link updates, watcher) and a Svelte 5 + CodeMirror 6 interface on the system web view. One executable, no telemetry, fully offline.

This is **stage N1** (0.1.0): the core. Later stages add Dataview, Bases and a start page (N2), Excalidraw canvases, boards and code files (N3), a calendar, PDF export, split view and new windows (N4), and backup to your own Google Drive (N5). Entries for them are already in the menus, disabled and marked "Coming soon".

## Platforms

- **Windows 10/11 x64.** Needs the WebView2 runtime (preinstalled on Windows 11).
- **Linux x86_64**, X11 or Wayland. Built on Ubuntu 22.04; the system needs `libwebkit2gtk-4.1` and GTK 3 (on Ubuntu/Debian: `sudo apt install libwebkit2gtk-4.1-0`).

The easiest way to install and update is the NIMVORO launcher. By hand, download `Notora-win-x64.zip` or `Notora-linux-x64.tar.gz` from the latest release and run the executable.
Linux notes: the build here has been checked on Windows only; the Linux build is produced and tested by CI, and Wayland has been covered by tests but not run on a real compositor.

## Languages and theme

English (default), Russian and Ukrainian, chosen in Settings → General or on the welcome screen. The starting language comes from the app config, then from the `.nimvoro.json` marker the launcher writes next to the exe, then English.
Theme: System (default), Light or Dark.

## Features

### Vaults
- Welcome screen with *Open folder as vault*, *Create new vault* and the recent vaults.
- The vault switcher at the bottom of the file panel lists recent vaults, opens another folder or creates a new one, and removes a vault from the list (this never deletes files).
- Per-vault settings, bookmarks, remembered property types and the open tabs are kept in `<vault>/.notora/`, like `.obsidian`. App-wide settings (language, theme, recent vaults, hotkeys, window) are in `%APPDATA%\Notora` (`~/.config/Notora` on Linux).

### Layout
- A thin ribbon (today's note, search, command palette, settings), a left panel with **Files** and **Bookmarks**, tabs, and a right panel with **Outline**, **Backlinks** and **Tags**. Both panels resize and collapse (buttons, or `Ctrl+Alt+←` / `Ctrl+Alt+→`); their state is saved per vault.
- File tree: folders first, natural sort, drag and drop to move (with a highlight on the target folder), inline rename (`F2` or double click), Ctrl and Shift multi-select for move and delete, non-Markdown files shown muted. Images and PDFs open in a viewer tab.
- Tabs: reorder by dragging, middle click closes, pin, `Ctrl+Shift+T` reopens, back and forward history per tab. A file is open in one tab only; opening it again focuses that tab.

### Editor
- **Three modes per tab**, switched at the top right: *Reading* (rendered, read-only), *Live preview* (syntax hidden except on the line the cursor is on) and *Source*. The default is a setting.
- **Obsidian syntax:** CommonMark and GFM (tables, task lists, strikethrough, autolinks), `[[wiki links]]` with aliases, `#headings` and `#^blocks`, `![[embeds]]` of notes and images (`|300` sets the width), `#tags` (nested `#a/b`), `==highlight==`, `%%comments%%`, callouts (`> [!note] Title`, foldable with `+` and `-`), footnotes, math (`$…$`, `$$…$$`, KaTeX), code blocks with syntax highlighting, frontmatter. Mermaid diagrams wait for N4.
- **Links:** click opens, Ctrl+click opens in a new tab, a missing note shows as unresolved and a click creates it (folder in Settings). Typing `[[` completes notes, aliases, headings (`[[Note#`) and blocks (`[[Note#^`); typing `#` completes tags. Ctrl-hover shows a preview.
- **Properties:** an editable table above the note for the frontmatter, with types text, list, number, checkbox, date, datetime, tags and aliases. A type is remembered vault-wide per property name. Comments and key order in the YAML are kept. Source mode shows the raw YAML.
- **The big title** is the file name; click to rename. Renaming updates every link in the vault (aliases, headings, blocks and embeds stay intact) after a confirmation that shows the count. Invalid characters are refused with a hint.
- **The ⋯ menu:** open in new tab, rename, move, bookmark, add property, find (`Ctrl+F`), replace (`Ctrl+H`), show in system explorer, reveal in file tree, delete. *Open to the right*, *Open in new window* and *Export to PDF* are disabled until N4.
- **Templates:** every file in the templates folder is a template. *Insert template* (`Ctrl+Alt+T`, the right-click menu or the palette) inserts it at the cursor and merges its properties into the note. Variables: `{{title}}`, `{{date}}`, `{{time}}`, `{{date:FORMAT}}`, `{{time:FORMAT}}` with moment-style tokens (`YYYY-MM-DD`, `dddd`, `Do`, `h:mm A`, `[text]`, ...). Month and weekday names exist in English, Russian and Ukrainian (month names in the nominative case).
- **Daily notes:** the ribbon button or `Ctrl+Alt+D` opens today's note and creates it if missing (folder, file name format and template in Settings).
- **Code files:** *New code file* asks for a language and creates a file with that extension; it opens with that language's highlighting and line numbers.
- Autosave one second after typing stops (a setting). Writes are atomic (temp file and rename). A file changed on disk while you have unsaved edits shows a notice with *Keep mine*, *Take theirs* or *Keep both*; nothing is overwritten silently.

### Search
Vault search (`Ctrl+Shift+F`) with operators: `"exact phrase"`, `-exclude`, `path:`, `file:`, `tag:`, `line:(two words)` (same line), `/regex/`, plus a match-case switch. Results are grouped by note with highlighted snippets; a click opens the note at the match. A search can be bookmarked. Right-click a folder → *Search in folder* pre-fills `path:`.
The quick switcher (`Ctrl+O`) opens a file by fuzzy name (and can create it); the command palette (`Ctrl+P`) lists every command with its hotkey.

### Bookmarks
Files, folders, headings (right-click in the outline) and searches, in groups, reorderable by dragging.

### Trash
Settings → Files and links: **system trash** (default), a **folder inside the vault** (default `.trash/`) or **delete permanently**. Delete asks for confirmation unless you tick "Don't ask again".

### Hotkeys
Every command is listed in Settings → Hotkeys: search by name, record a combination, conflicts are shown with a *Replace* choice, reset one or all. Defaults:

| Command | Hotkey |
|---|---|
| Quick switcher | `Ctrl+O` |
| Command palette | `Ctrl+P` |
| Search the vault | `Ctrl+Shift+F` |
| Settings | `Ctrl+,` |
| Today's note | `Ctrl+Alt+D` |
| New note | `Ctrl+N` |
| Rename | `F2` |
| Bookmark current file | `Ctrl+Shift+B` |
| Close tab / reopen closed tab | `Ctrl+W` / `Ctrl+Shift+T` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Back / forward | `Alt+←` / `Alt+→` |
| Left / right panel | `Ctrl+Alt+←` / `Ctrl+Alt+→` |
| Reading ⇄ editing | `Ctrl+E` |
| Find / replace in file | `Ctrl+F` / `Ctrl+H` |
| Bold / italic / strikethrough | `Ctrl+B` / `Ctrl+I` / `Ctrl+Shift+X` |
| Highlight / inline code | `Ctrl+Shift+H` / `` Ctrl+` `` |
| Insert link | `Ctrl+K` |
| Toggle checklist item | `Ctrl+L` |
| Insert template | `Ctrl+Alt+T` |
| Add file property | `Ctrl+;` |

`Ctrl+Shift+F` is the vault search, so find-and-replace in a file is `Ctrl+H`, as in Obsidian.

## Safety

- Every file operation goes through Rust and is confined to the opened vault: paths are canonicalised, `..`, absolute paths, drive letters and links or junctions that point outside the vault are refused (tested, including a junction escape). `.obsidian/` and `.notora/` are not reachable through the file API.
- Nothing is written outside the vault except the app's own config folder.
- No telemetry. The only network request is the update check (GitHub, switchable in Settings). Remote images in notes are not loaded.

## Performance

Measured on the release build, Windows 11, on the generated vaults of `scripts/gen-vault.mjs`; see `docs/PERFORMANCE.md` for the method and the numbers of the last run.

## Updates

The app checks the latest GitHub release a few seconds after start (switch it off in Settings) and has a *Check now* button. An update is handed to the NIMVORO launcher (`<launcher> --update notora`, found through `%APPDATA%\NIMVORO\launcher.json`, or `~/.config/NIMVORO/launcher.json` on Linux). Without the launcher, *Update* replaces the app by itself: it downloads the release archive, checks its SHA-256 against the digest GitHub publishes, swaps the files (the old ones become `*.old` and any failure rolls back) and restarts. Unsaved edits are written first.

## Build and test

Needs Node 22, Rust and, on Linux, the WebKitGTK development packages.

```bash
npm ci
npm test                                        # TypeScript: editor decorations, tree, tabs, properties, i18n
cargo test --manifest-path src-tauri/Cargo.toml # Rust: confinement, index, links, search, templates, watcher
npx tauri build --no-bundle                     # src-tauri/target/release/Notora(.exe)
```

Checks that run the real window with a throwaway data folder (`scripts/*.ps1`, Windows PowerShell):

```powershell
node scripts/gen-vault.mjs $env:TEMP\v10k 10000
powershell -File scripts\run-report.ps1 -Report selftest.json -AppArgs '--demo','--selftest'
powershell -File scripts\run-report.ps1 -Report typing.json -AppArgs '--vault',"$env:TEMP\v1k",'--bench','The long note.md'
powershell -File scripts\shot.ps1 -Out shot.png -AppArgs '--demo','--open','Welcome.md','--theme','dark'
```

`NOTORA_DATA_DIR` replaces the app config folder (the scripts set it to a temporary one). `--demo` opens a generated demo vault from that folder. The other switches are listed at the top of `src/dev/args.ts`.

### Layout of the code

| Where | What |
|---|---|
| `src-tauri/src/vault.rs` | confined file API, atomic writes, trash modes |
| `src-tauri/src/parse.rs`, `index.rs` | one pass over each note: links, headings, tags, tasks, frontmatter; Obsidian link resolution; backlinks |
| `src-tauri/src/links.rs` | rename and move with link rewriting |
| `src-tauri/src/search.rs` | search operators over the in-memory index |
| `src-tauri/src/template.rs` | moment-style dates, template variables, daily-note names |
| `src-tauri/src/watcher.rs`, `session.rs` | the file watcher and the open vault |
| `src/editor/` | CodeMirror 6: Obsidian syntax (`markdown.ts`), live preview and reading (`livePreview.ts`), widgets, completion |
| `src/state/` | stores (vault, workspace, tabs, documents), file operations (`ops.ts`), the command list (`commands.ts`) |
| `src/components/` | Svelte components |

## Support

If you find Notora useful, you can support its development: https://donatello.to/MicsGame (a QR code is in Settings → About).
