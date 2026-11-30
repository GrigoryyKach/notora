// A whole note, drawn the way reading mode draws it, as plain HTML for printing.
//
// CodeMirror draws only the lines inside the window, so a long note cannot be read from the screen. The note is
// drawn once in a hidden frame that is taller than any page run, waits until everything asynchronous has settled
// (images, math, diagrams, query results, embedded notes), and its markup is taken out.

import { mountReader } from '../editor/reader';
import type { PreviewEnv } from '../editor/env';

export interface PrintOptions {
  /** Width of the text column in CSS pixels at 100 % scale. */
  widthPx: number;
}

/** Resolves when nothing in `el` changed for `quiet` ms, or after `max` ms. */
function settled(el: HTMLElement, quiet = 600, max = 15000): Promise<void> {
  return new Promise((resolve) => {
    let timer = setTimeout(done, quiet);
    const t0 = performance.now();
    const win = el.ownerDocument.defaultView!;
    const obs = new win.MutationObserver(() => {
      clearTimeout(timer);
      // A diagram still showing its placeholder keeps the wait going.
      timer = setTimeout(done, el.querySelector('.cm-mermaid:not(svg)')?.textContent === '…' ? quiet * 2 : quiet);
      if (performance.now() - t0 > max) done();
    });
    obs.observe(el, { childList: true, subtree: true, attributes: true, characterData: true });
    function done() {
      obs.disconnect();
      resolve();
    }
    setTimeout(done, max);
  });
}

export async function renderForPrint(text: string, env: PreviewEnv, o: PrintOptions): Promise<string> {
  const frame = document.createElement('iframe');
  frame.setAttribute('aria-hidden', 'true');
  frame.tabIndex = -1;
  // Taller than a long note: CodeMirror draws as far as the window is high.
  frame.style.cssText = `position:fixed;left:-20000px;top:0;width:${Math.round(o.widthPx)}px;height:90000px;border:0;visibility:hidden;`;
  document.body.appendChild(frame);
  try {
    const d = frame.contentDocument!;
    d.open();
    d.write('<!doctype html><html data-theme="light"><head><meta charset="utf-8"></head><body></body></html>');
    d.close();
    for (const n of document.head.querySelectorAll('link[rel="stylesheet"], style')) d.head.appendChild(n.cloneNode(true));
    d.body.className = 'print-root';
    d.body.style.cssText = 'margin:0;padding:0;--editor-size:15px;';
    const host = d.createElement('div');
    host.className = 'print-doc';
    d.body.appendChild(host);
    // The style sheets load asynchronously; give them a moment so the first measurements are right.
    await new Promise((r) => setTimeout(r, 250));
    const stop = mountReader(host, text, env);
    await settled(host);
    // Checkbox state is a property, not markup: write it into the markup.
    for (const c of host.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')) {
      if (c.checked) c.setAttribute('checked', '');
      else c.removeAttribute('checked');
    }
    const html = host.innerHTML;
    stop();
    return html;
  } finally {
    frame.remove();
  }
}
