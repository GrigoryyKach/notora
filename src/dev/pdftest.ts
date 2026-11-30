// `--pdf-test <note>`: renders a note for printing and prints it, writing what happened after each stage into
// `reports/pdftest.json` (where a run that never ends can be seen to stop). The PDF lands in the temporary data folder.

import { api } from '../api';
import { renderForPrint } from '../lib/printRender';
import { DEFAULT_PDF, printNoteToPdf } from '../state/pdfExport';
import { makeEnv, printState } from '../state/env';

export async function pdfTest(requested: string) {
  let note = requested;
  const log: Record<string, unknown> = {};
  let chain: Promise<unknown> = Promise.resolve();
  const save = () => (chain = chain.then(() => api.writeReport('pdftest.json', JSON.stringify(log, null, 2)).catch(() => undefined)));
  try {
    const init = await api.init();
    const sep = init.dataDir.includes('\\') ? '\\' : '/';
    const out = init.dataDir.replace(/[\\/]+$/, '') + sep + 'pdftest.pdf';
    log.stage = 'render';
    await save();
    if (note === 'BIG') {
      // A 10,000-line note: headings, paragraphs, a list, a code block and a table in every 40 lines.
      const parts: string[] = [];
      for (let k = 0; k < 250; k++) {
        parts.push(`## Section ${k + 1}`, '', `Paragraph ${k + 1} with **bold**, a [[Welcome]] link and some text to wrap over the line.`, '', '- item one', '- item two', '', '```rust', 'fn main() {', `    println!("block ${k + 1}");`, '}', '```', '', '| a | b |', '| - | - |', '| 1 | 2 |', '', ...Array.from({ length: 21 }, (_, n) => `Line ${k * 40 + n + 20}`), `END-OF-SECTION-${k + 1}`);
      }
      parts.push('', 'LAST-LINE-MARK');
      await api.createFile('Big note.md', parts.join('\n'));
      note = 'Big note.md';
      log.lines = parts.length;
    }
    let t0 = performance.now();
    const text = (await api.read(note)).text;
    printState.on = true;
    const html = (await renderForPrint(text, makeEnv(note), { widthPx: 700 })).html;
    printState.on = false;
    log.renderMs = Math.round(performance.now() - t0);
    log.htmlLength = html.length;
    log.mathSample = (/.{0,160}cm-math.{0,500}/s.exec(html) ?? [''])[0];
    log.hasKatexCss = [...document.styleSheets].some((x) => (x.href ?? '').includes('katex'));
    log.stage = 'print';
    await save();
    t0 = performance.now();
    await printNoteToPdf(note, DEFAULT_PDF, out, (n) => {
      log.printStage = n;
      void save();
    });
    log.printMs = Math.round(performance.now() - t0);
    log.stage = 'info';
    log.info = await api.pdfInfo(out);
    log.out = out;
    log.stage = 'done';
  } catch (e) {
    log.error = String(e instanceof Error ? e.message : e);
  }
  await save();
  await chain;
}
