// Thin typed wrappers over the Tauri commands (src-tauri/src/lib.rs). Components never call `invoke` directly,
// so tests can replace this one module.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AliasEntry, Backlinks, Entry, IndexStats, InitData, Inserted, LinkFormat, MoveReport, NoteInfo, PropertyInfo, Resolved, SearchResult,
  TagCount, TrashMode, UpdatePhase, VaultInfo, QueryOut, BaseOut, StartStats, SyncInfo, SyncConfig, SyncReport, RemoteVault,
} from './types';

export interface PdfOptions {
  widthIn: number;
  heightIn: number;
  /** Top, right, bottom, left in inches. */
  marginsIn: [number, number, number, number];
  scale: number;
}

export const REPO = 'GrigoryyKach/notora';

export interface DailyArgs {
  /** `YYYY-MM-DD` of the day; today when missing. */
  date?: string;
  folder: string;
  format: string;
  template: string;
  dateFormat: string;
  timeFormat: string;
  lang: string;
}

export const api = {
  init: () => invoke<InitData>('init_state'),
  saveConfig: (text: string) => invoke<void>('save_config', { text }),
  writeReport: (name: string, text: string) => invoke<void>('write_report', { name, text }),
  showWindow: () => invoke<void>('show_window'),
  demoVault: () => invoke<string>('demo_vault'),
  exit: () => invoke<void>('exit_app'),
  openUrl: (url: string) => invoke<void>('open_url', { url }),
  openLink: (url: string) => invoke<void>('open_link', { url }),

  vaultOpen: (path: string, excluded: string[]) => invoke<VaultInfo>('vault_open', { path, excluded }),
  vaultCreate: (path: string) => invoke<VaultInfo>('vault_create', { path }),
  vaultClose: () => invoke<void>('vault_close'),
  list: () => invoke<Entry[]>('vault_list'),
  read: (path: string) => invoke<{ text: string; mtime: number }>('vault_read', { path }),
  readBytes: async (path: string): Promise<Uint8Array> => new Uint8Array(await invoke<ArrayBuffer>('vault_read_bytes', { path })),
  write: (path: string, text: string) => invoke<number>('vault_write', { path, text }),
  writeBytes: (path: string, bytes: number[]) => invoke<void>('vault_write_bytes', { path, bytes }),
  createFile: (path: string, content: string) => invoke<void>('vault_create_file', { path, content }),
  createDir: (path: string) => invoke<void>('vault_create_dir', { path }),
  newUnique: (dir: string, base: string, ext: string, content: string) => invoke<string>('vault_new_unique', { dir, base, ext, content }),
  exists: (path: string) => invoke<boolean>('vault_exists', { path }),
  move: (from: string, to: string, updateLinks: boolean, linkFormat: LinkFormat) => invoke<MoveReport>('vault_move', { from, to, updateLinks, linkFormat }),
  movePreview: (from: string, to: string, linkFormat: LinkFormat) => invoke<MoveReport>('vault_move_preview', { from, to, linkFormat }),
  copy: (path: string) => invoke<string>('vault_copy', { path }),
  remove: (paths: string[], mode: TrashMode, trashFolder: string) => invoke<void>('vault_delete', { paths, mode, trashFolder }),
  stateRead: (name: string) => invoke<string | null>('vault_state_read', { name }),
  stateWrite: (name: string, text: string) => invoke<void>('vault_state_write', { name, text }),
  reveal: (path: string) => invoke<void>('reveal', { path }),
  openExternal: (path: string) => invoke<void>('vault_open_external', { path }),

  resolve: (target: string, from: string) => invoke<Resolved>('index_resolve', { target, from }),
  backlinks: (path: string) => invoke<Backlinks>('index_backlinks', { path }),
  tags: () => invoke<TagCount[]>('index_tags'),
  aliases: () => invoke<AliasEntry[]>('index_aliases'),
  properties: () => invoke<PropertyInfo[]>('index_properties'),
  noteInfo: (path: string) => invoke<NoteInfo>('index_note_info', { path }),
  setExcluded: (excluded: string[]) => invoke<void>('index_set_excluded', { excluded }),
  indexStats: () => invoke<IndexStats>('index_stats'),
  search: (query: string, matchCase: boolean) => invoke<SearchResult>('vault_search', { query, options: { matchCase, limit: 200 } }),

  templateInsert: (template: string, noteText: string, title: string, dateFormat: string, timeFormat: string, lang: string) =>
    invoke<Inserted>('template_insert', { template, noteText, title, args: { dateFormat, timeFormat, lang } }),
  dailyOpen: (args: DailyArgs) => invoke<{ path: string; created: boolean }>('daily_open', { args }),
  formatDates: (format: string, lang: string, dates: string[]) => invoke<string[]>('format_dates', { format, lang, dates }),
  vaultCurrent: () => invoke<VaultInfo | null>('vault_current'),
  openWindow: (open: string | null, probe = false) => invoke<string>('open_window', { open, probe }),
  windowCount: () => invoke<number>('window_count'),
  pdfExport: (path: string, opts: PdfOptions) => invoke<void>('pdf_export', { path, opts }),
  pdfInfo: (path: string) => invoke<{ pages: number; bytes: number; text: string; lastText: string }>('pdf_info', { path }),
  formatDate: (format: string, lang: string) => invoke<string>('format_date', { format, lang }),

  dqlRun: (query: string, thisPath: string) => invoke<QueryOut>('dql_run', { query, this: thisPath }),
  dqlInline: (expr: string, thisPath: string) => invoke<{ ok: boolean; value?: unknown; error?: { message: string } }>('dql_inline', { expr, this: thisPath }),
  baseRun: (path: string, view: number) => invoke<BaseOut>('base_run', { path, view }),
  startStats: () => invoke<StartStats>('start_stats'),

  checkUpdate: () => invoke<{ tag: string; url: string } | null>('check_update'),
  applyUpdate: () => invoke<'launcher' | 'self' | 'page'>('apply_update'),
  updatePhase: () => invoke<UpdatePhase>('update_phase'),
  syncInfo: () => invoke<SyncInfo>('sync_info'),
  syncConnect: (lang: string) => invoke<string>('sync_connect', { lang }),
  syncConnectCancel: () => invoke<void>('sync_connect_cancel'),
  syncDisconnect: () => invoke<void>('sync_disconnect'),
  syncSetConfig: (config: SyncConfig) => invoke<void>('sync_set_config', { config }),
  syncHistory: () => invoke<SyncReport[]>('sync_history'),
  syncCancel: () => invoke<void>('sync_cancel'),
  syncRun: (mode: 'sync' | 'pull' | 'confirm') => invoke<void>('sync_run', { mode }),
  syncRemoteVaults: () => invoke<RemoteVault[]>('sync_remote_vaults'),
  syncRestore: (folderId: string, keepLocal: boolean) => invoke<void>('sync_restore', { folderId, keepLocal }),
  syncRestorePlan: (folderId: string) => invoke<SyncReport>('sync_restore_plan', { folderId }),
  syncDevMock: (action: string, a = '', b = '') => invoke<string>('sync_dev_mock', { action, a, b }),
};

export const onVaultChanged = (f: (paths: string[]) => void): Promise<UnlistenFn> => listen<string[]>('vault-changed', (e) => f(e.payload));
export const onIndexReady = (f: (s: IndexStats) => void): Promise<UnlistenFn> => listen<IndexStats>('index-ready', (e) => f(e.payload));
export const onSyncStatus = (f: (s: SyncInfo) => void): Promise<UnlistenFn> => listen<SyncInfo>('sync-status', (e) => f(e.payload));
export const onSyncDone = (f: (r: SyncReport) => void): Promise<UnlistenFn> => listen<SyncReport>('sync-done', (e) => f(e.payload));
