// Open documents: the text of each open file, autosave, and what happens when the file changes on disk.
//
// A file changed outside the app is loaded silently when there are no unsaved edits. When there are, nothing
// is overwritten: the document is marked as conflicting and the user chooses (keep mine, take theirs, or
// keep both). One document per path, whatever the number of tabs that show it.

import type { EditorState } from '@codemirror/state';
import { api } from '../api';
import { vault } from './vault.svelte';
import { writing } from './stats.svelte';

export interface Doc {
  path: string;
  /** The text as the editor has it. */
  text: string;
  /** The text as last read from or written to disk. */
  saved: string;
  mtime: number;
  /** Editor state kept while the document is not shown. */
  state: EditorState | null;
  timer: ReturnType<typeof setTimeout> | null;
  saving: boolean;
}

export interface DocFlags {
  dirty: boolean;
  /** Disk text that differs from the unsaved editor text. */
  conflict: string | null;
  /** The file disappeared from disk while it had unsaved edits. */
  missing: boolean;
  error: string | null;
  /** Bumped when the text was replaced from disk, so the editor reloads it. */
  rev: number;
}

class DocsStore {
  private map = new Map<string, Doc>();
  flags = $state<Record<string, DocFlags>>({});
  /** Bumped on every edit, for panels that follow the text (the outline). */
  textTick = $state(0);

  /** Paths of every document that is loaded. */
  paths(): string[] {
    return [...this.map.keys()];
  }

  get(path: string): Doc | undefined {
    return this.map.get(path);
  }

  flag(path: string): DocFlags {
    return this.flags[path] ?? { dirty: false, conflict: null, missing: false, error: null, rev: 0 };
  }

  private setFlag(path: string, patch: Partial<DocFlags>) {
    this.flags[path] = { ...this.flag(path), ...patch };
  }

  /** Reads the file on first use. */
  async ensure(path: string): Promise<Doc> {
    const have = this.map.get(path);
    if (have) return have;
    const r = await api.read(path);
    const doc: Doc = { path, text: r.text, saved: r.text, mtime: r.mtime, state: null, timer: null, saving: false };
    this.map.set(path, doc);
    writing.baseline(path, r.text);
    this.setFlag(path, { dirty: false, conflict: null, missing: false, error: null });
    return doc;
  }

  /** The editor changed the text. */
  edit(path: string, text: string) {
    const d = this.map.get(path);
    if (!d) return;
    d.text = text;
    this.textTick++;
    const dirty = text !== d.saved;
    if (dirty !== this.flag(path).dirty) this.setFlag(path, { dirty });
    if (dirty) this.schedule(d);
    else if (d.timer) {
      clearTimeout(d.timer);
      d.timer = null;
    }
  }

  private schedule(d: Doc) {
    if (d.timer) clearTimeout(d.timer);
    d.timer = setTimeout(() => void this.save(d.path), Math.max(200, vault.settings.autosaveMs));
  }

  async save(path: string): Promise<boolean> {
    const d = this.map.get(path);
    if (!d) return true;
    if (d.timer) {
      clearTimeout(d.timer);
      d.timer = null;
    }
    const f = this.flag(path);
    if (d.text === d.saved && !f.missing) return true;
    if (f.conflict !== null) return false;
    if (d.saving) {
      this.schedule(d);
      return false;
    }
    d.saving = true;
    const text = d.text;
    try {
      d.mtime = await api.write(path, text);
      d.saved = text;
      writing.record(path, text);
      this.setFlag(path, { dirty: d.text !== d.saved, missing: false, error: null });
      if (d.text !== d.saved) this.schedule(d);
      return true;
    } catch (e) {
      this.setFlag(path, { error: String(e) });
      return false;
    } finally {
      d.saving = false;
    }
  }

  async saveAll() {
    await Promise.all([...this.map.keys()].map((p) => this.save(p)));
  }

  /** Stops tracking a document (its last tab closed). Unsaved text is written first. */
  async release(path: string) {
    await this.save(path);
    const d = this.map.get(path);
    if (d?.timer) clearTimeout(d.timer);
    this.map.delete(path);
    delete this.flags[path];
  }

  /** Replaces the text from outside the editor (a ticked task in a query result): the editor reloads and the text is saved. */
  setText(path: string, text: string) {
    const d = this.map.get(path);
    if (!d) return;
    d.text = text;
    d.state = null;
    this.textTick++;
    this.setFlag(path, { rev: this.flag(path).rev + 1, dirty: text !== d.saved });
    if (text !== d.saved) this.schedule(d);
  }

  rename(from: string, to: string) {
    const fix = (p: string) => (p === from ? to : p.startsWith(from + '/') ? to + p.slice(from.length) : p);
    for (const [p, d] of [...this.map]) {
      const np = fix(p);
      if (np === p) continue;
      this.map.delete(p);
      d.path = np;
      this.map.set(np, d);
      writing.rename(p, np);
      this.flags[np] = this.flags[p];
      delete this.flags[p];
    }
  }

  /** The file is gone on purpose (deleted from the tree): forget it without saving. */
  forget(paths: string[]) {
    const gone = (p: string) => paths.some((q) => p === q || p.startsWith(q + '/'));
    for (const p of [...this.map.keys()]) {
      if (!gone(p)) continue;
      const d = this.map.get(p);
      if (d?.timer) clearTimeout(d.timer);
      this.map.delete(p);
      delete this.flags[p];
    }
  }

  /** Called for paths the watcher reported. Returns the open paths that no longer exist and had no unsaved edits. */
  async external(paths: string[]): Promise<string[]> {
    const gone: string[] = [];
    for (const p of paths) {
      const d = this.map.get(p);
      if (!d || d.saving) continue;
      try {
        const r = await api.read(p);
        if (r.text === d.saved) {
          d.mtime = r.mtime;
          continue;
        }
        if (d.text === d.saved) {
          // No unsaved edits: take the new text.
          d.text = r.text;
          d.saved = r.text;
          d.mtime = r.mtime;
          d.state = null;
          this.setFlag(p, { dirty: false, conflict: null, rev: this.flag(p).rev + 1 });
        } else if (r.text === d.text) {
          d.saved = r.text;
          this.setFlag(p, { dirty: false, conflict: null });
        } else {
          this.setFlag(p, { conflict: r.text });
        }
      } catch (e) {
        if (String(e).includes('not_found')) {
          if (d.text === d.saved) gone.push(p);
          else this.setFlag(p, { missing: true });
        }
      }
    }
    return gone;
  }

  // ───────────── conflict choices ─────────────

  /** Keep the editor's text and overwrite the file. */
  async keepMine(path: string) {
    this.setFlag(path, { conflict: null });
    await this.save(path);
  }

  /** Drop the unsaved text and load the file's. */
  takeTheirs(path: string) {
    const d = this.map.get(path);
    const theirs = this.flag(path).conflict;
    if (!d || theirs === null) return;
    d.text = theirs;
    d.saved = theirs;
    d.state = null;
    this.setFlag(path, { dirty: false, conflict: null, rev: this.flag(path).rev + 1 });
  }

  /** The disk text, for saving it as a separate file next to the note (the "keep both" choice). */
  diskText(path: string): string | null {
    return this.flag(path).conflict;
  }

  clearConflict(path: string) {
    this.setFlag(path, { conflict: null });
  }
}

export const docs = new DocsStore();
