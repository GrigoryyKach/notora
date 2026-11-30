// The open vault: its file listing, per-vault settings (`.notora/settings.json`), bookmarks and remembered
// property types, and the index facts the UI shows (tags, aliases, property names).

import { api } from '../api';
import { LinkIndex } from '../lib/resolve';
import { buildTree } from '../lib/tree';
import { isMd } from '../lib/paths';
import type { PropType } from '../lib/properties';
import type { AliasEntry, Bookmark, Entry, IndexStats, PropertyInfo, TagCount, VaultInfo, VaultSettings } from '../types';
import { defaultSettings, mergeDefaults } from './defaults';

function debounced(fn: () => void, ms: number): () => void {
  let t: ReturnType<typeof setTimeout> | null = null;
  return () => {
    if (t) clearTimeout(t);
    t = setTimeout(() => {
      t = null;
      fn();
    }, ms);
  };
}

export class VaultStore {
  info = $state<VaultInfo | null>(null);
  entries = $state.raw<Entry[]>([]);
  settings = $state<VaultSettings>({ ...defaultSettings });
  bookmarks = $state<Bookmark[]>([]);
  propTypes = $state<Record<string, PropType>>({});
  stats = $state<IndexStats | null>(null);
  tags = $state.raw<TagCount[]>([]);
  aliases = $state.raw<AliasEntry[]>([]);
  propNames = $state.raw<PropertyInfo[]>([]);
  /** Bumped when the index changed on disk, so panels that depend on it reload. */
  indexTick = $state(0);

  tree = $derived(buildTree(this.entries));
  files = $derived(this.entries.filter((e) => !e.dir).map((e) => e.path));
  folders = $derived(this.entries.filter((e) => e.dir).map((e) => e.path));
  notes = $derived(this.files.filter(isMd));
  links = $derived(new LinkIndex(this.files));

  private saveSettingsSoon = debounced(() => void this.writeState('settings.json', this.settings), 400);
  private saveBookmarksSoon = debounced(() => void this.writeState('bookmarks.json', this.bookmarks), 400);
  private saveTypesSoon = debounced(() => void this.writeState('types.json', this.propTypes), 400);

  private async writeState(name: string, data: unknown) {
    if (!this.info) return;
    try {
      await api.stateWrite(name, JSON.stringify($state.snapshot(data), null, 2));
    } catch {
      // A read-only vault keeps its settings in memory for the session.
    }
  }

  private async readState<T>(name: string): Promise<T | null> {
    try {
      const text = await api.stateRead(name);
      return text ? (JSON.parse(text) as T) : null;
    } catch {
      return null;
    }
  }

  /** Opens a folder as the vault and loads everything stored for it. */
  async open(path: string, create = false) {
    const info = create ? await api.vaultCreate(path) : await api.vaultOpen(path, []);
    await this.load(info);
    if (this.settings.excludedFolders.length) await api.setExcluded(this.settings.excludedFolders);
    await this.refresh();
    return info;
  }

  /** A second window: joins the vault the app has open, without opening it again. */
  async attach() {
    const info = await api.vaultCurrent();
    if (!info) return null;
    await this.load(info);
    await this.refresh();
    return info;
  }

  private async load(info: VaultInfo) {
    this.info = info;
    this.settings = mergeDefaults(defaultSettings, await this.readState('settings.json'));
    const bm = await this.readState<Bookmark[]>('bookmarks.json');
    this.bookmarks = Array.isArray(bm) ? bm : [];
    const types = await this.readState<Record<string, PropType>>('types.json');
    this.propTypes = types && typeof types === 'object' && !Array.isArray(types) ? types : {};
  }

  async close() {
    this.info = null;
    this.entries = [];
    this.stats = null;
    this.tags = [];
    this.aliases = [];
    this.propNames = [];
    try {
      await api.vaultClose();
    } catch {
      // Nothing to close.
    }
  }

  async refresh() {
    this.entries = await api.list();
  }

  async refreshMeta() {
    try {
      const [tags, aliases, props] = await Promise.all([api.tags(), api.aliases(), api.properties()]);
      this.tags = tags;
      this.aliases = aliases;
      this.propNames = props;
      this.indexTick++;
    } catch {
      // No vault open.
    }
  }

  patchSettings(p: Partial<VaultSettings>) {
    Object.assign(this.settings, p);
    this.saveSettingsSoon();
  }

  setBookmarks(list: Bookmark[]) {
    this.bookmarks = list;
    this.saveBookmarksSoon();
  }

  rememberType(name: string, type: PropType) {
    if (this.propTypes[name] === type) return;
    this.propTypes[name] = type;
    this.saveTypesSoon();
  }

  isBookmarked(path: string): boolean {
    const walk = (list: Bookmark[]): boolean => list.some((b) => ((b.type === 'file' || b.type === 'folder') && b.path === path) || (b.children ? walk(b.children) : false));
    return walk(this.bookmarks);
  }

  /** Whether a path is a folder of the vault. */
  isFolder(path: string): boolean {
    return path === '' || this.folders.includes(path);
  }
}

export const vault = new VaultStore();
