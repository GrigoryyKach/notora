// Everything the user can do to files and vaults, with the confirmations, messages and bookkeeping
// (tabs, open documents, bookmarks, the tree) that go with each action.

import { open as openFolderDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../api';
import { CODE_LANGUAGES } from '../editor/setup';
import { insertTemplate as insertTemplateIntoEditor } from '../editor/actions';
import { tr, t, i18n } from '../i18n/index.svelte';
import { START_PATH, basename, dirname, extOf, isInside, isMd, join, reparent, stemOf, validateName } from '../lib/paths';
import { serializeDrawing } from '../lib/excalidrawFile';
import { serializeCanvas } from '../lib/jsoncanvas';
import { ancestors, topLevel } from '../lib/tree';
import type { Bookmark } from '../types';
import { bridge, setJump } from './bridge.svelte';
import { forgetVault, rememberVault } from './config.svelte';
import { startPage } from './startpage.svelte';
import { writing } from './stats.svelte';
import { docs } from './docs.svelte';
import { confirmDialog, infoDialog, pickDialog, ui } from './ui.svelte';
import { vault } from './vault.svelte';
import { ws } from './workspace.svelte';

// ───────────── messages ─────────────

/** A readable message for an error code from the Rust side. */
export function errorText(e: unknown): string {
  const code = String(e).replace(/^Error:\s*/, '');
  if (code.startsWith('name:')) return tr('name.' + code.slice(5));
  if (code.startsWith('trash:')) return t('err.trash');
  if (code.startsWith('links_partial')) return t('err.linksPartial');
  const msg = tr('err.' + code);
  return msg !== 'err.' + code ? msg : t('err.generic', { error: code });
}

export function fail(e: unknown) {
  ui.toast(errorText(e), 'error');
}

// ───────────── vaults ─────────────

export async function openVault(path: string, opts: { create?: boolean } = {}): Promise<boolean> {
  try {
    await docs.saveAll();
    await ws.saveNow();
    ws.stop();
    const info = await vault.open(path, opts.create);
    rememberVault(path, info.name);
    await ws.load(new Set([...vault.files, START_PATH]));
    ui.selection = { paths: new Set(), anchor: null };
    // None of this is needed for the first screen: tags, the writing history and the start page layout load in parallel.
    void vault.refreshMeta();
    void writing.load();
    void startPage.load();
    if (vault.settings.startOnOpen && !ws.hasPath(START_PATH)) openStart();
    return true;
  } catch (e) {
    forgetVaultIfMissing(path, e);
    fail(e);
    return false;
  }
}

/** "Open folder as vault": the system folder picker, then the vault. */
export async function chooseFolder(): Promise<void> {
  try {
    const dir = await openFolderDialog({ directory: true, multiple: false, title: t('vault.chooseFolder') });
    if (typeof dir === 'string') await openVault(dir);
  } catch (e) {
    fail(e);
  }
}

/** "Create new vault": name and location, then a new folder opened as the vault. */
export async function createVaultFlow(): Promise<void> {
  const r = await new Promise<{ parent: string; name: string } | null>((resolve) => {
    ui.modal = {
      kind: 'newvault',
      resolve: (v) => {
        ui.modal = null;
        resolve(v);
      },
    };
  });
  if (!r) return;
  const sep = r.parent.includes('\\') ? '\\' : '/';
  await openVault(r.parent.replace(/[\\/]+$/, '') + sep + r.name, { create: true });
}

function forgetVaultIfMissing(path: string, e: unknown) {
  if (String(e).includes('not_found') || String(e).includes('not_a_folder')) forgetVault(path);
}

export async function closeVault() {
  await writing.saveNow();
  await docs.saveAll();
  await ws.saveNow();
  ws.stop();
  await vault.close();
}

// ───────────── opening ─────────────

export function openFile(path: string, opts: { newTab?: boolean; line?: number; anchor?: string | null; split?: 'right' | 'below' } = {}) {
  if (opts.line !== undefined || opts.anchor) setJump({ path, line: opts.line, anchor: opts.anchor ?? null });
  if (opts.split) {
    ws.openSplit(path, opts.split);
    return ws.tabs.active!;
  }
  const tab = ws.tabs.open(path, { newTab: opts.newTab });
  return tab;
}

/** Opens what a link points at; a note that does not exist yet is created (folder from the settings). */
export async function openLink(target: string, anchor: string | null, newTab: boolean, from: string) {
  const r = vault.links.resolve(target, from);
  if (r.path) {
    openFile(r.path, { newTab, anchor });
    return;
  }
  const name = target.trim().replace(/\\/g, '/');
  if (!name) return;
  // Only plain note names are created; a missing image or attachment is not.
  if (extOf(name) && !isMd(name)) {
    ui.toast(t('link.missingFile', { name }), 'error');
    return;
  }
  const base = name.replace(/\.md$/i, '');
  const s = vault.settings;
  let dir = '';
  if (base.includes('/')) dir = dirname(base);
  else if (s.unresolvedFolder === 'same') dir = dirname(from);
  else if (s.unresolvedFolder === 'fixed') dir = s.newNoteFixed.trim().replace(/^\/+|\/+$/g, '');
  const stem = basename(base);
  const problem = validateName(stem);
  if (problem) {
    ui.toast(t(('name.' + problem) as 'name.chars'), 'error');
    return;
  }
  try {
    const path = await api.newUnique(dir, stem, '.md', '');
    await vault.refresh();
    openFile(path, { newTab });
  } catch (e) {
    fail(e);
  }
}

// ───────────── creating ─────────────

function defaultFolder(): string {
  const s = vault.settings;
  if (s.newNoteFolder === 'fixed') return s.newNoteFixed.trim().replace(/^\/+|\/+$/g, '');
  if (s.newNoteFolder === 'current') {
    const p = ws.tabs.active?.path;
    return p ? dirname(p) : '';
  }
  return '';
}

export async function newNote(dir?: string, content = ''): Promise<string | null> {
  try {
    const path = await api.newUnique(dir ?? defaultFolder(), t('file.untitled'), '.md', content);
    await vault.refresh();
    if (dir) ws.toggleFolder(dir, true);
    openFile(path, { newTab: true });
    setTimeout(() => bridge.handle?.focusTitle(), 120);
    return path;
  } catch (e) {
    fail(e);
    return null;
  }
}

/** Opens the start page (a virtual tab, no file); if it is already open in any pane, that tab is focused. */
export function openStart() {
  const leaf = ws.leaves().find((l) => l.tabs.find(START_PATH));
  if (leaf) {
    ws.activateLeaf(leaf.id);
    leaf.tabs.open(START_PATH);
    return;
  }
  ws.tabs.open(START_PATH, { newTab: true });
}

/** A new base: an empty table of every note, ready to take filters. */
export async function newBase(dir?: string): Promise<void> {
  const content = ['views:', '  - type: table', '    name: ' + t('base.defaultView'), '    order:', '      - file.name', ''].join('\n');
  try {
    const path = await api.newUnique(dir ?? defaultFolder(), t('file.untitled'), '.base', content);
    await vault.refresh();
    if (dir) ws.toggleFolder(dir, true);
    openFile(path, { newTab: true });
  } catch (e) {
    fail(e);
  }
}

/** A new drawing: an empty Excalidraw canvas. */
export async function newCanvas(dir?: string): Promise<void> {
  try {
    const path = await api.newUnique(dir ?? defaultFolder(), t('file.untitled'), '.excalidraw', serializeDrawing([], {}, {}));
    await vault.refresh();
    if (dir) ws.toggleFolder(dir, true);
    openFile(path, { newTab: true });
  } catch (e) {
    fail(e);
  }
}

/** A new board: an empty JSON Canvas. */
export async function newBoard(dir?: string): Promise<void> {
  try {
    const path = await api.newUnique(dir ?? defaultFolder(), t('file.untitled'), '.canvas', serializeCanvas({ nodes: [], edges: [] }));
    await vault.refresh();
    if (dir) ws.toggleFolder(dir, true);
    openFile(path, { newTab: true });
  } catch (e) {
    fail(e);
  }
}

/** Ticks or unticks the task on `line` of a note (a checkbox in a query result). Open notes change in the editor. */
export async function toggleTask(path: string, line: number): Promise<void> {
  try {
    const d = docs.get(path);
    const text = d ? d.text : (await api.read(path)).text;
    const lines = text.split('\n');
    const re = /^(\s*(?:[-*+]|\d+[.)])\s+\[)([^\]])(\])/;
    const m = re.exec(lines[line] ?? '');
    if (!m) {
      ui.toast(t('dv.taskMoved'), 'error');
      return;
    }
    lines[line] = lines[line].replace(re, m[1] + (m[2] === ' ' ? 'x' : ' ') + m[3]);
    const next = lines.join('\n');
    if (d) docs.setText(path, next);
    else await api.write(path, next);
  } catch (e) {
    fail(e);
  }
}

export async function newFolder(where?: string): Promise<void> {
  // Without a folder the default location of Settings is used, not the folder that was clicked last.
  const parent = where ?? defaultFolder();
  for (let n = 0; n < 200; n++) {
    const name = n === 0 ? t('file.untitledFolder') : `${t('file.untitledFolder')} ${n}`;
    const path = join(parent, name);
    try {
      await api.createDir(path);
      await vault.refresh();
      if (parent) ws.toggleFolder(parent, true);
      ui.treeCursor = path;
      ui.renaming = path;
      return;
    } catch (e) {
      if (!String(e).includes('exists')) {
        fail(e);
        return;
      }
    }
  }
}

export async function newCodeFile(dir?: string): Promise<void> {
  const langs = CODE_LANGUAGES;
  const picked = await pickDialog({
    placeholder: t('code.pick'),
    empty: t('picker.empty'),
    items: () => langs.map((l) => ({ id: l.ext, label: l.name, right: '.' + l.ext })),
  });
  if (!picked) return;
  try {
    const path = await api.newUnique(dir ?? defaultFolder(), t('file.untitled'), '.' + picked.id, '');
    await vault.refresh();
    if (dir) ws.toggleFolder(dir, true);
    openFile(path, { newTab: true });
    setTimeout(() => bridge.handle?.focusTitle(), 120);
  } catch (e) {
    fail(e);
  }
}

export async function openDaily(date?: string) {
  const s = vault.settings;
  try {
    const r = await api.dailyOpen({ date, folder: s.dailyFolder, format: s.dailyFormat, template: s.dailyTemplate, dateFormat: s.templateDateFormat, timeFormat: s.templateTimeFormat, lang: i18n.lang });
    if (r.created) await vault.refresh();
    openFile(r.path, { newTab: !ws.tabs.active });
  } catch (e) {
    fail(e);
  }
}

/** The weekly note of the week that holds `date` (its Monday): opened, or created from the weekly settings. */
export async function openWeekly(date: string) {
  const s = vault.settings;
  try {
    const r = await api.dailyOpen({ date, folder: s.weeklyFolder, format: s.weeklyFormat, template: s.weeklyTemplate, dateFormat: s.templateDateFormat, timeFormat: s.templateTimeFormat, lang: i18n.lang });
    if (r.created) await vault.refresh();
    openFile(r.path, { newTab: !ws.tabs.active });
  } catch (e) {
    fail(e);
  }
}

// ───────────── rename and move ─────────────

/** Renames a file or folder (`newName` is the new last segment). Returns the new path or null when nothing happened. */
export async function renamePath(path: string, newName: string, opts: { silent?: boolean } = {}): Promise<string | null> {
  const name = newName.trim();
  const isDir = vault.isFolder(path);
  // A note is renamed without its extension; keep `.md` unless the user typed another one.
  let finalName = name;
  if (!isDir && isMd(path) && !/\.md$/i.test(name) && !name.includes('.')) finalName = name + '.md';
  else if (!isDir && isMd(path) && /\.md$/i.test(name) === false && name.includes('.')) finalName = name + '.md';
  const problem = validateName(finalName);
  if (problem) {
    ui.toast(t(('name.' + problem) as 'name.chars'), 'error');
    return null;
  }
  const to = join(dirname(path), finalName);
  if (to === path) return path;
  return movePath(path, to, { confirm: !opts.silent && !isDir });
}

export async function movePath(from: string, to: string, opts: { confirm?: boolean } = {}): Promise<string | null> {
  const s = vault.settings;
  const isDirMove = vault.isFolder(from);
  try {
    if (from.toLowerCase() !== to.toLowerCase() && vault.entries.some((e) => e.path.toLowerCase() === to.toLowerCase())) {
      ui.toast(t('err.exists'), 'error');
      return null;
    }
    const update = s.updateLinksOnRename;
    if (update && opts.confirm) {
      const prev = await api.movePreview(from, to, s.linkFormat);
      if (prev.links > 0) {
        const { ok } = await confirmDialog({
          title: t('rename.title'),
          text: t('rename.updateLinks', { links: prev.links, files: prev.files, name: stemOf(basename(to)) }),
          ok: t('rename.ok'),
        });
        if (!ok) return null;
      }
    }
    // Unsaved edits are written first, so the link rewriting works on what the user sees.
    await docs.saveAll();
    const rep = await api.move(from, to, update, s.linkFormat);
    ws.renamePaths(from, to);
    docs.rename(from, to);
    renameBookmarks(from, to);
    if (ws.expanded.has(from) || [...ws.expanded].some((p) => p.startsWith(from + '/'))) {
      ws.expanded = new Set([...ws.expanded].map((p) => reparent(p, from, to)));
    }
    if (!isDirMove) ui.selection = { paths: new Set([to]), anchor: to };
    await vault.refresh();
    void vault.refreshMeta();
    if (rep.links > 0) ui.toast(t('rename.done', { links: rep.links, files: rep.files }));
    return to;
  } catch (e) {
    fail(e);
    return null;
  }
}

/** Moves several items into a folder. Items that would collide are skipped with a message. */
export async function moveInto(paths: string[], folder: string): Promise<void> {
  let moved = 0;
  for (const p of topLevel(paths)) {
    if (dirname(p) === folder || p === folder || isInside(folder, p)) continue;
    const to = join(folder, basename(p));
    if (await movePath(p, to)) moved++;
  }
  if (moved && folder) ws.toggleFolder(folder, true);
}

export async function movePicker(paths: string[]): Promise<void> {
  const list = topLevel(paths);
  if (list.length === 0) return;
  const sameParent = list.every((p) => dirname(p) === dirname(list[0]));
  const folders = ['', ...vault.folders].filter((f) => !list.some((p) => f === p || isInside(f, p)) && !(sameParent && f === dirname(list[0])));
  const picked = await pickDialog({
    placeholder: t('move.pick'),
    empty: t('picker.empty'),
    items: () => folders.map((f) => ({ id: f, label: f || t('tree.root'), detail: f ? undefined : t('tree.rootHint') })),
  });
  if (picked) await moveInto(list, picked.id);
}

export async function copyPath(path: string): Promise<void> {
  try {
    const n = await api.copy(path);
    await vault.refresh();
    if (!vault.isFolder(path)) ui.selection = { paths: new Set([n]), anchor: n };
    ui.toast(t('copy.done', { name: basename(n) }));
  } catch (e) {
    fail(e);
  }
}

// ───────────── delete ─────────────

export async function deletePaths(paths: string[]): Promise<void> {
  const list = topLevel(paths);
  if (list.length === 0) return;
  const s = vault.settings;
  if (s.confirmDelete) {
    const mode = s.trashMode === 'system' ? t('delete.system') : s.trashMode === 'folder' ? t('delete.folder', { folder: s.trashFolder }) : t('delete.permanent');
    const name = list.length === 1 ? basename(list[0]) : t('delete.items', { n: list.length });
    const r = await confirmDialog({ title: t('delete.title'), text: t('delete.text', { name, mode }), ok: t('delete.ok'), danger: true, checkbox: t('delete.dontAsk') });
    if (!r.ok) return;
    if (r.checked) vault.patchSettings({ confirmDelete: false });
  }
  try {
    await docs.saveAll();
    await api.remove(list, s.trashMode, s.trashFolder);
    ws.removePaths(list);
    docs.forget(list);
    removeBookmarks(list);
    ui.selection = { paths: new Set(), anchor: null };
    await vault.refresh();
    void vault.refreshMeta();
  } catch (e) {
    fail(e);
    await vault.refresh();
  }
}

/** Conflict choice "keep both": the file's text from disk is saved next to the note, the editor's text stays. */
export async function keepBoth(path: string): Promise<void> {
  const disk = docs.diskText(path);
  if (disk === null) return;
  try {
    const copy = await api.newUnique(dirname(path), `${stemOf(basename(path))} (${t('conflict.copySuffix')})`, '.md', disk);
    docs.clearConflict(path);
    await vault.refresh();
    openFile(copy, { newTab: true });
    ws.tabs.activate(ws.tabs.find(path)?.id ?? '');
    ui.toast(t('conflict.copied', { name: basename(copy) }));
  } catch (e) {
    fail(e);
  }
}

// ───────────── reveal, explorer ─────────────

export function revealInTree(path: string) {
  ws.leftOpen = true;
  ws.leftTab = 'files';
  const next = new Set(ws.expanded);
  for (const a of ancestors(path)) next.add(a);
  ws.expanded = next;
  if (!vault.isFolder(path)) ui.selection = { paths: new Set([path]), anchor: path };
  ui.treeCursor = path;
  ui.revealPath = path;
  ui.revealTick++;
  ws.saveSoon();
}

export async function showInExplorer(path: string) {
  try {
    await api.reveal(path);
  } catch (e) {
    fail(e);
  }
}

export async function openExternal(path: string) {
  try {
    await api.openExternal(path);
  } catch (e) {
    fail(e);
  }
}

// ───────────── bookmarks ─────────────

function walkBookmarks(list: Bookmark[], fn: (b: Bookmark, parent: Bookmark[]) => void) {
  for (const b of list) {
    fn(b, list);
    if (b.children) walkBookmarks(b.children, fn);
  }
}

/** A plain copy of the bookmarks (the stored ones are reactive proxies). */
const copyBookmarks = (): Bookmark[] => JSON.parse(JSON.stringify(vault.bookmarks)) as Bookmark[];

const newBookmarkId = () => Math.random().toString(36).slice(2, 10);

export function toggleBookmark(path: string) {
  const list = copyBookmarks();
  let removed = false;
  const strip = (arr: Bookmark[]): Bookmark[] =>
    arr
      .filter((b) => {
        if ((b.type === 'file' || b.type === 'folder') && b.path === path) {
          removed = true;
          return false;
        }
        return true;
      })
      .map((b) => (b.children ? { ...b, children: strip(b.children) } : b));
  const next = strip(list);
  if (!removed) next.push({ id: newBookmarkId(), type: vault.isFolder(path) ? 'folder' : 'file', title: basename(path), path });
  vault.setBookmarks(next);
}

export function addBookmark(b: Omit<Bookmark, 'id'>) {
  vault.setBookmarks([...(copyBookmarks()), { ...b, id: newBookmarkId() }]);
}

function renameBookmarks(from: string, to: string) {
  const list = copyBookmarks();
  let changed = false;
  walkBookmarks(list, (b) => {
    if (b.path && (b.path === from || b.path.startsWith(from + '/'))) {
      const wasTitle = b.title === basename(b.path);
      b.path = reparent(b.path, from, to);
      if (wasTitle && (b.type === 'file' || b.type === 'folder')) b.title = basename(b.path);
      changed = true;
    }
  });
  if (changed) vault.setBookmarks(list);
}

function removeBookmarks(paths: string[]) {
  const gone = (p?: string) => !!p && paths.some((q) => p === q || p.startsWith(q + '/'));
  const strip = (arr: Bookmark[]): Bookmark[] => arr.filter((b) => !gone(b.path)).map((b) => (b.children ? { ...b, children: strip(b.children) } : b));
  const list = copyBookmarks();
  const next = strip(list);
  if (JSON.stringify(next) !== JSON.stringify(list)) vault.setBookmarks(next);
}

// ───────────── search, templates ─────────────

export function searchInFolder(folder: string) {
  const q = folder ? (folder.includes(' ') ? `path:"${folder}/"` : `path:${folder}/`) : '';
  openSearch(q ? q + ' ' : '');
}

export function openSearch(query?: string) {
  ws.leftOpen = true;
  ui.searchOpen = true;
  if (query !== undefined) ui.searchQuery = query;
  ui.searchFocusTick++;
}

export async function pickTemplate(): Promise<void> {
  const h = bridge.handle;
  if (!h || h.kind !== 'note') return;
  const folder = vault.settings.templatesFolder.trim().replace(/^\/+|\/+$/g, '');
  const files = vault.notes.filter((p) => (folder ? p.startsWith(folder + '/') : false));
  if (!folder || files.length === 0) {
    await infoDialog(t('template.none.title'), t('template.none.text', { folder: folder || '—' }));
    return;
  }
  const picked = await pickDialog({
    placeholder: t('template.pick'),
    empty: t('picker.empty'),
    items: () => files.map((p) => ({ id: p, label: stemOf(basename(p)), detail: dirname(p).slice(folder.length + 1) || undefined })),
  });
  if (!picked) return;
  const s = vault.settings;
  try {
    const view = h.view;
    const ins = await api.templateInsert(picked.id, view.state.doc.toString(), stemOf(basename(h.path)), s.templateDateFormat, s.templateTimeFormat, i18n.lang);
    insertTemplateIntoEditor(view, ins);
  } catch (e) {
    fail(e);
  }
}

// ───────────── windows and export ─────────────

/** Opens another window on the same vault (it shares the index and the watcher), with `path` open in it. */
export async function openWindow(path?: string): Promise<void> {
  try {
    await docs.saveAll();
    await api.openWindow(path ?? null);
  } catch (e) {
    fail(e);
  }
}

/** Attaches this window to the vault that is already open in the app (a second window): no new index, no new watcher. */
export async function attachVault(open?: string | null): Promise<boolean> {
  try {
    const info = await vault.attach();
    if (!info) return false;
    await ws.load(new Set([...vault.files, START_PATH]));
    void vault.refreshMeta();
    void writing.load();
    if (open && vault.files.includes(open)) openFile(open, { newTab: true });
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

/** Export to PDF: the dialog, the save dialog, and the file. */
export async function exportPdf(path?: string): Promise<void> {
  const p = path ?? ws.tabs.active?.path;
  if (!p || !isMd(p)) {
    ui.toast(t('pdf.noteOnly'), 'error');
    return;
  }
  const mod = await import('./pdfExport');
  await mod.exportPdfFlow(p);
}
