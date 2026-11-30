// Link resolution in the UI (styling of unresolved links, opening a link without a round trip).
// Mirrors `Index::resolve` in src-tauri/src/index.rs: Obsidian's rules.

import { basename, dirname, isMd, stemOf } from './paths';

export interface Resolution {
  path: string | null;
  ambiguous: boolean;
}

function normalizeJoin(dir: string, rel: string): string | null {
  const parts = dir.split('/').filter(Boolean);
  for (const seg of rel.split('/')) {
    if (seg === '' || seg === '.') continue;
    if (seg === '..') {
      if (parts.pop() === undefined) return null;
    } else parts.push(seg);
  }
  return parts.join('/');
}

export class LinkIndex {
  private lowerPaths = new Map<string, string>();
  private names = new Map<string, string[]>();

  constructor(public readonly files: string[]) {
    for (const p of files) {
      this.lowerPaths.set(p.toLowerCase(), p);
      const fname = basename(p).toLowerCase();
      if (isMd(p)) this.push(stemOf(fname), p);
      this.push(fname, p);
    }
  }

  private push(key: string, p: string) {
    const v = this.names.get(key);
    if (v) v.push(p);
    else this.names.set(key, [p]);
  }

  private lookup(p: string): string | null {
    const l = p.replace(/^\/+|\/+$/g, '').toLowerCase();
    return this.lowerPaths.get(l) ?? this.lowerPaths.get(l + '.md') ?? null;
  }

  private pick(cands: string[], from: string): Resolution {
    if (cands.length === 0) return { path: null, ambiguous: false };
    const fromDir = dirname(from).toLowerCase();
    const key = (p: string) => [dirname(p).toLowerCase() !== fromDir ? 1 : 0, p.split('/').length, p.toLowerCase()] as const;
    const sorted = [...cands].sort((a, b) => {
      const ka = key(a);
      const kb = key(b);
      return ka[0] - kb[0] || ka[1] - kb[1] || (ka[2] < kb[2] ? -1 : ka[2] > kb[2] ? 1 : 0);
    });
    return { path: sorted[0], ambiguous: sorted.length > 1 };
  }

  resolve(target: string, from: string): Resolution {
    const t = target.trim().replace(/\\/g, '/');
    if (!t) return { path: from, ambiguous: false };
    if (t.startsWith('./') || t.startsWith('../')) {
      const j = normalizeJoin(dirname(from), t);
      const p = j === null ? null : this.lookup(j);
      return { path: p, ambiguous: false };
    }
    const clean = t.replace(/^\/+/, '');
    const key = clean.toLowerCase();
    if (key.includes('/')) {
      const exact = this.lookup(clean);
      if (exact) return { path: exact, ambiguous: false };
      const cands = this.files.filter((p) => {
        const l = p.toLowerCase();
        return l.endsWith('/' + key) || l.endsWith('/' + key + '.md');
      });
      return this.pick(cands, from);
    }
    const v = this.names.get(key);
    if (!v) return { path: null, ambiguous: false };
    return v.length === 1 ? { path: v[0], ambiguous: false } : this.pick(v, from);
  }

  /** The shortest text that still resolves to `path` from `from`: the name, or the path when the name is ambiguous. */
  shortest(path: string, from: string): string {
    const name = isMd(path) ? stemOf(basename(path)) : basename(path);
    const r = this.resolve(name, from);
    if (r.path === path) return name;
    return isMd(path) ? path.slice(0, -3) : path;
  }
}
