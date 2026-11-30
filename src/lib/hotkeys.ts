// Key combos as strings like "Ctrl+Shift+F": turning keyboard events into them, showing them, finding conflicts.

const NAMES: Record<string, string> = {
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ' ': 'Space',
  Escape: 'Esc',
  Delete: 'Del',
};

const MODIFIER_KEYS = new Set(['Control', 'Shift', 'Alt', 'Meta', 'AltGraph']);

const CODES: Record<string, string> = {
  Comma: ',',
  Period: '.',
  Slash: '/',
  Backslash: '\\',
  BracketLeft: '[',
  BracketRight: ']',
  Minus: '-',
  Equal: '=',
};

export interface KeyLike {
  key: string;
  code?: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/** The combo of a keyboard event, or null for a bare modifier press. */
export function comboOf(e: KeyLike): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  let key = e.key;
  // With Alt or Ctrl held the produced character can differ from the physical key; use the code for letters and digits.
  if (e.code) {
    const m = /^Key([A-Z])$/.exec(e.code) ?? /^Digit([0-9])$/.exec(e.code);
    if (m) key = m[1];
    else if (CODES[e.code]) key = CODES[e.code];
  }
  key = NAMES[key] ?? (key.length === 1 ? key.toUpperCase() : key);
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  parts.push(key);
  return parts.join('+');
}

/** A combo can be bound when it has a modifier or is a function key. */
export function isUsable(combo: string): boolean {
  const parts = combo.split('+');
  return parts.length > 1 || /^F\d{1,2}$/.test(parts[0]);
}

export function formatCombo(combo: string): string {
  return combo.replace(/\+Left$/, '+←').replace(/\+Right$/, '+→').replace(/\+Up$/, '+↑').replace(/\+Down$/, '+↓');
}

export interface Binding {
  id: string;
  keys: string[];
}

/** The ids of other commands that already use `combo`. */
export function conflicts(combo: string, own: string, bindings: Binding[]): string[] {
  return bindings.filter((b) => b.id !== own && b.keys.includes(combo)).map((b) => b.id);
}
