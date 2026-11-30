// Path helpers for vault-relative paths (always `/`-separated) and file-name rules (same as the Rust side).

export const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export const basename = (p: string) => p.slice(p.lastIndexOf('/') + 1);
export const dirname = (p: string) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '');
export const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

export function extOf(name: string): string {
  const i = name.lastIndexOf('.');
  return i > 0 ? name.slice(i + 1).toLowerCase() : '';
}

/** File name without its last extension. */
export function stemOf(name: string): string {
  const i = name.lastIndexOf('.');
  return i > 0 ? name.slice(0, i) : name;
}

export const isMd = (p: string) => extOf(p) === 'md';

/** The name shown for a file: notes, bases, boards and drawings without their extension. */
export function labelOf(name: string): string {
  if (/\.excalidraw\.md$/i.test(name)) return name.slice(0, -'.excalidraw.md'.length);
  if (/\.(md|base|canvas|excalidraw)$/i.test(name)) return stemOf(name);
  return name;
}

const IMAGE = new Set(['png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'bmp', 'avif', 'ico']);
export const isImage = (p: string) => IMAGE.has(extOf(p));
export const isPdf = (p: string) => extOf(p) === 'pdf';

/** Extensions opened in the code editor besides Markdown. */
const CODE = new Set([
  'txt', 'json', 'js', 'mjs', 'cjs', 'ts', 'tsx', 'jsx', 'css', 'scss', 'html', 'htm', 'xml', 'yaml', 'yml', 'toml', 'ini', 'csv',
  'py', 'rs', 'go', 'java', 'kt', 'c', 'h', 'cpp', 'hpp', 'cs', 'rb', 'php', 'sh', 'bash', 'ps1', 'bat', 'sql', 'lua', 'swift', 'vue', 'svelte', 'tex', 'log', 'env',
]);
export const isCode = (p: string) => CODE.has(extOf(p));

/** `.excalidraw` drawings, and Obsidian's `.excalidraw.md` notes (read-only here). */
export const isDrawing = (p: string) => /\.excalidraw(\.md)?$/i.test(p);
/** `.canvas` boards (JSON Canvas). */
export const isBoard = (p: string) => extOf(p) === 'canvas';

export type FileKind = 'note' | 'code' | 'image' | 'pdf' | 'other' | 'base' | 'start' | 'canvas' | 'board';

/** The pseudo path of the start page tab. */
export const START_PATH = '::start';

export function kindOf(p: string): FileKind {
  if (p === START_PATH) return 'start';
  if (extOf(p) === 'base') return 'base';
  if (isDrawing(p)) return 'canvas';
  if (isBoard(p)) return 'board';
  if (isMd(p)) return 'note';
  if (isImage(p)) return 'image';
  if (isPdf(p)) return 'pdf';
  if (isCode(p)) return 'code';
  return 'other';
}

export type NameProblem = 'empty' | 'chars' | 'ending' | 'long' | 'reserved' | 'invalid';

/** `null` when the name is fine, otherwise a code that maps to the `name.*` strings. */
export function validateName(name: string): NameProblem | null {
  if (!name.trim()) return 'empty';
  if (name === '.' || name === '..') return 'invalid';
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f<>:"/\\|?*]/.test(name)) return 'chars';
  if (name.endsWith('.') || name.endsWith(' ')) return 'ending';
  if ([...name].length > 200) return 'long';
  if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i.test(name.split('.')[0])) return 'reserved';
  return null;
}

export const compareNames = (a: string, b: string) => collator.compare(a, b);

/** Path of `p` after moving its prefix `from` to `to`. */
export function reparent(p: string, from: string, to: string): string {
  if (p === from) return to;
  return p.startsWith(from + '/') ? to + p.slice(from.length) : p;
}

export const isInside = (p: string, folder: string) => folder === '' || p === folder || p.startsWith(folder + '/');
