// UI strings in English, Russian and Ukrainian. `t` reads the reactive `i18n.lang`, so a component that calls it
// in its markup re-renders when the language changes.

import type { Lang } from '../types';
import { en } from './en';
import { ru } from './ru';
import { uk } from './uk';

export type Key = keyof typeof en;

const dicts: Record<Lang, Record<Key, string>> = { en, ru, uk };

export const LANGS: { id: Lang; name: string }[] = [
  { id: 'en', name: 'English' },
  { id: 'ru', name: 'Русский' },
  { id: 'uk', name: 'Українська' },
];

export const i18n = $state<{ lang: Lang }>({ lang: 'en' });

export const isLang = (v: unknown): v is Lang => v === 'en' || v === 'ru' || v === 'uk';

export function t(key: Key, vars?: Record<string, string | number>): string {
  let s = dicts[i18n.lang][key] ?? en[key] ?? key;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}

/** `t` for keys built at run time (callout names, error codes). Unknown keys come back as they are. */
export function tr(key: string, vars?: Record<string, string | number>): string {
  return key in en ? t(key as Key, vars) : key;
}

export function pickLanguage(configured: unknown, marker: unknown): Lang {
  if (isLang(configured)) return configured;
  if (isLang(marker)) return marker;
  return 'en';
}
