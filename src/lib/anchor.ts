// Finding the part of a note a link points at: `[[Note#Heading]]` and `[[Note#^block-id]]`.

import { findFrontmatter } from './properties';

interface Line {
  text: string;
  /** Zero-based line number in the full text. */
  n: number;
}

const HEADING = /^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;

/** Splits text into lines, marking the ones inside fenced code (headings there do not count). */
function scan(text: string): { lines: Line[]; fenced: boolean[] } {
  const lines = text.split('\n').map((t, n) => ({ text: t.replace(/\r$/, ''), n }));
  const fenced: boolean[] = [];
  let fence: string | null = null;
  for (const l of lines) {
    const m = /^ {0,3}(`{3,}|~{3,})/.exec(l.text);
    if (fence) {
      fenced.push(true);
      if (m && m[1][0] === fence[0] && m[1].length >= fence.length && /^\s*(`{3,}|~{3,})\s*$/.test(l.text)) fence = null;
    } else if (m) {
      fenced.push(true);
      fence = m[1];
    } else fenced.push(false);
  }
  return { lines, fenced };
}

const norm = (s: string) => s.trim().replace(/\s+/g, ' ').toLowerCase();

/** The zero-based line a link anchor points at, or null. */
export function findAnchorLine(text: string, anchor: string): number | null {
  const { lines, fenced } = scan(text);
  if (anchor.startsWith('^')) {
    const id = anchor.slice(1);
    const re = new RegExp(`(?:^|\\s)\\^${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*$`);
    const hit = lines.find((l, i) => !fenced[i] && re.test(l.text));
    return hit ? hit.n : null;
  }
  const want = norm(anchor);
  // Nested headings may be written as `Heading 1#Heading 2`; the last one is what we look for.
  const last = norm(anchor.split('#').pop() ?? anchor);
  for (let i = 0; i < lines.length; i++) {
    if (fenced[i]) continue;
    const m = HEADING.exec(lines[i].text);
    if (m && (norm(m[2]) === want || norm(m[2]) === last)) return lines[i].n;
  }
  return null;
}

/** The text an embed `![[Note#Heading]]` or `![[Note#^id]]` shows: the section, or the block's paragraph. */
export function sliceForAnchor(text: string, anchor: string | null): string {
  const fm = findFrontmatter(text);
  const body = fm ? text.slice(fm.to) : text;
  if (!anchor) return body;
  const start = findAnchorLine(body, anchor);
  if (start === null) return body;
  const { lines, fenced } = scan(body);
  if (anchor.startsWith('^')) {
    let from = start;
    while (from > 0 && lines[from - 1].text.trim() !== '') from--;
    return lines.slice(from, start + 1).map((l) => l.text.replace(/\s+\^[A-Za-z0-9-]+\s*$/, '')).join('\n');
  }
  const level = HEADING.exec(lines[start].text)![1].length;
  let end = lines.length;
  for (let i = start + 1; i < lines.length; i++) {
    if (fenced[i]) continue;
    const m = HEADING.exec(lines[i].text);
    if (m && m[1].length <= level) {
      end = i;
      break;
    }
  }
  return lines.slice(start, end).map((l) => l.text).join('\n');
}
