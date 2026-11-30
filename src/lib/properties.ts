// Frontmatter ("properties") as data: find the block, read typed values, and produce the text change that
// sets, renames or removes a property. Comments and key order in the YAML are kept (the `yaml` package's
// document API), so the properties UI never mangles a hand-written header.

import { parseDocument, isMap, isSeq, Scalar, type Document } from 'yaml';

export type PropType = 'text' | 'list' | 'number' | 'checkbox' | 'date' | 'datetime' | 'tags' | 'aliases';

export const PROP_TYPES: PropType[] = ['text', 'list', 'number', 'checkbox', 'date', 'datetime', 'tags', 'aliases'];

export interface FrontmatterInfo {
  /** Offset where the block starts (always 0). */
  from: number;
  /** Offset just after the closing line, including its line break. */
  to: number;
  yaml: string;
}

const FM = /^---[ \t]*\r?\n(?:([\s\S]*?)\r?\n)?(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/;

export function findFrontmatter(doc: string): FrontmatterInfo | null {
  const m = FM.exec(doc);
  if (!m) return null;
  return { from: 0, to: m[0].length, yaml: m[1] ?? '' };
}

export interface Prop {
  key: string;
  value: unknown;
  type: PropType;
}

export interface TextChange {
  from: number;
  to: number;
  insert: string;
}

const DATE = /^\d{4}-\d{2}-\d{2}$/;
const DATETIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?$/;

export function inferType(key: string, value: unknown, known: Record<string, PropType> = {}): PropType {
  if (known[key]) return known[key];
  const k = key.toLowerCase();
  if (k === 'tags' || k === 'tag') return 'tags';
  if (k === 'aliases' || k === 'alias') return 'aliases';
  if (typeof value === 'boolean') return 'checkbox';
  if (typeof value === 'number') return 'number';
  if (Array.isArray(value)) return 'list';
  if (typeof value === 'string') {
    if (DATE.test(value)) return 'date';
    if (DATETIME.test(value)) return 'datetime';
  }
  return 'text';
}

function parse(yaml: string): Document.Parsed | null {
  const d = parseDocument(yaml, { keepSourceTokens: false });
  return d.errors.length ? null : d;
}

/** The properties of a note in file order. An unparsable header gives `null` (the UI then offers the raw YAML only). */
export function readProps(doc: string, known: Record<string, PropType> = {}): Prop[] | null {
  const fm = findFrontmatter(doc);
  if (!fm) return [];
  const d = parse(fm.yaml);
  if (!d) return null;
  const js = d.toJS();
  if (js === null || js === undefined) return [];
  if (typeof js !== 'object' || Array.isArray(js)) return null;
  return Object.entries(js as Record<string, unknown>).map(([key, value]) => ({ key, value, type: inferType(key, value, known) }));
}

/** Converts a value to the shape the type stores. */
export function coerce(value: unknown, type: PropType): unknown {
  switch (type) {
    case 'checkbox':
      return value === true || value === 'true';
    case 'number': {
      if (value === '' || value === null || value === undefined) return null;
      const n = Number(value);
      return Number.isFinite(n) ? n : null;
    }
    case 'list':
    case 'tags':
    case 'aliases': {
      if (Array.isArray(value)) return value.map(String);
      if (value === null || value === undefined || value === '') return [];
      return String(value)
        .split(',')
        .map((s) => s.trim().replace(type === 'tags' ? /^#/ : /^$/, ''))
        .filter(Boolean);
    }
    case 'date':
    case 'datetime':
    case 'text':
      if (Array.isArray(value)) return value.join(', ');
      return value === null || value === undefined ? '' : String(value);
  }
}

function render(d: Document): string {
  const out = d.toString({ lineWidth: 0, flowCollectionPadding: false });
  return out.endsWith('\n') ? out : out + '\n';
}

function change(doc: string, fm: FrontmatterInfo | null, d: Document): TextChange {
  const empty = d.contents === null || (isMap(d.contents) && d.contents.items.length === 0);
  const block = empty ? '' : `---\n${render(d)}---\n`;
  const nl = doc.includes('\r\n') ? '\r\n' : '\n';
  const text = nl === '\n' ? block : block.replace(/\n/g, '\r\n');
  return fm ? { from: fm.from, to: fm.to, insert: text } : { from: 0, to: 0, insert: text };
}

function open(doc: string): { fm: FrontmatterInfo | null; d: Document } | null {
  const fm = findFrontmatter(doc);
  if (!fm) return { fm: null, d: parseDocument('{}\n') };
  const d = parse(fm.yaml);
  if (!d) return null;
  if (d.contents === null) d.contents = d.createNode({}) as never;
  if (!isMap(d.contents)) return null;
  return { fm, d };
}

/** Sets (or adds) a property. Returns null when the header is not valid YAML. */
export function setProp(doc: string, key: string, value: unknown): TextChange | null {
  const o = open(doc);
  if (!o) return null;
  if (o.fm === null) o.d.contents = o.d.createNode({}) as never;
  const existing = o.d.get(key, true);
  if (value === null || value === undefined || value === '') {
    // Keep the key with an empty value rather than dropping what the user just added.
    o.d.set(key, new Scalar(null));
  } else if (Array.isArray(value)) {
    const seq = o.d.createNode(value);
    seq.flow = existing && isSeq(existing) ? existing.flow : value.length <= 3;
    o.d.set(key, seq);
  } else {
    o.d.set(key, value);
  }
  return change(doc, o.fm, o.d);
}

export function removeProp(doc: string, key: string): TextChange | null {
  const o = open(doc);
  if (!o || !o.fm) return null;
  o.d.delete(key);
  return change(doc, o.fm, o.d);
}

/** Renames a key, keeping its position and value. */
export function renameProp(doc: string, from: string, to: string): TextChange | null {
  const o = open(doc);
  if (!o || !o.fm || !isMap(o.d.contents)) return null;
  if (from !== to && o.d.has(to)) return null;
  for (const pair of o.d.contents.items) {
    if (pair.key instanceof Scalar ? pair.key.value === from : String(pair.key) === from) {
      if (pair.key instanceof Scalar) pair.key.value = to;
      else pair.key = new Scalar(to);
    }
  }
  return change(doc, o.fm, o.d);
}

/** Applies a text change to a string (for tests and for the preview of a rename). */
export function applyChange(doc: string, c: TextChange): string {
  return doc.slice(0, c.from) + c.insert + doc.slice(c.to);
}
