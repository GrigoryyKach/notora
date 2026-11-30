// Builds the CodeMirror state of a tab: notes (three modes) and code files.

import { closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { LanguageDescription, bracketMatching, indentOnInput } from '@codemirror/language';
import { languages } from '@codemirror/language-data';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { Compartment, EditorState, type Extension } from '@codemirror/state';
import { EditorView, drawSelection, highlightActiveLine, keymap, lineNumbers, placeholder } from '@codemirror/view';
import { findExtension } from './findPanel';
import { completionExtension, type CompletionSource } from './complete';
import { previewEnv, type PreviewEnv } from './env';
import { linkInteractions } from './interactions';
import { livePreview, previewOn } from './livePreview';
import { highlightExtension, markdownSupport } from './markdown';
import { pairExtensions, type PairOptions } from './pairs';
import type { ViewMode } from '../types';

/** Reconfigured when the view mode of a tab changes. */
export const modeSlot = new Compartment();
/** Reconfigured when the language of a code file has loaded. */
export const languageSlot = new Compartment();
/** Reconfigured when spellcheck or the font settings change. */
export const attrSlot = new Compartment();
/** Reconfigured when the auto-pair settings change. */
export const pairSlot = new Compartment();

export function modeExtension(mode: ViewMode, env: PreviewEnv): Extension {
  if (mode === 'source') return [previewOn.of(false)];
  if (mode === 'live') return [previewOn.of(true), previewEnv.of({ ...env, reading: false })];
  return [previewOn.of(true), previewEnv.of({ ...env, reading: true }), EditorState.readOnly.of(true), EditorView.editable.of(false)];
}

export function attrExtension(spellcheck: boolean): Extension {
  return EditorView.contentAttributes.of({ spellcheck: spellcheck ? 'true' : 'false', autocorrect: 'off', autocapitalize: 'off' });
}

export interface NoteStateOptions {
  doc: string;
  mode: ViewMode;
  env: PreviewEnv;
  completion: CompletionSource;
  spellcheck: boolean;
  pairs: PairOptions;
  onChange: (doc: string) => void;
  onSelect?: () => void;
  /** Placeholder shown in an empty note. */
  hint?: string;
}

export function noteState(o: NoteStateOptions): EditorState {
  return EditorState.create({
    doc: o.doc,
    extensions: [
      history(),
      drawSelection(),
      indentOnInput(),
      bracketMatching(),
      highlightSelectionMatches(),
      findExtension(),
      EditorView.lineWrapping,
      markdownSupport(),
      highlightExtension,
      livePreview(),
      linkInteractions,
      completionExtension(o.completion),
      pairSlot.of(pairExtensions(o.pairs)),
      keymap.of([...defaultKeymap, ...searchKeymap, ...historyKeymap, indentWithTab]),
      attrSlot.of(attrExtension(o.spellcheck)),
      modeSlot.of(modeExtension(o.mode, o.env)),
      o.hint ? placeholder(o.hint) : [],
      EditorView.updateListener.of((u) => {
        if (u.docChanged) o.onChange(u.state.doc.toString());
        if (u.selectionSet || u.docChanged) o.onSelect?.();
      }),
    ],
  });
}

export interface CodeStateOptions {
  doc: string;
  name: string;
  spellcheck: boolean;
  onChange: (doc: string) => void;
  onSelect?: () => void;
}

/** A code file: line numbers and the language chosen by the file name, loaded on demand. */
export function codeState(o: CodeStateOptions): { state: EditorState; load: Promise<Extension | null> } {
  const desc = LanguageDescription.matchFilename(languages, o.name.endsWith('.base') ? 'x.yaml' : o.name);
  const state = EditorState.create({
    doc: o.doc,
    extensions: [
      lineNumbers(),
      history(),
      drawSelection(),
      highlightActiveLine(),
      indentOnInput(),
      bracketMatching(),
      closeBrackets(),
      highlightSelectionMatches(),
      findExtension(),
      highlightExtension,
      keymap.of([...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, indentWithTab]),
      languageSlot.of([]),
      attrSlot.of(attrExtension(false)),
      EditorView.updateListener.of((u) => {
        if (u.docChanged) o.onChange(u.state.doc.toString());
        if (u.selectionSet || u.docChanged) o.onSelect?.();
      }),
    ],
  });
  const load = desc ? desc.load().then((s) => s as Extension).catch(() => null) : Promise.resolve(null);
  return { state, load };
}

/** The language picker of "New code file": common languages with the extension each one creates. */
export interface CodeLanguage {
  name: string;
  ext: string;
}

export const CODE_LANGUAGES: CodeLanguage[] = [
  { name: 'Plain text', ext: 'txt' },
  { name: 'JavaScript', ext: 'js' },
  { name: 'TypeScript', ext: 'ts' },
  { name: 'JSX', ext: 'jsx' },
  { name: 'TSX', ext: 'tsx' },
  { name: 'JSON', ext: 'json' },
  { name: 'HTML', ext: 'html' },
  { name: 'CSS', ext: 'css' },
  { name: 'SCSS', ext: 'scss' },
  { name: 'Python', ext: 'py' },
  { name: 'Rust', ext: 'rs' },
  { name: 'Go', ext: 'go' },
  { name: 'Java', ext: 'java' },
  { name: 'Kotlin', ext: 'kt' },
  { name: 'C', ext: 'c' },
  { name: 'C++', ext: 'cpp' },
  { name: 'C#', ext: 'cs' },
  { name: 'Ruby', ext: 'rb' },
  { name: 'PHP', ext: 'php' },
  { name: 'Swift', ext: 'swift' },
  { name: 'Lua', ext: 'lua' },
  { name: 'SQL', ext: 'sql' },
  { name: 'Shell', ext: 'sh' },
  { name: 'PowerShell', ext: 'ps1' },
  { name: 'Batch', ext: 'bat' },
  { name: 'YAML', ext: 'yaml' },
  { name: 'TOML', ext: 'toml' },
  { name: 'XML', ext: 'xml' },
  { name: 'INI', ext: 'ini' },
  { name: 'CSV', ext: 'csv' },
  { name: 'LaTeX', ext: 'tex' },
  { name: 'Vue', ext: 'vue' },
  { name: 'Svelte', ext: 'svelte' },
];
