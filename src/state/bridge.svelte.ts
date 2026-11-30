// A handle on the editor that is on screen, so commands (hotkeys, palette, menus) can act on it without
// importing components. The editor pane registers itself here.

import type { EditorView } from '@codemirror/view';

export interface EditorHandle {
  view: EditorView;
  path: string;
  kind: 'note' | 'code';
  /** Focuses the big title (used right after "New note"). */
  focusTitle(): void;
  /** Adds a property to the open note and focuses its name. */
  addProperty(): void;
}

let current: EditorHandle | null = null;

export const bridge = {
  get handle(): EditorHandle | null {
    return current;
  },
  set(h: EditorHandle | null) {
    current = h;
  },
  /** Runs `fn` on the active editor; false when there is none. */
  run(fn: (h: EditorHandle) => void): boolean {
    if (!current) return false;
    fn(current);
    return true;
  },
};

/** Where to put the cursor once the note at `path` is shown (a link with `#heading` or `#^block`, a search hit). */
export interface Jump {
  path: string;
  line?: number;
  anchor?: string | null;
}

let pending: Jump | null = null;

/** Reactive tick so an editor that already shows the note notices a new jump. */
export const jumpState = $state({ n: 0 });

export function setJump(j: Jump | null) {
  pending = j;
  jumpState.n++;
}

/** Takes the jump for `path`, if one is waiting. */
export function takeJump(path: string): Jump | null {
  if (pending && pending.path === path) {
    const j = pending;
    pending = null;
    return j;
  }
  return null;
}

export function hasJump(path: string): boolean {
  return !!pending && pending.path === path;
}
