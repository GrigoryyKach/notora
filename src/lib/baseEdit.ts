// Editing a cell of a base: the value is written into the note's frontmatter with the same code the properties
// table uses, so the YAML keeps its key order and comments and no other key is touched.

import { applyChange, coerce, inferType, setProp } from './properties';

export interface CellEdit {
  path: string;
  key: string;
  before: string;
  after: string;
}

/** The note text after setting `key` to `value`, or null when the header is not valid YAML. */
export function editCell(text: string, key: string, value: unknown, current: unknown): string | null {
  const type = inferType(key, current);
  const change = setProp(text, key, coerce(value, type));
  return change ? applyChange(text, change) : null;
}

/** Turns what the user typed into a value of the cell's current type. */
export function parseTyped(raw: string, current: unknown): unknown {
  if (typeof current === 'boolean') return raw === 'true';
  if (typeof current === 'number') {
    const n = Number(raw);
    return raw.trim() !== '' && Number.isFinite(n) ? n : raw;
  }
  if (Array.isArray(current)) return raw.split(',').map((s) => s.trim()).filter(Boolean);
  return raw;
}
