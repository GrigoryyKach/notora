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

export type TabKind = 'note' | 'code' | 'image' | 'pdf' | 'other';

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
}

export interface WorkspaceState {
  tabs: TabState[];
  active: string | null;
  leftOpen: boolean;
  rightOpen: boolean;
  leftWidth: number;
  rightWidth: number;
  leftTab: 'files' | 'bookmarks';
  rightTab: 'outline' | 'backlinks' | 'tags';
  expanded: string[];
}
