import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { en } from './en';
import { ru } from './ru';
import { uk } from './uk';
import { commands } from '../state/commands';
import { PROP_TYPES } from '../lib/properties';
import { vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

function sources(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...sources(p));
    else if (/\.(svelte|ts)$/.test(name) && !/\.test\.ts$/.test(name) && !p.includes(join('src', 'i18n'))) out.push(p);
  }
  return out;
}

const placeholders = (s: string) => [...s.matchAll(/\{([a-zA-Z]+)\}/g)].map((m) => m[1]).sort();

describe('translations', () => {
  const keys = Object.keys(en);

  it('every literal t("...") in the code exists', () => {
    const used = new Set<string>();
    for (const file of sources(join(process.cwd(), 'src'))) {
      const text = readFileSync(file, 'utf8');
      for (const m of text.matchAll(/\bt\('([a-zA-Z0-9_.]+)'/g)) used.add(m[1]);
      for (const m of text.matchAll(/label: '((?:mode|theme|startup|link|folder|trash|lang)\.[a-zA-Z]+)'/g)) used.add(m[1]);
    }
    const missing = [...used].filter((k) => !(k in en));
    expect(missing).toEqual([]);
  });

  it('keys built at run time exist', () => {
    const dynamic = [
      ...['empty', 'chars', 'ending', 'long', 'reserved', 'invalid'].map((c) => `name.${c}`),
      ...['not_found', 'exists', 'escape', 'invalid', 'protected', 'denied', 'is_dir', 'into_self', 'in_trash', 'no_vault', 'not_a_folder'].map((c) => `err.${c}`),
      ...PROP_TYPES.map((p) => `prop.type.${p}`),
      ...['download', 'digest', 'nodigest', 'package', 'install', 'restart', 'save'].map((c) => `update.err.${c}`),
      ...commands.map((c) => c.name),
      ...['general', 'editor', 'files', 'daily', 'templates', 'hotkeys', 'start', 'sync', 'about'].map((t) => `settings.${t}`),
    ];
    expect(dynamic.filter((k) => !(k in en))).toEqual([]);
  });

  it('Russian and Ukrainian have exactly the keys of English', () => {
    expect(Object.keys(ru).sort()).toEqual([...keys].sort());
    expect(Object.keys(uk).sort()).toEqual([...keys].sort());
  });

  it('placeholders match in every language', () => {
    for (const k of keys as (keyof typeof en)[]) {
      expect(placeholders(ru[k]), `ru ${k}`).toEqual(placeholders(en[k]));
      expect(placeholders(uk[k]), `uk ${k}`).toEqual(placeholders(en[k]));
    }
  });

  it('every setting has a name in each language', () => {
    for (const id of ['language', 'theme', 'startup', 'checkUpdates', 'defaultMode', 'fontFamily', 'fontSize', 'lineWidth', 'monoSource', 'spellcheck', 'autosaveMs', 'linkFormat', 'updateLinksOnRename', 'newNoteFolder', 'newNoteFixed', 'unresolvedFolder', 'attachmentsFolder', 'excludedFolders', 'trashMode', 'trashFolder', 'confirmDelete', 'dailyFolder', 'dailyFormat', 'dailyTemplate', 'templatesFolder', 'templateDateFormat', 'templateTimeFormat']) {
      expect(`set.${id}` in en && `set.${id}.d` in en, id).toBe(true);
    }
  });

  it('Russian and Ukrainian are translated, not copied', () => {
    const same = (['ru', 'uk'] as const).flatMap((lang) =>
      keys.filter((k) => {
        const t = (lang === 'ru' ? ru : uk)[k as keyof typeof en];
        const e = en[k as keyof typeof en];
        return t === e && /[a-z]{4,}/i.test(e.replace(/\{[^}]+\}/g, '')) && !k.startsWith('lang.');
      }),
    );
    // Words that are written the same way on purpose.
    expect(same.filter((k) => !['theme.light'].includes(k))).toEqual([]);
  });
});
