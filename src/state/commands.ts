// Every command of the app: its name, default hotkey and what it does. The command palette, the hotkey handler
// and Settings -> Hotkeys all read this one list.

import { EditorSelection } from '@codemirror/state';
import { openSearchPanel } from '@codemirror/search';
import { changeHeading, insertLink, toggleTask, toggleWrap } from '../editor/actions';
import { t, type Key } from '../i18n/index.svelte';
import { comboOf, type KeyLike } from '../lib/hotkeys';
import type { ViewMode } from '../types';
import { bridge } from './bridge.svelte';
import { cfg } from './config.svelte';
import { docs } from './docs.svelte';
import * as ops from './ops';
import { backUpNow } from './sync.svelte';
import { pickDialog, ui } from './ui.svelte';
import { vault } from './vault.svelte';
import { ws } from './workspace.svelte';
import { stemOf, basename, isMd } from '../lib/paths';

export interface Command {
  id: string;
  name: Key;
  keys: string[];
  /** Runs while a text field has focus too (otherwise only outside text fields). */
  global?: boolean;
  /** Needs an open note or code file with the editor. */
  needsEditor?: boolean;
  needsNote?: boolean;
  /** Needs a vault to be open. */
  needsVault?: boolean;
  /** Not offered in the palette. */
  hidden?: boolean;
  run: () => void | Promise<void>;
}

function setMode(mode: ViewMode) {
  const tab = ws.tabs.active;
  if (tab && tab.kind === 'note') tab.mode = mode;
}

/** The mode a note returns to when leaving reading mode. */
let lastEditMode: ViewMode = 'live';

function toggleReading() {
  const tab = ws.tabs.active;
  if (!tab || tab.kind !== 'note') return;
  if (tab.mode === 'reading') tab.mode = lastEditMode;
  else {
    lastEditMode = tab.mode;
    tab.mode = 'reading';
  }
}

function cycleMode() {
  const tab = ws.tabs.active;
  if (!tab || tab.kind !== 'note') return;
  tab.mode = tab.mode === 'reading' ? 'live' : tab.mode === 'live' ? 'source' : 'reading';
}

export function closeActiveTab() {
  const tab = ws.tabs.active;
  if (!tab) return;
  const path = tab.path;
  if (!ws.tabs.close(tab.id, true)) return;
  if (!ws.hasPath(path)) void docs.release(path);
}

export async function quickSwitcher() {
  const notes = vault.files;
  const aliasOf = new Map<string, string[]>();
  for (const a of vault.aliases) aliasOf.set(a.path, [...(aliasOf.get(a.path) ?? []), a.alias]);
  const picked = await pickDialog({
    placeholder: t('switcher.placeholder'),
    empty: t('switcher.empty'),
    items: () =>
      notes.map((p) => ({
        id: p,
        label: isMd(p) ? stemOf(basename(p)) : basename(p),
        detail: p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : undefined,
        right: aliasOf.get(p)?.join(', '),
      })),
    allowCreate: (q) => (q.trim() ? { id: '\u0000create:' + q.trim(), label: t('switcher.create', { name: q.trim() }) } : null),
  });
  if (!picked) return;
  if (picked.id.startsWith('\u0000create:')) await ops.openLink(picked.id.slice(8), null, true, ws.tabs.active?.path ?? '');
  else ops.openFile(picked.id, { newTab: false });
}

export async function commandPalette() {
  const list = commands.filter((c) => !c.hidden && available(c));
  const picked = await pickDialog({
    placeholder: t('palette.placeholder'),
    empty: t('picker.empty'),
    items: () => list.map((c) => ({ id: c.id, label: t(c.name), right: effectiveKeys(c).map(formatKeys).join(' / ') })),
  });
  if (!picked) return;
  const c = commands.find((x) => x.id === picked.id);
  if (c) await c.run();
}

const formatKeys = (k: string) => k.replace('Left', '←').replace('Right', '→');

function editorHas(kind?: 'note'): boolean {
  const h = bridge.handle;
  return !!h && (kind !== 'note' || h.kind === 'note');
}

export function available(c: Command): boolean {
  if (c.needsVault && !vault.info) return false;
  if (c.needsNote && !editorHas('note')) return false;
  if (c.needsEditor && !editorHas()) return false;
  return true;
}

const wrap = (mark: string) => () => void bridge.run((h) => h.kind === 'note' && h.view.state.readOnly === false && toggleWrap(h.view, mark));

export const commands: Command[] = [
  { id: 'app.quickSwitcher', name: 'cmd.quickSwitcher', keys: ['Ctrl+O'], global: true, needsVault: true, run: quickSwitcher },
  { id: 'app.commandPalette', name: 'cmd.commandPalette', keys: ['Ctrl+P', 'Ctrl+Shift+P'], global: true, needsVault: true, hidden: true, run: commandPalette },
  { id: 'app.search', name: 'cmd.search', keys: ['Ctrl+Shift+F'], global: true, needsVault: true, run: () => ops.openSearch() },
  { id: 'app.settings', name: 'cmd.settings', keys: ['Ctrl+,'], global: true, run: () => void (ui.settingsOpen = true) },
  { id: 'app.openVaultSwitcher', name: 'cmd.vaultSwitcher', keys: [], run: () => void (ws.leftOpen = true) },
  { id: 'view.start', name: 'cmd.start', keys: ['Ctrl+Alt+H'], global: true, needsVault: true, run: () => ops.openStart() },
  { id: 'sync.now', name: 'cmd.syncNow', keys: [], needsVault: true, run: () => void backUpNow() },
  { id: 'file.today', name: 'cmd.today', keys: ['Ctrl+Alt+D'], global: true, needsVault: true, run: ops.openDaily },
  { id: 'file.newNote', name: 'cmd.newNote', keys: ['Ctrl+N'], global: true, needsVault: true, run: () => void ops.newNote() },
  { id: 'file.newFolder', name: 'cmd.newFolder', keys: [], needsVault: true, run: () => void ops.newFolder() },
  { id: 'view.openRight', name: 'cmd.openRight', keys: [], needsVault: true, run: () => void (ws.tabs.active && ws.openSplit(ws.tabs.active.path, 'right')) },
  { id: 'view.openBelow', name: 'cmd.openBelow', keys: [], needsVault: true, run: () => void (ws.tabs.active && ws.openSplit(ws.tabs.active.path, 'below')) },
  { id: 'window.new', name: 'cmd.newWindow', keys: [], needsVault: true, run: () => void ops.openWindow(ws.tabs.active?.path) },
  { id: 'file.exportPdf', name: 'cmd.exportPdf', keys: [], needsNote: true, run: () => void ops.exportPdf() },
  { id: 'file.newCanvas', name: 'cmd.newCanvas', keys: [], needsVault: true, run: () => void ops.newCanvas() },
  { id: 'file.newBoard', name: 'cmd.newBoard', keys: [], needsVault: true, run: () => void ops.newBoard() },
  { id: 'file.newCode', name: 'cmd.newCode', keys: [], needsVault: true, run: () => void ops.newCodeFile() },
  {
    id: 'file.rename',
    name: 'cmd.rename',
    keys: ['F2'],
    needsVault: true,
    run: () => {
      const target = ui.treeCursor ?? [...ui.selection.paths][0];
      if (ws.leftOpen && ws.leftTab === 'files' && ui.treeFocused && target) ui.renaming = target;
      else bridge.handle?.focusTitle();
    },
  },
  {
    id: 'file.delete',
    name: 'cmd.delete',
    keys: [],
    needsEditor: true,
    run: () => {
      const p = ws.tabs.active?.path;
      if (p) void ops.deletePaths([p]);
    },
  },
  {
    id: 'file.move',
    name: 'cmd.move',
    keys: [],
    needsEditor: true,
    run: () => {
      const p = ws.tabs.active?.path;
      if (p) void ops.movePicker([p]);
    },
  },
  {
    id: 'file.copy',
    name: 'cmd.copy',
    keys: [],
    needsEditor: true,
    run: () => {
      const p = ws.tabs.active?.path;
      if (p) void ops.copyPath(p);
    },
  },
  {
    id: 'file.bookmark',
    name: 'cmd.bookmark',
    keys: ['Ctrl+Shift+B'],
    needsEditor: true,
    global: true,
    run: () => {
      const p = ws.tabs.active?.path;
      if (p) ops.toggleBookmark(p);
    },
  },
  {
    id: 'file.reveal',
    name: 'cmd.reveal',
    keys: [],
    needsEditor: true,
    run: () => {
      const p = ws.tabs.active?.path;
      if (p) ops.revealInTree(p);
    },
  },
  {
    id: 'file.explorer',
    name: 'cmd.explorer',
    keys: [],
    needsEditor: true,
    run: () => {
      const p = ws.tabs.active?.path;
      if (p) void ops.showInExplorer(p);
    },
  },
  { id: 'tab.close', name: 'cmd.closeTab', keys: ['Ctrl+W'], global: true, run: closeActiveTab },
  {
    id: 'tab.reopen',
    name: 'cmd.reopenTab',
    keys: ['Ctrl+Shift+T'],
    global: true,
    needsVault: true,
    run: () => void ws.tabs.reopen(),
  },
  { id: 'tab.next', name: 'cmd.nextTab', keys: ['Ctrl+Tab'], global: true, run: () => ws.tabs.next(1) },
  { id: 'tab.prev', name: 'cmd.prevTab', keys: ['Ctrl+Shift+Tab'], global: true, run: () => ws.tabs.next(-1) },
  {
    id: 'tab.pin',
    name: 'cmd.pinTab',
    keys: [],
    run: () => {
      const tab = ws.tabs.active;
      if (tab) ws.tabs.togglePin(tab.id);
    },
  },
  { id: 'nav.back', name: 'cmd.back', keys: ['Alt+Left'], global: true, run: () => ws.tabs.back() },
  { id: 'nav.forward', name: 'cmd.forward', keys: ['Alt+Right'], global: true, run: () => ws.tabs.forward() },
  { id: 'view.toggleLeft', name: 'cmd.toggleLeft', keys: ['Ctrl+Alt+Left'], global: true, run: () => void (ws.leftOpen = !ws.leftOpen) },
  { id: 'view.toggleRight', name: 'cmd.toggleRight', keys: ['Ctrl+Alt+Right'], global: true, run: () => void (ws.rightOpen = !ws.rightOpen) },
  { id: 'view.files', name: 'cmd.showFiles', keys: [], needsVault: true, run: () => void ((ws.leftOpen = true), (ws.leftTab = 'files'), (ui.searchOpen = false)) },
  { id: 'view.bookmarks', name: 'cmd.showBookmarks', keys: [], needsVault: true, run: () => void ((ws.leftOpen = true), (ws.leftTab = 'bookmarks'), (ui.searchOpen = false)) },
  { id: 'view.outline', name: 'cmd.showOutline', keys: [], needsVault: true, run: () => void ((ws.rightOpen = true), (ws.rightTab = 'outline')) },
  { id: 'view.backlinks', name: 'cmd.showBacklinks', keys: [], needsVault: true, run: () => void ((ws.rightOpen = true), (ws.rightTab = 'backlinks')) },
  { id: 'view.calendar', name: 'cmd.showCalendar', keys: [], needsVault: true, run: () => void ((ws.rightOpen = true), (ws.rightTab = 'calendar')) },
  { id: 'view.tags', name: 'cmd.showTags', keys: [], needsVault: true, run: () => void ((ws.rightOpen = true), (ws.rightTab = 'tags')) },
  { id: 'view.toggleReading', name: 'cmd.toggleReading', keys: ['Ctrl+E'], needsNote: true, global: true, run: toggleReading },
  { id: 'view.cycleMode', name: 'cmd.cycleMode', keys: [], needsNote: true, run: cycleMode },
  { id: 'view.live', name: 'cmd.modeLive', keys: [], needsNote: true, run: () => setMode('live') },
  { id: 'view.source', name: 'cmd.modeSource', keys: [], needsNote: true, run: () => setMode('source') },
  { id: 'view.reading', name: 'cmd.modeReading', keys: [], needsNote: true, run: () => setMode('reading') },
  { id: 'editor.find', name: 'cmd.find', keys: ['Ctrl+F'], needsEditor: true, run: () => void bridge.run((h) => openSearchPanel(h.view) && h.view.focus()) },
  {
    id: 'editor.replace',
    name: 'cmd.replace',
    keys: ['Ctrl+H'],
    needsEditor: true,
    run: () =>
      void bridge.run((h) => {
        if (h.view.state.readOnly) return;
        openSearchPanel(h.view);
        // Move to the replace field, which sits next to the find field in the panel.
        setTimeout(() => h.view.dom.querySelector<HTMLInputElement>('input[name=replace]')?.focus(), 0);
      }),
  },
  { id: 'editor.bold', name: 'cmd.bold', keys: ['Ctrl+B'], needsNote: true, run: wrap('**') },
  { id: 'editor.italic', name: 'cmd.italic', keys: ['Ctrl+I'], needsNote: true, run: wrap('*') },
  { id: 'editor.strike', name: 'cmd.strike', keys: ['Ctrl+Shift+X'], needsNote: true, run: wrap('~~') },
  { id: 'editor.highlight', name: 'cmd.highlight', keys: ['Ctrl+Shift+H'], needsNote: true, run: wrap('==') },
  { id: 'editor.code', name: 'cmd.inlineCode', keys: ['Ctrl+`'], needsNote: true, run: wrap('`') },
  { id: 'editor.link', name: 'cmd.insertLink', keys: ['Ctrl+K'], needsNote: true, run: () => void bridge.run((h) => insertLink(h.view)) },
  {
    id: 'editor.wikilink',
    name: 'cmd.insertWikilink',
    keys: [],
    needsNote: true,
    run: () =>
      void bridge.run((h) => {
        const r = h.view.state.selection.main;
        const text = h.view.state.sliceDoc(r.from, r.to);
        h.view.dispatch({ changes: { from: r.from, to: r.to, insert: `[[${text}]]` }, selection: EditorSelection.cursor(r.from + 2 + text.length) });
        h.view.focus();
      }),
  },
  { id: 'editor.task', name: 'cmd.toggleTask', keys: ['Ctrl+L'], needsNote: true, run: () => void bridge.run((h) => toggleTask(h.view)) },
  { id: 'editor.headingUp', name: 'cmd.headingUp', keys: [], needsNote: true, run: () => void bridge.run((h) => changeHeading(h.view, 1)) },
  { id: 'editor.headingDown', name: 'cmd.headingDown', keys: [], needsNote: true, run: () => void bridge.run((h) => changeHeading(h.view, -1)) },
  { id: 'editor.insertTemplate', name: 'cmd.insertTemplate', keys: ['Ctrl+Alt+T'], needsNote: true, global: true, run: ops.pickTemplate },
  { id: 'editor.addProperty', name: 'cmd.addProperty', keys: ['Ctrl+;'], needsNote: true, run: () => void bridge.run((h) => h.addProperty()) },
];

export const commandById = (id: string) => commands.find((c) => c.id === id);

/** The keys a command answers to: the user's choice, or the default. */
export function effectiveKeys(c: Command): string[] {
  return cfg.hotkeys[c.id] ?? c.keys;
}

export function allBindings() {
  return commands.map((c) => ({ id: c.id, keys: effectiveKeys(c) }));
}

/** Runs the command bound to a keyboard event. Returns true when one ran (the caller then cancels the event). */
export function handleKey(e: KeyLike, inTextField: boolean): boolean {
  const combo = comboOf(e);
  if (!combo) return false;
  for (const c of commands) {
    if (!effectiveKeys(c).includes(combo)) continue;
    if (!available(c)) continue;
    if (inTextField && !c.global) continue;
    void c.run();
    return true;
  }
  return false;
}
