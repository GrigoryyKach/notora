// `--bench-n2`: how long Dataview results, a base with every note, and the start page take to appear in the real window.
// Run it on the generated vault of `scripts/gen-vault.mjs`; it adds two files to that temporary vault.

import { api } from '../api';
import * as ops from '../state/ops';
import { vault } from '../state/vault.svelte';

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const NL = String.fromCharCode(10);

async function until(fn: () => boolean, ms = 20000): Promise<number> {
  const t0 = performance.now();
  while (!fn()) {
    if (performance.now() - t0 > ms) return -1;
    await new Promise((r) => requestAnimationFrame(() => r(null)));
  }
  return performance.now() - t0;
}

export async function benchN2() {
  const out: Record<string, unknown> = {};
  const queries = [
    'TABLE file.mtime, status FROM #project WHERE status = "open" SORT file.name ASC LIMIT 100',
    'TABLE created, length(file.outlinks) AS links FROM #daily WHERE created > date("2026-02-01") SORT created DESC LIMIT 50',
    'LIST FROM "Folder 003" WHERE contains(file.name, "a") SORT file.mtime DESC',
    'TASK FROM #review WHERE !completed LIMIT 100',
    'TABLE rows.file.name AS names FROM #idea GROUP BY status',
  ];
  await api.createFile('Bench queries.md', queries.map((q) => ['```dataview', q, '```'].join(NL)).join(NL + NL) + NL);
  const yaml = ['filters: file.folder != ""', 'formulas:', '  n: length(file.outlinks)', 'views:', '  - type: table', '    name: All', '    order: [file.name, status, created, formula.n]', '    sort:', '      - property: file.name', '        direction: ASC', ''].join(NL);
  await api.createFile('All notes.base', yaml);
  await vault.refresh();
  for (let i = 0; i < 100 && !vault.stats; i++) await wait(100);
  await wait(500);

  // Five queries answered together (the way a note with five blocks asks for them).
  let t0 = performance.now();
  await Promise.all(queries.map((q) => api.dqlRun(q, 'Bench queries.md')));
  out.fiveQueriesAnsweredMs = Math.round(performance.now() - t0);
  // The note opened: time until the blocks that are in view show their results (the rest are drawn as they scroll in).
  t0 = performance.now();
  ops.openFile('Bench queries.md', { newTab: true });
  const first = await until(() => document.querySelectorAll('.dv-foot, .dv-empty, .dv-error').length >= 2);
  out.noteFirstResultsMs = first < 0 ? 'timeout' : Math.round(performance.now() - t0);
  await wait(1500);
  out.blocksDrawn = document.querySelectorAll('.dv-block').length;
  out.blocksWithResult = document.querySelectorAll('.dv-foot, .dv-empty').length;
  out.blocksWithError = document.querySelectorAll('.dv-error').length;

  t0 = performance.now();
  ops.openFile('All notes.base', { newTab: true });
  const base = await until(() => !!document.querySelector('.base[data-base-ready="true"] .brow'));
  out.baseFirstPaintMs = base < 0 ? 'timeout' : Math.round(performance.now() - t0);
  out.baseRowsInDom = document.querySelectorAll('.brow').length;
  out.baseTotal = document.querySelector('.base-count')?.textContent ?? '';
  const sc = document.querySelector<HTMLElement>('.base-scroll');
  if (sc) {
    const frames: number[] = [];
    for (let i = 1; i <= 30; i++) {
      const s = performance.now();
      sc.scrollTop = i * 4000;
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      frames.push(performance.now() - s);
    }
    out.baseScrollFrameMs = { mean: +(frames.reduce((a, b) => a + b, 0) / frames.length).toFixed(1), max: +Math.max(...frames).toFixed(1) };
    out.baseRowsInDomAfterScroll = document.querySelectorAll('.brow').length;
  }

  t0 = performance.now();
  ops.openStart();
  const start = await until(() => !!document.querySelector('.start[data-start-ready="true"]'));
  out.startPageMs = start < 0 ? 'timeout' : Math.round(performance.now() - t0);
  out.notes = vault.stats?.notes ?? 0;
  await api.writeReport('n2perf.json', JSON.stringify(out, null, 2));
}
