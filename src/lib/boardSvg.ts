// A static SVG picture of a board, for `![[Board.canvas]]` in a note. Strokes use `currentColor`, so it follows the theme.

import { bounds, cssColor, edgeGeometry, type CanvasDoc } from './jsoncanvas';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function titleOf(n: CanvasDoc['nodes'][number]): string {
  if (n.type === 'text') return String(n.text ?? '').split('\n')[0].replace(/^#+\s*/, '').replace(/[*_`~=]/g, '');
  if (n.type === 'file') return String(n.file ?? '').split('/').pop()?.replace(/\.md$/i, '') ?? '';
  if (n.type === 'link') return String(n.url ?? '');
  if (n.type === 'group') return String(n.label ?? '');
  return '';
}

export function boardToSvg(doc: CanvasDoc): string {
  const b = bounds(doc.nodes);
  if (!b) return '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="60" viewBox="0 0 240 60"></svg>';
  const pad = 24;
  const x0 = b.x - pad;
  const y0 = b.y - pad;
  const w = b.width + 2 * pad;
  const h = b.height + 2 * pad;
  const byId = new Map(doc.nodes.map((n) => [n.id, n]));
  const out: string[] = [];
  out.push(`<svg xmlns="http://www.w3.org/2000/svg" class="nt-board-svg" viewBox="${x0} ${y0} ${w} ${h}" width="${Math.min(900, Math.round(w))}" style="max-width:100%;height:auto" role="img">`);
  for (const n of doc.nodes.filter((n) => n.type === 'group')) {
    const c = cssColor(n.color) ?? 'currentColor';
    out.push(`<rect x="${n.x}" y="${n.y}" width="${n.width}" height="${n.height}" rx="10" fill="${c}" fill-opacity="0.06" stroke="${c}" stroke-opacity="0.6" stroke-dasharray="8 6" stroke-width="2"/>`);
    if (n.label) out.push(`<text x="${n.x + 10}" y="${n.y + 22}" font-size="18" font-weight="600" fill="currentColor">${esc(String(n.label))}</text>`);
  }
  for (const e of doc.edges) {
    const a = byId.get(e.fromNode);
    const t = byId.get(e.toNode);
    if (!a || !t) continue;
    const g = edgeGeometry(e, a, t);
    out.push(`<path d="${g.d}" fill="none" stroke="${cssColor(e.color) ?? 'currentColor'}" stroke-opacity="0.7" stroke-width="2"/>`);
    if (e.label) out.push(`<text x="${g.mid.x}" y="${g.mid.y}" font-size="16" text-anchor="middle" fill="currentColor">${esc(String(e.label))}</text>`);
  }
  for (const n of doc.nodes.filter((n) => n.type !== 'group')) {
    const c = cssColor(n.color);
    out.push(`<rect x="${n.x}" y="${n.y}" width="${n.width}" height="${n.height}" rx="8" fill="${c ?? 'currentColor'}" fill-opacity="${c ? 0.18 : 0.06}" stroke="${c ?? 'currentColor'}" stroke-opacity="${c ? 1 : 0.4}" stroke-width="2"/>`);
    const title = titleOf(n);
    const max = Math.max(4, Math.floor((n.width - 20) / 11));
    if (title) out.push(`<text x="${n.x + 12}" y="${n.y + Math.min(n.height - 8, 30)}" font-size="20" fill="currentColor">${esc(title.length > max ? title.slice(0, max - 1) + '…' : title)}</text>`);
  }
  out.push('</svg>');
  return out.join('');
}
