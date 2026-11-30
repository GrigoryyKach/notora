// Virtual scrolling: which rows of a long list are drawn, and the empty space above and below them.

export interface Window {
  /** First row to draw. */
  start: number;
  /** One past the last row to draw. */
  end: number;
  /** Height of the space that stands for the rows above `start`. */
  padTop: number;
  /** Height of the space that stands for the rows from `end` on. */
  padBottom: number;
}

export function windowRange(scrollTop: number, viewport: number, rowHeight: number, count: number, overscan = 6): Window {
  if (count <= 0 || rowHeight <= 0) return { start: 0, end: 0, padTop: 0, padBottom: 0 };
  const first = Math.floor(Math.max(0, scrollTop) / rowHeight);
  const visible = Math.ceil(Math.max(0, viewport) / rowHeight) + 1;
  const start = Math.max(0, Math.min(count - 1, first) - overscan);
  const end = Math.min(count, first + visible + overscan);
  return { start, end, padTop: start * rowHeight, padBottom: (count - end) * rowHeight };
}
