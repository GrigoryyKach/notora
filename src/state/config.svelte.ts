// App-wide settings (language, theme, recent vaults, hotkeys): loaded at start, saved shortly after any change.

import { api } from '../api';
import { i18n, pickLanguage } from '../i18n/index.svelte';
import type { AppConfig, RecentVault } from '../types';
import { defaultConfig, mergeDefaults } from './defaults';

export const cfg = $state<AppConfig>({ ...defaultConfig });

let timer: ReturnType<typeof setTimeout> | null = null;

export function loadConfig(text: string | null, markerLanguage: string | null) {
  let stored: unknown = null;
  try {
    stored = text ? JSON.parse(text) : null;
  } catch {
    stored = null;
  }
  Object.assign(cfg, mergeDefaults(defaultConfig, stored));
  // `language` has no default on purpose: the launcher's marker decides on the first run, then the choice is saved.
  const lang = pickLanguage((stored as { language?: unknown } | null)?.language, markerLanguage);
  cfg.language = lang;
  i18n.lang = lang;
  if (Array.isArray((stored as { recent?: unknown } | null)?.recent)) {
    cfg.recent = ((stored as { recent: RecentVault[] }).recent).filter((r) => typeof r?.path === 'string').slice(0, 20);
  }
  if (!(stored as { language?: unknown } | null)?.language) saveConfigSoon();
}

export function saveConfigSoon() {
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => void saveConfigNow(), 300);
}

export async function saveConfigNow() {
  if (timer) clearTimeout(timer);
  timer = null;
  try {
    await api.saveConfig(JSON.stringify($state.snapshot(cfg), null, 2));
  } catch {
    // The config folder may be read-only; the app keeps working with what it has.
  }
}

export function setLanguage(lang: AppConfig['language']) {
  if (!lang) return;
  cfg.language = lang;
  i18n.lang = lang;
  saveConfigSoon();
}

export function applyTheme() {
  const root = document.documentElement;
  if (cfg.theme === 'system') root.removeAttribute('data-theme');
  else root.setAttribute('data-theme', cfg.theme);
}

export function rememberVault(path: string, name: string) {
  cfg.recent = [{ path, name, opened: Date.now() }, ...cfg.recent.filter((r) => r.path !== path)].slice(0, 20);
  cfg.lastVault = path;
  saveConfigSoon();
}

export function forgetVault(path: string) {
  cfg.recent = cfg.recent.filter((r) => r.path !== path);
  if (cfg.lastVault === path) cfg.lastVault = null;
  saveConfigSoon();
}

/** Whether the app is showing its dark theme right now (the setting, or the system when it is `system`). */
export function isDark(): boolean {
  if (cfg.theme === 'dark') return true;
  if (cfg.theme === 'light') return false;
  return typeof matchMedia === 'function' && matchMedia('(prefers-color-scheme: dark)').matches;
}
