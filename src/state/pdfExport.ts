// Export to PDF: ask for the options, ask where to save, draw the note in a print layout, and let the web view print it.
//
// The page is printed by the engine of the web view itself (WebView2 `PrintToPdf` on Windows), so text stays text:
// selectable, searchable, with the real fonts. The note is drawn like reading mode in the light theme, whatever theme the
// app is in, into a `#nt-print` block that is only visible to the printer (see `.print-root` in `n3.css`).

import { save } from '@tauri-apps/plugin-dialog';
import { api } from '../api';
import { i18n, t } from '../i18n/index.svelte';
import { renderForPrint } from '../lib/printRender';
import { basename, stemOf } from '../lib/paths';
import { docs } from './docs.svelte';
import { makeEnv, printState } from './env';
import { errorText } from './ops';
import { ui } from './ui.svelte';

export interface PdfSettings {
  paper: 'a4' | 'letter' | 'a5';
  landscape: boolean;
  margin: 'none' | 'narrow' | 'normal' | 'wide';
  pageNumbers: boolean;
  title: boolean;
  /** Percent, 50 to 150. */
  scale: number;
}

export const DEFAULT_PDF: PdfSettings = { paper: 'a4', landscape: false, margin: 'normal', pageNumbers: true, title: true, scale: 100 };

const PAPER_MM: Record<PdfSettings['paper'], [number, number]> = { a4: [210, 297], letter: [215.9, 279.4], a5: [148, 210] };
const MARGIN_MM: Record<PdfSettings['margin'], number> = { none: 0, narrow: 10, normal: 18, wide: 28 };
const MM_IN = 1 / 25.4;

/** Paper size in mm for the orientation. */
export function pageSize(s: PdfSettings): { w: number; h: number } {
  const [w, h] = PAPER_MM[s.paper];
  return s.landscape ? { w: h, h: w } : { w, h };
}

export function marginMm(s: PdfSettings): number {
  return MARGIN_MM[s.margin];
}

/** The `@page` rule: size, margins, and the page number and the title in the margin boxes. */
export function pageCss(s: PdfSettings, title: string): string {
  const { w, h } = pageSize(s);
  const m = marginMm(s);
  const esc = title.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\n/g, ' ');
  const box = 'font: 9pt "IBM Plex Sans", "Segoe UI", sans-serif; color: #737373; vertical-align: middle;';
  const boxes: string[] = [];
  if (s.title && m > 0) boxes.push(`@top-center { content: "${esc}"; ${box} }`);
  if (s.pageNumbers && m > 0) boxes.push(`@bottom-center { content: counter(page); ${box} }`);
  return `@page { size: ${w}mm ${h}mm; margin: ${m}mm; ${boxes.join(' ')} }`;
}

/** Draws the note into the print block and prints it to `target`. Used by the flow below and by the self-test. */
export async function printNoteToPdf(path: string, s: PdfSettings, target: string, stage: (name: string) => void = () => undefined): Promise<void> {
  const { w } = pageSize(s);
  const textWidthMm = w - 2 * marginMm(s);
  const scale = Math.max(50, Math.min(150, s.scale)) / 100;
  // The text column in CSS pixels as the printer will lay it out.
  const widthPx = (textWidthMm / scale) * (96 / 25.4);
  const d = docs.get(path);
  const text = d ? d.text : (await api.read(path)).text;
  stage('render');
  printState.on = true;
  let html: string;
  try {
    html = await renderForPrint(text, makeEnv(path), { widthPx });
  } finally {
    printState.on = false;
  }
  stage('rendered');
  // The style sheet of formulas is loaded into the page with the first formula; make sure it is there.
  if (html.includes('katex')) await import('katex/dist/katex.min.css');
  // Fonts load when something uses them, and the print block is hidden on screen: load the formula fonts now, or the printer
  // would print blanks where the glyphs should be.
  if (html.includes('katex')) await Promise.all([...document.fonts].filter((f) => f.family.includes('KaTeX')).map((f) => f.load().catch(() => undefined)));
  const root = document.createElement('div');
  root.id = 'nt-print';
  root.className = 'print-root';
  const doc = document.createElement('div');
  doc.className = 'print-doc';
  // The markup comes from our own renderer (Markdown, sanitised diagrams), never from outside.
  doc.innerHTML = html;
  root.appendChild(doc);
  const style = document.createElement('style');
  style.id = 'nt-print-style';
  style.textContent = pageCss(s, stemOf(basename(path)));
  document.body.append(style, root);
  try {
    stage('images');
    await Promise.race([Promise.all([...root.querySelectorAll('img')].map((i) => i.decode().catch(() => undefined))), new Promise((r) => setTimeout(r, 1500))]);
    stage('frame');
    await new Promise((r) => setTimeout(r, 120));
    stage('printing');
    const { w: pw, h: ph } = pageSize(s);
    // The margins are CSS `@page` margins; the printer gets none of its own so that the margin boxes have room.
    await api.pdfExport(target, { widthIn: pw * MM_IN, heightIn: ph * MM_IN, marginsIn: [0, 0, 0, 0], scale });
  } finally {
    root.remove();
    style.remove();
  }
}

export async function exportPdfFlow(path: string): Promise<void> {
  const settings = await new Promise<PdfSettings | null>((resolve) => {
    ui.pdfDialog = { path, initial: { ...DEFAULT_PDF }, resolve: (v) => ((ui.pdfDialog = null), resolve(v)) };
  });
  if (!settings) return;
  let target: string | null = null;
  try {
    target = await save({ title: t('pdf.saveTitle'), defaultPath: `${stemOf(basename(path))}.pdf`, filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  } catch (e) {
    ui.toast(errorText(e), 'error');
    return;
  }
  if (!target) return;
  if (!target.toLowerCase().endsWith('.pdf')) target += '.pdf';
  ui.toast(t('pdf.working'));
  try {
    await printNoteToPdf(path, settings, target);
    ui.toast(t('pdf.done', { path: target }));
  } catch (e) {
    const code = String(e);
    ui.toast(code.includes('pdf_unsupported') ? t('pdf.unsupported') : t('pdf.failed', { error: code }), 'error');
  }
  void i18n;
}
