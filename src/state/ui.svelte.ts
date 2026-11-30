// Transient UI state: modals, menus, toasts, the tree selection, panel layout. Nothing here is saved except
// the layout bits that `workspace.svelte.ts` persists.

import type { Key } from '../i18n/index.svelte';
import type { Row } from '../lib/tree';
import { emptySelection, type Selection } from '../lib/tree';

export interface MenuItem {
  label?: string;
  hint?: string;
  icon?: string;
  disabled?: boolean;
  danger?: boolean;
  checked?: boolean;
  separator?: boolean;
  onclick?: () => void;
}

export interface MenuSpec {
  x: number;
  y: number;
  items: MenuItem[];
  /** Align the menu's right edge to `x` (menus that open from a button near the right edge). */
  alignRight?: boolean;
}

export interface Toast {
  id: number;
  text: string;
  kind: 'info' | 'error';
}

export interface PickerItem {
  id: string;
  label: string;
  detail?: string;
  right?: string;
  /** Characters of `label` to highlight (set by the picker). */
  disabled?: boolean;
}

export type ModalSpec =
  | { kind: 'confirm'; title: string; text: string; ok: string; danger: boolean; resolve: (v: boolean) => void; checkbox?: string; checked?: boolean }
  | { kind: 'prompt'; title: string; label?: string; value: string; ok: string; validate?: (v: string) => string | null; resolve: (v: string | null) => void; selectStem?: boolean }
  | { kind: 'picker'; placeholder: string; items: () => PickerItem[]; empty: string; allowCreate?: (q: string) => PickerItem | null; initial?: string; resolve: (v: PickerItem | null) => void }
  | { kind: 'newvault'; resolve: (v: { parent: string; name: string } | null) => void }
  | { kind: 'info'; title: string; text: string; resolve: () => void };

let toastId = 1;

class UiStore {
  modal = $state<ModalSpec | null>(null);
  menu = $state<MenuSpec | null>(null);
  toasts = $state<Toast[]>([]);
  settingsOpen = $state(false);
  settingsTab = $state<string>('general');
  /** Tree: selection, the row being renamed, the folder under a drag. */
  selection = $state<Selection>(emptySelection());
  renaming = $state<string | null>(null);
  treeFocused = $state(false);
  /** The row the keyboard is on in the file tree. It can be a folder; the selection never is. */
  treeCursor = $state<string | null>(null);
  /** A tab that is being dragged: panes show where it can be dropped. */
  /** The PDF export options dialog, while it is open. */
  pdfDialog = $state<{ path: string; initial: import('./pdfExport').PdfSettings; resolve: (v: import('./pdfExport').PdfSettings | null) => void } | null>(null);
  dragTab = $state<{ leafId: string; tabId: string; path: string } | null>(null);
  /** A hotkey is being recorded in Settings: the global handler stays out of the way. */
  recording = $state(false);
  dropTarget = $state<string | null>(null);
  revealTick = $state(0);
  revealPath = $state<string | null>(null);
  searchOpen = $state(false);
  searchQuery = $state('');
  searchFocusTick = $state(0);
  hover = $state<{ target: string; anchor: string | null; rect: DOMRect; from: string } | null>(null);
  updateAvailable = $state<{ tag: string; url: string } | null>(null);
  rows: Row[] = [];

  toast(text: string, kind: Toast['kind'] = 'info') {
    const id = toastId++;
    this.toasts.push({ id, text, kind });
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), kind === 'error' ? 6000 : 3200);
  }

  closeMenu() {
    this.menu = null;
  }
}

export const ui = new UiStore();

// ───────────── promise-based dialogs ─────────────

export function confirmDialog(o: { title: string; text: string; ok: string; danger?: boolean; checkbox?: string }): Promise<{ ok: boolean; checked: boolean }> {
  return new Promise((resolve) => {
    const spec: ModalSpec = {
      kind: 'confirm',
      title: o.title,
      text: o.text,
      ok: o.ok,
      danger: !!o.danger,
      checkbox: o.checkbox,
      checked: false,
      resolve: (v) => {
        resolve({ ok: v, checked: !!(ui.modal && ui.modal.kind === 'confirm' && ui.modal.checked) });
        ui.modal = null;
      },
    };
    ui.modal = spec;
  });
}

export function promptDialog(o: { title: string; label?: string; value?: string; ok: string; validate?: (v: string) => string | null; selectStem?: boolean }): Promise<string | null> {
  return new Promise((resolve) => {
    ui.modal = {
      kind: 'prompt',
      title: o.title,
      label: o.label,
      value: o.value ?? '',
      ok: o.ok,
      validate: o.validate,
      selectStem: o.selectStem,
      resolve: (v) => {
        ui.modal = null;
        resolve(v);
      },
    };
  });
}

export function pickDialog(o: { placeholder: string; items: () => PickerItem[]; empty: string; allowCreate?: (q: string) => PickerItem | null; initial?: string }): Promise<PickerItem | null> {
  return new Promise((resolve) => {
    ui.modal = {
      kind: 'picker',
      placeholder: o.placeholder,
      items: o.items,
      empty: o.empty,
      allowCreate: o.allowCreate,
      initial: o.initial,
      resolve: (v) => {
        ui.modal = null;
        resolve(v);
      },
    };
  });
}

export function infoDialog(title: string, text: string): Promise<void> {
  return new Promise((resolve) => {
    ui.modal = {
      kind: 'info',
      title,
      text,
      resolve: () => {
        ui.modal = null;
        resolve();
      },
    };
  });
}

export type { Key };
