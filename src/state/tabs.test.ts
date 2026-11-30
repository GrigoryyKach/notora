import { describe, expect, it } from 'vitest';
import { TabsStore } from './tabs.svelte';

function store() {
  return new TabsStore();
}

describe('tabs', () => {
  it('opens a file in the active tab and keeps a history for back and forward', () => {
    const s = store();
    s.open('a.md');
    s.open('b.md');
    s.open('c.md');
    expect(s.tabs).toHaveLength(1);
    expect(s.active?.path).toBe('c.md');
    s.back();
    expect(s.active?.path).toBe('b.md');
    s.back();
    expect(s.active?.path).toBe('a.md');
    expect(s.canBack()).toBe(false);
    s.forward();
    expect(s.active?.path).toBe('b.md');
    // Opening something new drops the forward history.
    s.open('d.md');
    expect(s.canForward()).toBe(false);
    expect(s.active?.history).toEqual(['a.md', 'b.md', 'd.md']);
  });

  it('opens a new tab on request, and focuses a file that is already open', () => {
    const s = store();
    s.open('a.md');
    s.open('b.md', { newTab: true });
    expect(s.tabs.map((t) => t.path)).toEqual(['a.md', 'b.md']);
    s.open('a.md', { newTab: true });
    expect(s.tabs).toHaveLength(2);
    expect(s.active?.path).toBe('a.md');
  });

  it('never replaces a pinned tab', () => {
    const s = store();
    s.open('a.md');
    s.togglePin(s.active!.id);
    s.open('b.md');
    expect(s.tabs.map((t) => t.path)).toEqual(['a.md', 'b.md']);
    expect(s.tabs[0].pinned).toBe(true);
    expect(s.close(s.tabs[0].id)).toBe(false);
    expect(s.tabs).toHaveLength(2);
  });

  it('reorders tabs inside the pinned and unpinned groups', () => {
    const s = store();
    for (const p of ['a.md', 'b.md', 'c.md', 'd.md']) s.open(p, { newTab: true });
    s.move(s.tabs[3].id, 0);
    expect(s.tabs.map((t) => t.path)).toEqual(['d.md', 'a.md', 'b.md', 'c.md']);
    s.togglePin(s.tabs.find((t) => t.path === 'c.md')!.id);
    expect(s.tabs.map((t) => t.path)).toEqual(['c.md', 'd.md', 'a.md', 'b.md']);
    s.move(s.tabs[3].id, 0);
    expect(s.tabs.map((t) => t.path)).toEqual(['c.md', 'b.md', 'd.md', 'a.md']);
  });

  it('closes with the middle neighbour active and reopens in reverse order', () => {
    const s = store();
    for (const p of ['a.md', 'b.md', 'c.md']) s.open(p, { newTab: true });
    s.activate(s.tabs[1].id);
    s.close(s.tabs[1].id);
    expect(s.active?.path).toBe('c.md');
    s.close(s.active!.id);
    expect(s.active?.path).toBe('a.md');
    expect(s.reopen()?.path).toBe('c.md');
    expect(s.reopen()?.path).toBe('b.md');
    expect(s.reopen()).toBeNull();
    expect(s.tabs.map((t) => t.path)).toEqual(['a.md', 'c.md', 'b.md']);
  });

  it('cycles through tabs', () => {
    const s = store();
    for (const p of ['a.md', 'b.md', 'c.md']) s.open(p, { newTab: true });
    s.next(1);
    expect(s.active?.path).toBe('a.md');
    s.next(-1);
    expect(s.active?.path).toBe('c.md');
  });

  it('follows renames and drops deleted files', () => {
    const s = store();
    s.open('dir/a.md');
    s.open('dir/b.md', { newTab: true });
    s.open('z.md', { newTab: true });
    s.renamePaths('dir', 'moved');
    expect(s.tabs.map((t) => t.path)).toEqual(['moved/a.md', 'moved/b.md', 'z.md']);
    s.removePaths(['moved']);
    expect(s.tabs.map((t) => t.path)).toEqual(['z.md']);
    expect(s.activeId).toBe(s.tabs[0].id);
  });

  it('closes other tabs but keeps pinned ones', () => {
    const s = store();
    for (const p of ['a.md', 'b.md', 'c.md']) s.open(p, { newTab: true });
    s.togglePin(s.tabs[0].id);
    s.closeOthers(s.tabs[2].id);
    expect(s.tabs.map((t) => t.path)).toEqual(['a.md', 'c.md']);
  });
});
