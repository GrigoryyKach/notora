# Notora

A fast Markdown workspace, part of the NIMVORO utility suite. Notes are plain `.md` files in a folder you choose (a "vault"). Notora opens an existing Obsidian vault too and never changes its `.obsidian` folder.
Tauri 2: a Rust core (files, index, search, link updates, watcher) and a Svelte 5 + CodeMirror 6 interface on the system web view. One executable, no telemetry, fully offline.

Version 1.0.0. Website: <https://grigoryykach.github.io/notora/>. Privacy policy: <https://grigoryykach.github.io/notora/privacy/>.

![Notora: live preview, file tree and the right panel](assets/screenshots/1.png)

## What is in it

| Area | In short |
|---|---|
| Editor | Reading, live preview and source modes; Obsidian syntax; properties table; templates; daily notes; atomic autosave |
| Links | Wiki links with aliases, headings and blocks; backlinks, outline, tags; renaming a note updates every link |
| Dataview | A from-scratch query engine for `dataview` blocks (TABLE, LIST, TASK, CALENDAR), no scripts |
| Bases | `.base` database views (table and cards) with formulas and cell editing |
| Start page | A dashboard of widgets: counts, heat map, recent notes, tasks, tags |
| Canvas and boards | Excalidraw drawings (`.excalidraw`) and JSON Canvas boards (`.canvas`) with mind-map mode |
| Calendar | A month grid that opens daily and weekly notes |
| PDF | Export a note to PDF with real, selectable text (Windows) |
| Split view and windows | Nested panes, drag tabs between them, extra windows on the same vault |
| Sync | Optional two-way backup with your own Google Drive, conflicts keep both versions |

## Obsidian compatibility

- **Read, never touched:** an existing Obsidian vault opens as it is. Notora reads the notes, `.canvas` boards, `.base` files, `.excalidraw` drawings and Excalidraw notes (`.excalidraw.md`, read-only), and it never writes to the `.obsidian` folder. Its own settings live in `<vault>/.notora/`.
- **Same formats:** plain Markdown, `[[wiki links]]`, frontmatter, callouts, embeds and tags as Obsidian writes them; JSON Canvas 1.0 boards and Obsidian's `.base` YAML. Unknown fields in a board are kept byte for byte.
- **Not supported:** Obsidian plugins and themes, and **DataviewJS** (`dataviewjs` blocks and `$=` inline code). Running the JavaScript inside notes is a security risk, so Notora does not run any script from a note; those blocks stay as plain code. Dataview queries (DQL) are supported, see below for the differences.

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
- **Obsidian syntax:** CommonMark and GFM (tables, task lists, strikethrough, autolinks), `[[wiki links]]` with aliases, `#headings` and `#^blocks`, `![[embeds]]` of notes and images (`|300` sets the width), `#tags` (nested `#a/b`), `==highlight==`, `%%comments%%`, callouts (`> [!note] Title`, foldable with `+` and `-`), footnotes, math (`$…$`, `$$…$$`, KaTeX), code blocks with syntax highlighting, frontmatter. ```mermaid blocks are drawn as diagrams (see below).
- **Links:** click opens, Ctrl+click opens in a new tab, a missing note shows as unresolved and a click creates it (folder in Settings). Typing `[[` completes notes, aliases, headings (`[[Note#`) and blocks (`[[Note#^`); typing `#` completes tags. Ctrl-hover shows a preview.
- **Properties:** an editable table above the note for the frontmatter, with types text, list, number, checkbox, date, datetime, tags and aliases. A type is remembered vault-wide per property name. Comments and key order in the YAML are kept. Source mode shows the raw YAML.
- **The big title** is the file name; click to rename. Renaming updates every link in the vault (aliases, headings, blocks and embeds stay intact) after a confirmation that shows the count. Invalid characters are refused with a hint.
- **The ⋯ menu:** open in new tab, rename, move, bookmark, add property, find (`Ctrl+F`), replace (`Ctrl+H`), show in system explorer, reveal in file tree, delete. *Open to the right*, *Open below*, *Open in new window* and *Export to PDF* are in this menu too.
- **Templates:** every file in the templates folder is a template. *Insert template* (`Ctrl+Alt+T`, the right-click menu or the palette) inserts it at the cursor and merges its properties into the note. Variables: `{{title}}`, `{{date}}`, `{{time}}`, `{{date:FORMAT}}`, `{{time:FORMAT}}` with moment-style tokens (`YYYY-MM-DD`, `dddd`, `Do`, `h:mm A`, `[text]`, ...). Month and weekday names exist in English, Russian and Ukrainian (month names in the nominative case).
- **Daily notes:** the ribbon button or `Ctrl+Alt+D` opens today's note and creates it if missing (folder, file name format and template in Settings).
- **Code files:** *New code file* asks for a language and creates a file with that extension; it opens with that language's highlighting and line numbers.
- Autosave one second after typing stops (a setting). Writes are atomic (temp file and rename). A file changed on disk while you have unsaved edits shows a notice with *Keep mine*, *Take theirs* or *Keep both*; nothing is overwritten silently.

### Search
Vault search (`Ctrl+Shift+F`) with operators: `"exact phrase"`, `-exclude`, `path:`, `file:`, `tag:`, `line:(two words)` (same line), `/regex/`, plus a match-case switch. Results are grouped by note with highlighted snippets; a click opens the note at the match. A search can be bookmarked. Right-click a folder → *Search in folder* pre-fills `path:`.
The quick switcher (`Ctrl+O`) opens a file by fuzzy name (and can create it); the command palette (`Ctrl+P`) lists every command with its hotkey.

### Dataview (built in)

Write a query in a code block with the language `dataview`. In live preview and reading mode the block is drawn as its result (a table, a list, tasks or a calendar); put the cursor in it to edit the query. Results update by themselves, after a short pause, when a note the query read from changes or a note is created or deleted. Tasks in a result can be ticked in place: the checkbox is written to the note (through the open editor when the note is open).

````
```dataview
TABLE status, due AS "Due", owner
FROM "Projects"
WHERE status != "done"
SORT due ASC
```
````

**Supported DQL.** The query engine is written from scratch in Rust on top of the index and never runs any script.

- Query types: `TABLE [WITHOUT ID]`, `LIST [WITHOUT ID] [expr]`, `TASK`, `CALENDAR expr`.
- `FROM`: `#tag` (nested tags match their parent), `"folder"` or `"folder/Note.md"`, `[[Note]]` (notes that link to it), `outgoing([[Note]])`, `-source`, `and`, `or`, parentheses.
- Clauses, in any order and repeated: `WHERE`, `SORT expr [ASC|DESC], ...`, `GROUP BY expr [AS name]` (rows get `key` and `rows`; groups come out sorted), `FLATTEN expr [AS name]`, `LIMIT n`.
- Fields: every frontmatter property and inline field (`key:: value` on a line, or `[key:: value]` / `(key:: value)` inside text; a key with spaces is reached as `favourite-color`), and the implicit `file.name`, `path`, `folder`, `ext`, `size`, `ctime`, `mtime`, `cday`, `mday`, `link`, `tags`, `etags`, `aliases`, `inlinks`, `outlinks`, `tasks`, `day`, `starred`. Task rows also have `text`, `completed`, `checked`, `status`, `line` and the inline fields of the task (`[due:: 2026-12-01]`). `this` is the note that holds the query; frontmatter links and dates are real links and dates (`owner.age`, `joined.year`).
- Expressions: numbers, strings, booleans, `null`, lists `[1, 2]`, objects, indexing `a[0]` and `a["key"]`, `.field` (also over lists), the operators `+ - * / % = != < > <= >= and or !`, date and duration arithmetic (`date(today) - file.cday`, `file.mtime + dur("1 week")`), and lambdas `(x) => x > 1`.
- Functions: `length contains icontains econtains containsword startswith endswith lower upper trim replace regextest regexmatch regexreplace split join substring slice truncate round floor ceil trunc abs min max sum product average reverse sort unique nonnull flat filter map any all none list typeof choice default isnull number string link date dur striptime dateformat object extract`. `date()` takes ISO text or `today now tomorrow yesterday sow eow som eom soy eoy`.
- Inline queries: `` `= expr` `` inside a sentence shows the value of the expression for the current note.
- Errors: a query that does not parse is drawn as a message with the line and column and a caret under the mistake. It never breaks the editor.

**Differences from the Dataview plugin.**

- **No DataviewJS** (`dataviewjs` blocks and `` `$= ...` `` inline JavaScript). Running notes' JavaScript is a security risk, so Notora does not do it; those blocks stay as plain code and an inline `$=` shows a short note.
- `<`, `>`, `<=` and `>=` with a missing value are false, so `WHERE due < date(today)` does not match notes that have no `due` (Dataview ranks a missing value lowest and matches them).
- Not supported: `csv()` sources, `file.lists`, list items as rows (`FROM` always lists notes; `TASK` lists tasks), the `dv.` API and DataviewJS. Dates are shown in ISO form (`2026-12-01`), not in the long locale format.
- Results come out sorted by note path unless you `SORT`.

### Bases (built in)

A `.base` file is a database view over your notes, in Obsidian's YAML format. Create one with *New base* in the file or folder menu (or the New file button); it opens as a table with a view switcher, a row filter and sortable headers. Table rows are drawn virtually, so a base with 10,000 notes scrolls smoothly.

```yaml
filters:
  and:
    - file.folder == "Projects"
formulas:
  budget_k: if(budget, round(budget / 1000, 1), "")
properties:
  formula.budget_k:
    displayName: Budget (k)
views:
  - type: table          # or: cards
    name: All projects
    order: [file.name, status, due, formula.budget_k]
    sort:
      - property: due
        direction: ASC
    limit: 100
```

- `filters` (base-wide and per view): strings, or `and` / `or` / `not` lists of them. The expression language is the one of Dataview above, plus `==`, `&&`, `||` and method calls such as `file.hasTag("x")`, `file.inFolder("Projects")`, `file.hasLink("Note")` and `file.name.contains("a")`.
- `formulas`: named expressions, used as `formula.name`; formulas may use other formulas.
- `properties`: `displayName` per column. Columns are `file.*`, `formula.*` and frontmatter properties (with or without `note.`).
- Views: `table` and `cards`, each with `name`, `filters`, `order`, `sort` and `limit`. Other view types show a clear message.
- **Editing cells.** Double-click a frontmatter cell (a checkbox cell toggles on click). The value is written to the note's frontmatter with the code behind the properties table: key order and comments are kept and no other key changes; the value keeps the type of the old one (number, checkbox, list, text). `Ctrl+Z` in the base undoes the last cell edits, and refuses when the note has changed since. File and formula columns are read-only.
- An invalid base shows an error view with the reason and a button that opens the YAML as text. *Edit as text* is also always in the toolbar.

### Canvas (drawings)

A `.excalidraw` file opens as a drawing board powered by [Excalidraw](https://github.com/excalidraw/excalidraw) (MIT). *New canvas* is in the file and folder menus, the ribbon and the command palette. The files are plain Excalidraw JSON and open in any Excalidraw too.

- **Lazy and offline.** React and Excalidraw are one separate chunk, fetched from the app itself the first time a drawing opens; with no drawing open they cost nothing. Its fonts are bundled (`/excalidraw-assets`), the CDN fallback inside the library is rewritten at build time, and the library browser, collaboration, sharing and the AI features are not in the app. There are no network requests, and the self-test checks that none was made.
- **Theme and language** follow the app (light or dark; English, Russian, Ukrainian). The grid and the export defaults are in Settings → Canvas.
- **Saving.** Autosave on the same delay as notes, through the vault API with atomic writes; a change on disk replaces the drawing.
- **Links.** *Link to note* attaches `[[Note]]` to the selected element; Ctrl+click on the element opens the note. *Embed a note* puts the rendered note on the canvas as a scrollable card, and dropping a note from the file tree does the same. *Insert image* adds an image from the vault. An image pasted or dropped into the drawing is stored inside the `.excalidraw` file, as Excalidraw does.
- **Export.** PNG (1x or 2x) and SVG, with or without background, written next to the drawing in the vault.
- **In notes.** `![[drawing.excalidraw]]` shows a still SVG picture of the drawing; the title opens it.
- **Obsidian Excalidraw (`.excalidraw.md`).** Notora reads those notes, both the `compressed-json` and the plain `json` form, and shows them **read-only** with a *Save as .excalidraw* button. It does not write them back: the plugin's note carries its own text-element ids, embedded-file links and settings, and a rewrite that dropped any of them would damage the drawing in Obsidian. A copy as `.excalidraw` is always safe.
- **Licences.** Excalidraw and React are MIT. The bundled fonts (Excalifont, Virgil, Cascadia Code, Nunito, Liberation Sans, Lilita One, Comic Shanns) are under the SIL Open Font License or compatible free licences; the CJK font Xiaolai is not bundled, so Chinese text uses a system font.
- **Index.** Drawings and boards are in the quick switcher and in vault search (their text counts), and links from them show as backlinks of the notes they point at. Renaming a note updates the `file` references in boards in place (drawings keep their `[[links]]` as written).

### Board (JSON Canvas)

A `.canvas` file opens as a board of cards, drawn by Notora itself (SVG for the edges, DOM for the cards, pan and zoom). The format is the open [JSON Canvas 1.0](https://jsoncanvas.org/) used by Obsidian, so boards go both ways. Fields Notora does not know are kept untouched: a board that is opened and saved without edits is byte for byte the same file.

- **Cards:** text (edited inline in the live-preview editor), note and image cards (a note card shows the rendered note and scrolls), link cards (the address as a card; no page is fetched), and groups. Create them by double-click on the board, from the toolbar, or by dragging notes and images from the file tree. A group moves with the cards inside it.
- **Edges** go from a side of one card to a side of another, with labels, arrow ends and colours; drag from the dots on a selected card, and release on empty ground to make a new card there. The six preset colours and any `#hex` colour work.
- **Selecting and arranging:** click, Shift/Ctrl+click, Shift+drag for a rectangle, `Ctrl+A`, resize handles, snap to a 20 px grid (Settings → Board), align and distribute, copy, paste, duplicate (`Ctrl+D`), undo and redo (`Ctrl+Z`, `Ctrl+Y`), delete.
- **Mind map:** with a card selected, `Tab` adds a child, `Enter` adds a sibling (while typing in a card too; `Shift+Enter` is a new line, `Esc` ends the edit), `Shift+Tab` goes to the parent, the arrow keys move to the connected card in that direction, `F2` edits. *Mind map* in the toolbar arranges everything below the selected card as a tree to the right (*Both sides* alternates), animated and without overlaps.
- **Index.** File cards and wiki links in card text count as backlinks, and the text of cards and labels is searchable.
- At a low zoom the board draws plain boxes with titles, and only cards near the view are in the DOM; with 500 cards panning and zooming stay at 60 frames per second (see `docs/PERFORMANCE.md`).

### Calendar

The calendar is the fourth tab of the right panel. A month grid with ISO week numbers, previous and next month, and *Today*.

- **A click on a day** opens that day's note, or creates it from the daily-note settings (folder, name format, template). **A click on a week number** does the same for the weekly note, which has its own folder, format (default `gggg-[W]ww`, giving `2026-W49`) and template in Settings → Daily notes.
- **Dots:** a dot marks a day that has a daily note. A second, muted dot marks days when any note was changed (the file's modified time; a setting). The tooltip of a day shows the first line of its note.
- The first day of the week is a setting (Monday by default). Week numbers are ISO weeks either way.
- Month names follow the language, in the right case: "ноябрь 2026" as a title, "30 ноября" in a date. The same holds for note names: `D MMMM YYYY` gives "30 ноября 2026" in Russian and "30 листопада 2026" in Ukrainian, and the tokens `gggg`, `GGGG`, `ww` and `w` are available in every date format.

### Export to PDF

*Export to PDF* is in the ⋯ menu, the file's context menu and the command palette. A dialog asks for paper (A4, Letter, A5), orientation, margins (none, narrow, normal, wide), page numbers, the title at the top, and the scale; then the system *Save* dialog asks where to put it (the one place Notora writes outside the vault, because you choose it).

- **How it works.** The note is drawn the way reading mode draws it, in the **light theme whatever theme the app has** (callouts, tables, code with highlighting, math, embedded notes and images, Dataview results, canvas embeds as SVG, Mermaid diagrams), and the web view prints it: on Windows through WebView2's own `PrintToPdf`, the same engine as Edge's "Save as PDF". The text stays text (real fonts, selectable, searchable), pages break between table rows, code lines and images rather than through them, and the page numbers and the title are CSS page margin boxes.
- **Long notes** are drawn and printed in pieces (cut at blank lines outside code, math and tables), so there is no length limit: a 9,750-line test note prints as 206 pages and ends with its last line. Code blocks print without fence lines, with their indentation and colours.
- **Linux.** The command is in place but returns "not available". WebKitGTK can print to a file through GTK's print operation, but it does not support CSS page margin boxes, so the page numbers and the title would silently be missing, and the Linux code could only be compiled by CI, not run or checked here. The menu entry says so instead of producing a worse PDF.

### Split view and windows

- **Open to the right / Open below** in the file menu, the tab menu, the ⋯ menu and the palette; **Alt+click** a file in the tree opens it to the right (Alt+Shift+click below). Panes nest, and the dividers between them drag (or use the arrow keys when a divider has the focus).
- **Drag a tab** to the edge of a pane to split it, to the middle to move it there, or onto another pane's tab bar. Every pane has its own tab bar, history and mode; the pane that has the focus has the accent line on top and is the one commands act on. Closing the last tab of a pane closes the pane.
- **The same file can be open in two panes**; an edit in one appears in the other at once (they share one document).
- The layout is saved per vault and comes back when the vault opens.
- **Open in new window** (tab menu, palette) opens a second window on the same vault. It shares the one index and watcher (it does not index again), starts without side panels, and keeps its own layout. Edits show in the other window after the autosave (about a second). Closing the main window saves and closes all windows.

### Mermaid

A fenced block with the language `mermaid` is drawn as a diagram in live preview and reading mode (put the cursor in it to edit the text). Mermaid loads on the first diagram, never at start-up, draws SVG from the text and makes no network request. Diagrams use the app's theme (a theme change shows in diagrams drawn afterwards), and a mistake in the text shows the error in the block.

### Find and replace

`Ctrl+F` and `Ctrl+H` open a bar in the editor with **match case**, **whole word**, **regular expression**, a **match count** ("3 of 12"), previous and next, **replace** and **replace all**; an invalid pattern is marked. Vault search has the same toggles (whole word, regular expression) next to match case; they rewrite plain terms into the `/regex/` form and leave `path:`, `tag:`, `file:`, `line:`, exclusions and quoted phrases alone.

### Start page

A dashboard tab that opens with the vault (Settings → Start page switches that off). Widgets: note and word counts, today's note, a random note, a writing heat map and streak, recently edited notes, notes created this week, open and due tasks, top tags, orphan notes, unresolved links and pinned notes (your file bookmarks). **Edit** adds, removes, drags to reorder and resizes (1 to 3 of 3 columns) the widgets; Settings → Start page has the same controls. The layout is saved per vault in `.notora/startpage.json`.
The heat map counts the **words added per day**. A small per-vault file, `.notora/stats.json`, is updated when a note is saved in Notora: the words that were not in the note when it was opened or last saved count for that day (deleting does not subtract). It does not use git or file times.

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

## Sync with Google Drive

Settings, Sync. Your files go directly from this computer to your own Google Drive. They never pass through any other server, and you can disconnect at any time.

- Sign in uses your browser (loopback redirect, PKCE) and the narrow `drive.file` scope: Notora sees only the files it created. Tokens are kept in the system keychain (Windows Credential Manager; `secret-tool` on Linux), never in a file or a log.
- Each vault goes to `Notora/<vault name>` in your Drive. Changes are detected by content hash locally and by the Drive changes feed remotely, so a quiet run is cheap. Runs happen on **Back up now**, on a chosen interval (after the first manual backup) and briefly on close.
- Never synced: `.trash`, `.git`, the per-device layout and sync state files, temp files, symlinks, and your own **Do not sync** patterns.
- Conflicts never lose text: the Drive version is saved next to the note as `Name (conflict YYYY-MM-DD HHmm from Drive).ext`. A delete on one side never beats an edit on the other. Deletes go to the Drive trash or your local trash mode.
- **Restore from Drive** fills an empty vault, settings included.
- **Restore from Drive** is pull-only: it never changes anything on Drive. It downloads what is missing and replaces a changed note with the Drive version (your version goes to the trash first), with a summary and a *Keep my changed files* option before it runs. A normal backup that would trash many Drive files asks first.
- Builds need a Google OAuth client (type Desktop app, scope `drive.file`). It is compiled in from two environment variables set at build time, `NOTORA_GOOGLE_CLIENT_ID` and `NOTORA_GOOGLE_CLIENT_SECRET`. Without them the build works and the Sync section says it is not available.
- HTTPS runs in process (`ureq` with rustls), with no helper program. See `docs/SYNC-CHECKLIST.md` for the live check. Tests use a local mock Drive server.

## Safety

- Every file operation goes through Rust and is confined to the opened vault: paths are canonicalised, `..`, absolute paths, drive letters and links or junctions that point outside the vault are refused (tested, including a junction escape). `.obsidian/` and `.notora/` are not reachable through the file API.
- Nothing is written outside the vault except the app's own config folder.
- No telemetry. Network use is limited to the update check (GitHub, switchable in Settings) and, only if you turn it on, Google Drive sync. Remote images in notes are not loaded.

## Privacy

Notora has no server, no account system and no analytics. Your notes stay in the folder you choose. It talks to the network in two cases only: the update check against GitHub releases, and Google Drive sync if you turn it on. Sync uses the `drive.file` scope, so Notora can see only the files it created; files go directly between this computer and your own Drive, sign-in tokens are kept in the system keychain on this computer, and disconnecting revokes the access. Nothing is sent to the author or to any third party. The full policy: <https://grigoryykach.github.io/notora/privacy/>.

Notora's use and transfer of information received from Google APIs will adhere to the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.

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

**Release builds on GitHub.** `.github/workflows/release.yml` builds Windows (MSVC) and `ubuntu-22.04` and publishes both archives on a `v*` tag. Set two **repository secrets** so the release has Google sign-in: `NOTORA_GOOGLE_CLIENT_ID` and `NOTORA_GOOGLE_CLIENT_SECRET`. They reach only the two build steps. If a secret is missing the build still succeeds, without Google sign-in.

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

If you find Notora useful, you can support its development: <https://donatello.to/MicsGame>. A QR code is in Settings → About.

<img src="assets/support-qr.png" alt="QR code for https://donatello.to/MicsGame" width="140">

## Licence

MIT, see [LICENSE](LICENSE). Third-party licences: Excalidraw and React are MIT; the bundled fonts (Excalifont, Virgil, Cascadia Code, Nunito, Liberation Sans, Lilita One, Comic Shanns, IBM Plex) are under the SIL Open Font License or compatible free licences. Interface icons are from [Lucide](https://lucide.dev) (ISC, see [third_party/LUCIDE-LICENSE.txt](third_party/LUCIDE-LICENSE.txt)).
