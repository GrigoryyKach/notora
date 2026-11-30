import { describe, expect, it } from 'vitest';
import { findAnchorLine, sliceForAnchor } from './anchor';

describe('anchors', () => {
  const note = '---\ntitle: x\n---\n# Top\nintro\n\n## Part A\ntext a ^blockA\n\n```\n## not a heading\n```\n\n### Deep\ndeep\n\n## Part B\ntext b\n';

  it('finds headings and blocks, ignoring code fences', () => {
    expect(findAnchorLine(note, 'Part A')).toBe(6);
    expect(findAnchorLine(note, 'part   b')).toBe(16);
    expect(findAnchorLine(note, '^blockA')).toBe(7);
    expect(findAnchorLine(note, 'not a heading')).toBeNull();
    expect(findAnchorLine(note, 'Missing')).toBeNull();
  });

  it('slices the section of a heading or the paragraph of a block', () => {
    const section = sliceForAnchor(note, 'Part A');
    expect(section.startsWith('## Part A')).toBe(true);
    expect(section).toContain('### Deep');
    expect(section).not.toContain('Part B');
    expect(sliceForAnchor(note, '^blockA')).toBe('## Part A\ntext a');
    expect(sliceForAnchor(note, null).startsWith('# Top')).toBe(true);
  });
});
