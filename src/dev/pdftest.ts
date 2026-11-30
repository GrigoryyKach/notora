// `--pdf-test <note>`: renders a note for printing and prints it, writing what happened after each stage into
// `reports/pdftest.json` (where a run that never ends can be seen to stop). The PDF lands in the temporary data folder.

import { api } from '../api';
import { renderForPrint } from '../lib/printRender';
import { DEFAULT_PDF, printNoteToPdf } from '../state/pdfExport';
import { makeEnv, printState } from '../state/env';

export async function pdfTest(note: string) {
  const log: Record<string, unknown> = {};
  let chain: Promise<unknown> = Promise.resolve();
  const save = () => (chain = chain.then(() => api.writeReport('pdftest.json', JSON.stringify(log, null, 2)).catch(() => undefined)));
  try {
    const init = await api.init();
    const sep = init.dataDir.includes('\\') ? '\\' : '/';
    const out = init.dataDir.replace(/[\\/]+$/, '') + sep + 'pdftest.pdf';
    log.stage = 'render';
    await save();
    let t0 = performance.now();
    const text = (await api.read(note)).text;
    printState.on = true;
    const html = await renderForPrint(text, makeEnv(note), { widthPx: 700 });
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
