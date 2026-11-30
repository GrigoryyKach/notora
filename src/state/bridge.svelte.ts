// A handle on the editor that is on screen, so commands (hotkeys, palette, menus) can act on it without
// importing components. The editor pane registers itself here.

import type { EditorView } from '@codemirror/view';

export interface EditorHandle {
  /** The pane that shows this editor. */
  paneId: string;
  view: EditorView;
  path: string;
  kind: 'note' | 'code';
  /** Focuses the big title (used right after "New note"). */
  focusTitle(): void;
  /** Adds a property to the open note and focuses its name. */
  addProperty(): void;
}

// One handle per pane; the commands act on the one of the active pane.
const handles = new Map<string, EditorHandle>();
let last: EditorHandle | null = null;
let activeId: () => string = () => '';

/** The workspace tells the bridge which pane is active. */
export function bindActivePane(f: () => string) {
  activeId = f;
}

export const bridge = {
  get handle(): EditorHandle | null {
    return handles.get(activeId()) ?? last;
  },
  set(h: EditorHandle | null) {
    if (!h) return;
    handles.set(h.paneId, h);
    last = h;
  },
  /** An editor went away. */
  clear(view: EditorView) {
    for (const [k, v] of handles) if (v.view === view) handles.delete(k);
    if (last?.view === view) last = [...handles.values()].pop() ?? null;
  },
  /** Runs `fn` on the active editor; false when there is none. */
  run(fn: (h: EditorHandle) => void): boolean {
    const h = this.handle;
    if (!h) return false;
    fn(h);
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
