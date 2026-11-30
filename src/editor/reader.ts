// A small read-only rendering of Markdown text: used for embedded notes (`![[Note]]`) and the Ctrl-hover preview.

import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { previewEnv, type PreviewEnv } from './env';
import { linkInteractions } from './interactions';
import { livePreview, previewOn } from './livePreview';
import { highlightExtension, markdownSupport } from './markdown';

export function mountReader(host: HTMLElement, text: string, env: PreviewEnv): () => void {
  const view = new EditorView({
    parent: host,
    state: EditorState.create({
      doc: text,
      extensions: [
        markdownSupport(),
        highlightExtension,
        livePreview(),
        previewOn.of(true),
        previewEnv.of({ ...env, reading: true }),
        EditorState.readOnly.of(true),
        EditorView.editable.of(false),
        EditorView.lineWrapping,
        linkInteractions,
      ],
    }),
  });
  return () => view.destroy();
}
