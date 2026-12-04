// Types shared between the Rust commands (src-tauri) and the UI.

export type Lang = 'en' | 'ru' | 'uk';
export type ThemeChoice = 'system' | 'light' | 'dark';
export type ViewMode = 'reading' | 'live' | 'source';

export interface Entry {
  path: string;
  dir: boolean;
  size: number;
  mtime: number;
}

export interface VaultInfo {
  name: string;
  root: string;
}

export interface IndexStats {
  notes: number;
  files: number;
  words: number;
  ms: number;
}

export interface Resolved {
  path: string | null;
  ambiguous: boolean;
}

export interface Backlink {
  source: string;
  line: number;
  context: string;
}

export interface Backlinks {
  linked: Backlink[];
  unlinked: Backlink[];
}

export interface TagCount {
  tag: string;
  count: number;
}

export interface AliasEntry {
  path: string;
  alias: string;
}

export interface PropertyInfo {
  name: string;
  count: number;
  kind: string;
}

export interface Heading {
  level: number;
  text: string;
  line: number;
}

export interface NoteInfo {
  headings: Heading[];
  blocks: string[];
  tags: string[];
}

export interface Hit {
  line: number;
  text: string;
  ranges: [number, number][];
}

export interface FileResult {
  path: string;
  nameMatch: boolean;
  count: number;
  hits: Hit[];
}

export interface SearchResult {
  files: FileResult[];
  totalFiles: number;
  totalMatches: number;
  truncated: boolean;
  ms: number;
  error: string | null;
}

export interface MoveReport {
  files: number;
  links: number;
}

export interface Inserted {
  frontmatter: string | null;
  body: string;
}

export type TrashMode = 'system' | 'folder' | 'permanent';
export type LinkFormat = 'shortest' | 'relative' | 'absolute';

export interface UpdatePhase {
  phase: 'idle' | 'downloading' | 'verifying' | 'installing' | 'restarting' | 'failed';
  done: number;
  total: number;
  error: string | null;
}

export interface InitData {
  config: string | null;
  markerLanguage: string | null;
  version: string;
  args: string[];
  dataDir: string;
  autoUpdate: boolean;
  startupMs: number;
}

export interface RecentVault {
  path: string;
  name: string;
  opened: number;
}

/** App-wide settings (config.json in the app config folder). */
export interface AppConfig {
  language?: Lang;
  theme: ThemeChoice;
  startup: 'last' | 'welcome';
  checkUpdates: boolean;
  recent: RecentVault[];
  lastVault: string | null;
  /** command id -> key combos; a missing id uses the default, an empty list means "unbound". */
  hotkeys: Record<string, string[]>;
}

/** Per-vault settings (`.notora/settings.json`). */
export interface VaultSettings {
  defaultMode: ViewMode;
  fontFamily: string;
  fontSize: number;
  lineWidth: number;
  monoSource: boolean;
  spellcheck: boolean;
  /** Auto-close brackets and quotes. */
  autoPairBrackets: boolean;
  /** Auto-close Markdown syntax (backticks, $, **, ==, ~~). */
  autoPairMarkdown: boolean;
  autosaveMs: number;
  linkFormat: LinkFormat;
  updateLinksOnRename: boolean;
  newNoteFolder: 'root' | 'current' | 'fixed';
  newNoteFixed: string;
  unresolvedFolder: 'same' | 'root' | 'fixed';
  attachmentsFolder: string;
  excludedFolders: string[];
  trashMode: TrashMode;
  trashFolder: string;
  confirmDelete: boolean;
  dailyFolder: string;
  dailyFormat: string;
  dailyTemplate: string;
  templatesFolder: string;
  templateDateFormat: string;
  templateTimeFormat: string;
  /** Open the start page in a tab when a vault opens. */
  startOnOpen: boolean;
  /** Canvas: show the grid in new drawings. */
  canvasGrid: boolean;
  /** Canvas: export PNG and SVG with a background. */
  canvasExportBackground: boolean;
  /** Canvas: export scale, `1` or `2`. */
  canvasExportScale: string;
  /** Board: snap cards to a 20 px grid. */
  boardSnap: boolean;
  /** Board: colour of new cards, `''` for none or a preset `1` to `6`. */
  boardDefaultColor: string;
  /** First day of the week in the calendar. */
  weekStart: 'monday' | 'sunday';
  weeklyFormat: string;
  weeklyFolder: string;
  weeklyTemplate: string;
  /** A second, muted dot on days when a note was changed. */
  calendarModified: boolean;
}

export interface Bookmark {
  id: string;
  type: 'file' | 'folder' | 'heading' | 'search' | 'group';
  title: string;
  path?: string;
  heading?: string;
  query?: string;
  children?: Bookmark[];
}

export type TabKind = 'note' | 'code' | 'image' | 'pdf' | 'other' | 'base' | 'start' | 'canvas' | 'board';

export interface TabState {
  id: string;
  path: string;
  kind: TabKind;
  pinned: boolean;
  mode: ViewMode;
  /** Visited paths of this tab (back and forward). */
  history: string[];
  pos: number;
  /** Vertical scroll position to restore. */
  scroll: number;
  /** Selection head to restore. */
  cursor: number;
  /** A base tab showing its YAML text instead of the table. */
  text?: boolean;
}

export interface WorkspaceState {
  tabs: TabState[];
  active: string | null;
  /** The split-view tree (see `state/panes.svelte.ts`). */
  layout?: unknown;
  activeLeaf?: string;
  leftOpen: boolean;
  rightOpen: boolean;
  leftWidth: number;
  rightWidth: number;
  leftTab: 'files' | 'bookmarks';
  rightTab: 'outline' | 'backlinks' | 'tags' | 'calendar';
  expanded: string[];
}

// ───────────── Dataview, Bases, start page ─────────────

/** A query value as the engine sends it: plain JSON, or an object tagged with `t`. */
export type QVal = null | boolean | number | string | QVal[] | { t: 'link'; path: string; name: string; exists: boolean } | { t: 'date' | 'dur'; v: string } | { t: 'obj'; v: Record<string, QVal> } | { t: 'task'; path: string; line: number; text: string; status: string; completed: boolean };

export interface QueryError {
  message: string;
  pos: number;
  line: number;
  col: number;
}

export interface QueryOut {
  kind: 'table' | 'list' | 'task' | 'calendar' | 'error';
  headers: string[];
  rows: QVal[][];
  groups: { key: QVal; tasks: QVal[] }[] | null;
  total: number;
  ms: number;
  error: QueryError | null;
  touched: string[];
  touchedAll: boolean;
}

export interface BaseColumn {
  id: string;
  name: string;
  editable: boolean;
}

export interface BaseRow {
  path: string;
  cells: QVal[];
  raw: unknown[];
}

export interface BaseOut {
  views: { name: string; type: string }[];
  view: number;
  columns: BaseColumn[];
  rows: BaseRow[];
  total: number;
  ms: number;
  error: string | null;
}

export interface StartStats {
  notes: number;
  words: number;
  recent: { path: string; time: number }[];
  topTags: [string, number][];
  orphanCount: number;
  orphans: string[];
  unresolvedCount: number;
  unresolved: { source: string; target: string }[];
  tasksOpen: number;
  tasksDue: { path: string; line: number; text: string; due: string; overdue: boolean }[];
  createdWeek: number;
  createdRecent: { path: string; time: number }[];
  ms: number;
}

export type WidgetType = 'stats' | 'today' | 'recent' | 'heatmap' | 'tags' | 'orphans' | 'unresolved' | 'tasks' | 'created' | 'random' | 'pinned';

export interface WidgetState {
  id: string;
  type: WidgetType;
  /** Width in columns of the 3-column grid. */
  size: 1 | 2 | 3;
}

export interface StartLayout {
  widgets: WidgetState[];
}

/** `.notora/stats.json`: words added per day, and the word count last seen per note. */
export interface WritingStats {
  days: Record<string, number>;
  words: Record<string, number>;
}

// ───────────── Google Drive sync (src-tauri/src/gsync) ─────────────

export interface SyncConfig {
  /** `off`, `15m`, `1h`, `6h` or `1d`. */
  interval: string;
  excludes: string[];
}

export interface SyncProgress {
  phase: string;
  done: number;
  total: number;
  bytesDone: number;
  current: string;
}

export interface SyncInfo {
  available: boolean;
  mock: boolean;
  connected: boolean;
  account: string;
  reauth: boolean;
  connecting: boolean;
  running: boolean;
  progress: SyncProgress | null;
  offline: boolean;
  lastError: string;
  vaultOpen: boolean;
  vaultEmpty: boolean;
  vaultName: string;
  hasState: boolean;
  lastSync: number;
  lastStatus: string;
  nextDue: number;
  config: SyncConfig;
}

export interface SyncDetail {
  kind: string;
  path: string;
  note: string;
}

export interface SyncReport {
  id: number;
  started: number;
  finished: number;
  trigger: string;
  mode: string;
  status: string;
  uploaded: number;
  downloaded: number;
  deleted: number;
  conflicts: number;
  errors: number;
  bytesUp: number;
  bytesDown: number;
  details: SyncDetail[];
  conflictFiles: string[];
  /** Files a sync did not move to the Drive trash yet, waiting for the user's yes. */
  pendingDeletes: string[];
  replaced: number;
  plannedDownloads: number;
  plannedReplaces: number;
  replaceFiles: string[];
}

export interface RemoteVault {
  id: string;
  name: string;
  files: number;
  updated: number;
}
