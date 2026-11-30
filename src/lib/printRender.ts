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

/**
 * Cuts a long note into pieces that can each be drawn whole: at a blank line that is outside code, math and the
 * front matter, after about `maxLines` lines. A piece never splits a code block, a formula or a table.
 */
export function splitForPrint(text: string, maxLines = 700): string[] {
  const lines = text.split('\n');
  const out: string[] = [];
  let cur: string[] = [];
  let fence: string | null = null;
  let math = false;
  let front = lines[0]?.trim() === '---';
  lines.forEach((line, i) => {
    cur.push(line);
    const t = line.trim();
    if (front) {
      if (i > 0 && (t === '---' || t === '...')) front = false;
      return;
    }
    const f = /^ {0,3}(`{3,}|~{3,})/.exec(line);
    if (f) {
      if (!fence) fence = f[1][0];
      else if (f[1][0] === fence) fence = null;
    } else if (!fence && t === '$$') math = !math;
    const safe = !fence && !math;
    if (safe && cur.length >= maxLines && (t === '' || cur.length >= maxLines * 3)) {
      out.push(cur.join('\n'));
      cur = [];
    }
  });
  if (cur.length) out.push(cur.join('\n'));
  return out.length ? out : [''];
}

export interface Rendered {
  html: string;
  /** Style rules the editor added to the hidden page (code colours, line layout): the print block needs them too. */
  css: string;
}

export async function renderForPrint(text: string, env: PreviewEnv, o: PrintOptions): Promise<Rendered> {
  const frame = document.createElement('iframe');
  frame.setAttribute('aria-hidden', 'true');
  frame.tabIndex = -1;
  // Taller than a piece of a note: CodeMirror draws as far as the window is high.
  frame.style.cssText = `position:fixed;left:-20000px;top:0;width:${Math.round(o.widthPx)}px;height:90000px;border:0;visibility:hidden;`;
  document.body.appendChild(frame);
  try {
    const d = frame.contentDocument!;
    d.open();
    d.write('<!doctype html><html data-theme="light"><head><meta charset="utf-8"></head><body></body></html>');
    d.close();
    const mine = new Set<string>();
    for (const n of document.head.querySelectorAll('link[rel="stylesheet"], style')) {
      d.head.appendChild(n.cloneNode(true));
      if (n instanceof HTMLStyleElement) mine.add(n.textContent ?? '');
    }
    d.body.className = 'print-root';
    d.body.style.cssText = 'margin:0;padding:0;--editor-size:15px;';
    // The style sheets load asynchronously; give them a moment so the first measurements are right.
    await new Promise((r) => setTimeout(r, 250));
    const parts: string[] = [];
    for (const piece of splitForPrint(text)) {
      const host = d.createElement('div');
      host.className = 'print-doc';
      d.body.replaceChildren(host);
      const stop = mountReader(host, piece, env);
      await settled(host);
      // Checkbox state is a property, not markup: write it into the markup.
      for (const c of host.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')) {
        if (c.checked) c.setAttribute('checked', '');
        else c.removeAttribute('checked');
      }
      parts.push(host.innerHTML);
      stop();
    }
    const css = [...d.head.querySelectorAll('style')].map((x) => x.textContent ?? '').filter((x) => x && !mine.has(x)).join('\n');
    return { html: parts.join(''), css };
  } finally {
    frame.remove();
  }
}
