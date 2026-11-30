import type { AppConfig, VaultSettings } from '../types';

export const defaultSettings: VaultSettings = {
  defaultMode: 'live',
  fontFamily: '',
  fontSize: 16,
  lineWidth: 760,
  monoSource: false,
  spellcheck: false,
  autoPairBrackets: true,
  autoPairMarkdown: true,
  autosaveMs: 1000,
  linkFormat: 'shortest',
  updateLinksOnRename: true,
  newNoteFolder: 'root',
  newNoteFixed: '',
  unresolvedFolder: 'same',
  attachmentsFolder: '',
  excludedFolders: [],
  trashMode: 'system',
  trashFolder: '.trash',
  confirmDelete: true,
  dailyFolder: 'Daily',
  dailyFormat: 'YYYY-MM-DD',
  dailyTemplate: '',
  templatesFolder: 'Templates',
  templateDateFormat: 'YYYY-MM-DD',
  templateTimeFormat: 'HH:mm',
  startOnOpen: true,
  canvasGrid: false,
  canvasExportBackground: true,
  canvasExportScale: '2',
  boardSnap: true,
  boardDefaultColor: '',
  weekStart: 'monday',
  weeklyFormat: 'gggg-[W]ww',
  weeklyFolder: 'Weekly',
  weeklyTemplate: '',
  calendarModified: true,
};

export const defaultConfig: AppConfig = {
  theme: 'system',
  startup: 'last',
  checkUpdates: true,
  recent: [],
  lastVault: null,
  hotkeys: {},
};

/** Merges stored JSON over defaults, ignoring keys of the wrong type. */
export function mergeDefaults<T extends object>(defaults: T, stored: unknown): T {
  const out = { ...defaults } as Record<string, unknown>;
  if (stored && typeof stored === 'object') {
    for (const [k, v] of Object.entries(stored as Record<string, unknown>)) {
      if (!(k in defaults)) continue;
      const d = (defaults as Record<string, unknown>)[k];
      if (typeof d === typeof v && Array.isArray(d) === Array.isArray(v)) out[k] = v;
    }
  }
  return out as T;
}
