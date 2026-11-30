// `--bench-n3`: pans and zooms a board of 500 cards and writes `reports/n3perf.json` (frame times). The board is made in the
// vault that is open (a temporary demo vault); it is deleted again at the end.

import { api } from '../api';
import * as ops from '../state/ops';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const frame = () => new Promise<number>((r) => requestAnimationFrame((t) => r(t)));

function stat(a: number[]) {
  const s = [...a].sort((x, y) => x - y);
  return { mean: +(a.reduce((x, y) => x + y, 0) / a.length).toFixed(2), p50: +s[Math.floor(s.length * 0.5)].toFixed(2), p95: +s[Math.floor(s.length * 0.95)].toFixed(2), max: +s[s.length - 1].toFixed(2) };
}

export async function benchN3() {
  const out: Record<string, unknown> = {};
  const path = 'Bench 500.canvas';
  try {
    const nodes = [];
    const edges = [];
    for (let i = 0; i < 500; i++) {
      const col = i % 25;
      const row = Math.floor(i / 25);
      nodes.push({ id: 'n' + i, type: 'text', text: `## Card ${i}\nSome **text** and a [[Welcome]] link, number ${i}.`, x: col * 320, y: row * 200, width: 250, height: 140 });
      if (i > 0 && col > 0) edges.push({ id: 'e' + i, fromNode: 'n' + (i - 1), toNode: 'n' + i, fromSide: 'right', toSide: 'left' });
    }
    await api.createFile(path, JSON.stringify({ nodes, edges }, null, '\t'));
    await vault.refresh();
    const t0 = performance.now();
    ops.openFile(path, { newTab: true });
    let board: HTMLElement | null = null;
    for (let i = 0; i < 100 && !(board = document.querySelector<HTMLElement>('.board')); i++) await wait(50);
    for (let i = 0; i < 100 && !document.querySelector('.bnode'); i++) await wait(50);
    out.openMs = Math.round(performance.now() - t0);
    out.cards = nodes.length;
    out.edges = edges.length;
    if (!board) throw new Error('no board');
    await wait(500);
    const r = board.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;

    const pan = async (frames: number) => {
      const times: number[] = [];
      board!.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: cx, clientY: cy, pointerId: 7 }));
      let last = await frame();
      for (let i = 1; i <= frames; i++) {
        window.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: cx + (i % 100) * 6 - (i > 100 ? 0 : 0), clientY: cy + Math.sin(i / 8) * 40, pointerId: 7 }));
        const now = await frame();
        times.push(now - last);
        last = now;
      }
      window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, clientX: cx, clientY: cy, pointerId: 7 }));
      return times;
    };
    const zoom = async (frames: number) => {
      const times: number[] = [];
      let last = await frame();
      for (let i = 0; i < frames; i++) {
        board!.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, clientX: cx, clientY: cy, deltaY: i % 40 < 20 ? -60 : 60 }));
        const now = await frame();
        times.push(now - last);
        last = now;
      }
      return times;
    };
    const readZoom = () => document.querySelector('.bzoom')?.textContent ?? '';

    // Everything in view (zoomed out: plain boxes).
    const heap = () => Math.round(((performance as unknown as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize ?? 0) / 1048576);
    out.heapOpenMB = heap();
    out.fitZoom = readZoom();
    out.fitDomCards = document.querySelectorAll('.bnode').length;
    out.panFit = stat(await pan(150));
    out.zoomFit = stat(await zoom(120));
    // Zoomed in to about 60 %: rendered cards.
    for (let i = 0; i < 60 && parseInt(readZoom(), 10) < 60; i++) {
      board.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, clientX: cx, clientY: cy, deltaY: -120 }));
      await wait(30);
    }
    await wait(800);
    out.heapMidMB = heap();
    out.midZoom = readZoom();
    out.midDomCards = document.querySelectorAll('.bnode').length;
    out.panMid = stat(await pan(150));
    out.heapEndMB = heap();
    out.domNodes = document.querySelectorAll('*').length;
  } catch (e) {
    out.error = String(e instanceof Error ? e.message : e);
  }
  try {
    const t = ws.tabs.active;
    if (t) ws.tabs.close(t.id, true);
    await api.remove([path], 'permanent', '');
  } catch {
    /* the temporary vault is thrown away anyway */
  }
  await api.writeReport('n3perf.json', JSON.stringify(out, null, 2));
}
