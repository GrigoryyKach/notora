// Markdown for the editor: CommonMark + GFM from @codemirror/lang-markdown, plus Obsidian's syntax as Lezer
// extensions: [[wiki links]], ![[embeds]], ==highlight==, %%comments%%, #tags, $math$, $$math blocks$$,
// footnote references and the frontmatter block.

import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { languages } from '@codemirror/language-data';
import { syntaxHighlighting } from '@codemirror/language';
import { Tag, tags as t, tagHighlighter } from '@lezer/highlight';
import type { BlockContext, InlineContext, Line, MarkdownConfig } from '@lezer/markdown';
import { styleTags } from '@lezer/highlight';

export const customTags = {
  wikilink: Tag.define(),
  wikiMark: Tag.define(),
  highlight: Tag.define(),
  comment: Tag.define(),
  hashtag: Tag.define(),
  math: Tag.define(),
  frontmatter: Tag.define(),
  footnote: Tag.define(),
};

const C = (s: string) => s.charCodeAt(0);

/** The document the block parser reads (a public field at run time, missing from the type declarations). */
const inputOf = (cx: BlockContext) => (cx as unknown as { input: { length: number; read(from: number, to: number): string } }).input;
const isSpace = (code: number) => code === 32 || code === 9 || code === 10 || Number.isNaN(code);

/** Finds `needle` in the text of the current inline section, stopping at a blank line. Returns an absolute position. */
function findInline(cx: InlineContext, from: number, needle: string): number {
  const text = cx.slice(from, cx.end);
  const stop = text.indexOf('\n\n');
  const i = text.indexOf(needle);
  if (i < 0 || (stop >= 0 && stop < i)) return -1;
  return from + i;
}

const wikilink: MarkdownConfig = {
  defineNodes: ['Wikilink', 'Embed', 'WikilinkMark', 'Highlight', 'HighlightMark', 'Comment', 'CommentMark', 'Tag', 'MathInline', 'FootnoteRef'],
  props: [
    styleTags({
      Wikilink: customTags.wikilink,
      Embed: customTags.wikilink,
      WikilinkMark: customTags.wikiMark,
      Highlight: customTags.highlight,
      HighlightMark: customTags.wikiMark,
      Comment: customTags.comment,
      CommentMark: customTags.wikiMark,
      Tag: customTags.hashtag,
      MathInline: customTags.math,
      FootnoteRef: customTags.footnote,
    }),
  ],
  parseInline: [
    {
      // [[Note]], [[Note|alias]], [[Note#Heading]] and the embed form ![[Note]]
      name: 'Wikilink',
      before: 'Link',
      parse(cx, next, pos) {
        const embed = next === C('!');
        const open = embed ? pos + 1 : pos;
        if (next !== C('[') && !embed) return -1;
        if (cx.char(open) !== C('[') || cx.char(open + 1) !== C('[')) return -1;
        const close = findInline(cx, open + 2, ']]');
        if (close < 0) return -1;
        const inner = cx.slice(open + 2, close);
        if (!inner.trim() || inner.includes('[') || inner.includes('\n')) return -1;
        const end = close + 2;
        return cx.addElement(cx.elt(embed ? 'Embed' : 'Wikilink', pos, end, [cx.elt('WikilinkMark', pos, open + 2), cx.elt('WikilinkMark', close, end)]));
      },
    },
    {
      name: 'FootnoteRef',
      before: 'Link',
      parse(cx, next, pos) {
        if (next !== C('[') || cx.char(pos + 1) !== C('^')) return -1;
        const close = findInline(cx, pos + 2, ']');
        if (close < 0) return -1;
        const id = cx.slice(pos + 2, close);
        if (!id || /[\s[\]]/.test(id)) return -1;
        return cx.addElement(cx.elt('FootnoteRef', pos, close + 1));
      },
    },
    {
      name: 'Highlight',
      before: 'Emphasis',
      parse(cx, next, pos) {
        if (next !== C('=') || cx.char(pos + 1) !== C('=') || cx.char(pos - 1) === C('=')) return -1;
        if (isSpace(cx.char(pos + 2)) || cx.char(pos + 2) === C('=')) return -1;
        const close = findInline(cx, pos + 2, '==');
        if (close < 0 || isSpace(cx.char(close - 1))) return -1;
        return cx.addElement(cx.elt('Highlight', pos, close + 2, [cx.elt('HighlightMark', pos, pos + 2), cx.elt('HighlightMark', close, close + 2)]));
      },
    },
    {
      name: 'Comment',
      before: 'Emphasis',
      parse(cx, next, pos) {
        if (next !== C('%') || cx.char(pos + 1) !== C('%')) return -1;
        const close = findInline(cx, pos + 2, '%%');
        if (close < 0) return -1;
        return cx.addElement(cx.elt('Comment', pos, close + 2, [cx.elt('CommentMark', pos, pos + 2), cx.elt('CommentMark', close, close + 2)]));
      },
    },
    {
      name: 'Tag',
      before: 'Link',
      parse(cx, next, pos) {
        if (next !== C('#')) return -1;
        const prev = pos > cx.offset ? cx.char(pos - 1) : 32;
        if (!(isSpace(prev) || prev === C('('))) return -1;
        const m = /^#([\p{L}\p{N}_\-/]+)/u.exec(cx.slice(pos, Math.min(cx.end, pos + 200)));
        if (!m || /^[0-9]+$/.test(m[1])) return -1;
        return cx.addElement(cx.elt('Tag', pos, pos + m[0].length));
      },
    },
    {
      name: 'MathInline',
      before: 'Escape',
      parse(cx, next, pos) {
        if (next !== C('$')) return -1;
        if (cx.char(pos + 1) === C('$')) {
          const close = findInline(cx, pos + 2, '$$');
          if (close < 0 || close === pos + 2) return -1;
          return cx.addElement(cx.elt('MathInline', pos, close + 2));
        }
        if (isSpace(cx.char(pos + 1))) return -1;
        let from = pos + 1;
        for (;;) {
          const close = findInline(cx, from, '$');
          if (close < 0) return -1;
          if (cx.slice(pos + 1, close).includes('\n')) return -1;
          // The closing sign follows a non-space and is not followed by a digit ("$5 and $6" is not math).
          if (!isSpace(cx.char(close - 1)) && !/[0-9]/.test(cx.slice(close + 1, close + 2)) && cx.char(close - 1) !== C('\\')) {
            return cx.addElement(cx.elt('MathInline', pos, close + 1));
          }
          from = close + 1;
        }
      },
    },
  ],
  parseBlock: [
    {
      // `---` ... `---` at the very start of the document.
      name: 'Frontmatter',
      before: 'HorizontalRule',
      parse(cx: BlockContext, line: Line) {
        if (cx.lineStart !== 0 || !/^---[ \t]*$/.test(line.text)) return false;
        const input = inputOf(cx);
        const doc = input.read(0, Math.min(input.length, 200000));
        const m = /^---[ \t]*\r?\n(?:[\s\S]*?\r?\n)?(?:---|\.\.\.)[ \t]*(?=\r?\n|$)/.exec(doc);
        if (!m) return false;
        const end = m[0].length;
        while (cx.lineStart + line.text.length < end) if (!cx.nextLine()) break;
        const to = cx.lineStart + line.text.length;
        cx.nextLine();
        cx.addElement(cx.elt('Frontmatter', 0, to));
        return true;
      },
    },
    {
      // $$ ... $$ over one or several lines.
      name: 'MathBlock',
      before: 'FencedCode',
      parse(cx: BlockContext, line: Line) {
        const first = line.text.slice(line.pos);
        if (!first.startsWith('$$')) return false;
        const from = cx.lineStart + line.pos;
        // Single line: $$ x $$
        if (first.length > 4 && first.trimEnd().endsWith('$$')) {
          const to = cx.lineStart + line.text.length;
          cx.nextLine();
          cx.addElement(cx.elt('MathBlock', from, to));
          return true;
        }
        if (first.trim() !== '$$' && !first.startsWith('$$')) return false;
        const input = inputOf(cx);
        const rest = input.read(from + 2, Math.min(input.length, from + 100000));
        const m = /\$\$/.exec(rest);
        if (!m) return false;
        const end = from + 2 + m.index + 2;
        while (cx.lineStart + line.text.length < end) if (!cx.nextLine()) break;
        const to = cx.lineStart + line.text.length;
        cx.nextLine();
        cx.addElement(cx.elt('MathBlock', from, to));
        return true;
      },
    },
  ],
};

const blockNodes: MarkdownConfig = {
  defineNodes: [
    { name: 'Frontmatter', block: true },
    { name: 'MathBlock', block: true },
  ],
  props: [styleTags({ Frontmatter: customTags.frontmatter, MathBlock: customTags.math })],
};

export const obsidianSyntax: MarkdownConfig[] = [blockNodes, wikilink];

/** The Markdown language with Obsidian's syntax and lazily loaded code-block languages. */
export function markdownSupport() {
  return markdown({ base: markdownLanguage, codeLanguages: languages, extensions: obsidianSyntax, addKeymap: true });
}

/** Colour classes for source mode and code. The colours themselves are CSS variables (see editor.css). */
export const highlighter = tagHighlighter([
  { tag: t.heading1, class: 'tok-h1' },
  { tag: t.heading2, class: 'tok-h2' },
  { tag: t.heading3, class: 'tok-h3' },
  { tag: [t.heading4, t.heading5, t.heading6], class: 'tok-h4' },
  { tag: t.strong, class: 'tok-strong' },
  { tag: t.emphasis, class: 'tok-em' },
  { tag: t.strikethrough, class: 'tok-strike' },
  { tag: t.link, class: 'tok-link' },
  { tag: t.url, class: 'tok-url' },
  { tag: t.quote, class: 'tok-quote' },
  { tag: t.monospace, class: 'tok-mono' },
  { tag: [t.processingInstruction, t.contentSeparator], class: 'tok-mark' },
  { tag: customTags.wikilink, class: 'tok-wiki' },
  { tag: customTags.wikiMark, class: 'tok-mark' },
  { tag: customTags.highlight, class: 'tok-hl' },
  { tag: customTags.comment, class: 'tok-comment' },
  { tag: customTags.hashtag, class: 'tok-tag' },
  { tag: customTags.math, class: 'tok-math' },
  { tag: customTags.frontmatter, class: 'tok-front' },
  { tag: customTags.footnote, class: 'tok-foot' },
  { tag: [t.keyword, t.modifier, t.operatorKeyword, t.controlKeyword], class: 'tok-keyword' },
  { tag: [t.string, t.special(t.string), t.regexp], class: 'tok-string' },
  { tag: [t.number, t.bool, t.null, t.atom], class: 'tok-number' },
  { tag: [t.comment, t.lineComment, t.blockComment], class: 'tok-comment' },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.definition(t.variableName)], class: 'tok-fn' },
  { tag: [t.typeName, t.className, t.namespace], class: 'tok-type' },
  { tag: [t.propertyName, t.attributeName], class: 'tok-prop' },
  { tag: [t.tagName, t.angleBracket], class: 'tok-tagname' },
  { tag: [t.operator, t.punctuation, t.bracket], class: 'tok-punct' },
  { tag: t.meta, class: 'tok-meta' },
]);

export const highlightExtension = syntaxHighlighting(highlighter);
