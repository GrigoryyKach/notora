// Clicking and hovering links, tags and URLs inside the editor.

import { EditorView } from '@codemirror/view';
import { previewEnv } from './env';
import { previewOn } from './livePreview';

/**
 * In reading mode and live preview a click opens a link (Ctrl or middle click: in a new tab). In source mode
 * only Ctrl+click does, so the cursor can still be placed inside link text. Holding Ctrl while hovering a
 * wiki link asks the app for a page preview.
 */
export const linkInteractions = EditorView.domEventHandlers({
  mousedown(e, view) {
    if (e.button > 1) return false;
    const target = e.target as HTMLElement | null;
    if (!target?.closest) return false;
    const env = view.state.facet(previewEnv);
    const rendered = view.state.facet(previewOn);
    const modifier = e.ctrlKey || e.metaKey || e.button === 1;
    if (!rendered && !modifier) return false;

    const wiki = target.closest<HTMLElement>('.cm-wikilink');
    if (wiki && wiki.dataset.link !== undefined) {
      e.preventDefault();
      env.hoverEnd();
      env.openLink(wiki.dataset.link, wiki.dataset.anchor ?? null, modifier);
      return true;
    }
    const link = target.closest<HTMLElement>('.cm-link');
    if (link && link.dataset.url !== undefined) {
      e.preventDefault();
      const url = link.dataset.url.replace(/^<|>$/g, '');
      if (/^https?:\/\//i.test(url)) env.openUrl(url);
      else {
        const [path, anchor] = decodeURIComponent(url).split('#');
        env.openLink(path, anchor || null, modifier);
      }
      return true;
    }
    const tag = target.closest<HTMLElement>('.cm-tag');
    if (tag && tag.dataset.tag && (rendered || modifier)) {
      e.preventDefault();
      env.openTag(tag.dataset.tag);
      return true;
    }
    return false;
  },
  mouseover(e, view) {
    const target = e.target as HTMLElement | null;
    const wiki = target?.closest?.<HTMLElement>('.cm-wikilink');
    if (!wiki || wiki.dataset.link === undefined) return false;
    if (!(e.ctrlKey || e.metaKey)) return false;
    view.state.facet(previewEnv).hoverLink(wiki.dataset.link, wiki.dataset.anchor ?? null, wiki.getBoundingClientRect());
    return false;
  },
  mouseout(e, view) {
    const target = e.target as HTMLElement | null;
    if (target?.closest?.('.cm-wikilink')) view.state.facet(previewEnv).hoverEnd();
    return false;
  },
});
