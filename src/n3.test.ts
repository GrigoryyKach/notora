import { compressToBase64 } from 'lz-string';
import { describe, expect, it } from 'vitest';
import { addChild, addEdge, addNode, addSibling, align, cloneNodes, neighbour, overlapping, removeItems } from './lib/boardOps';
import { boardToSvg } from './lib/boardSvg';
import { parseExcalidraw, parseExcalidrawMd, readDrawing, serializeDrawing } from './lib/excalidrawFile';
import { DEFAULT_LAYOUT, edgeGeometry, emptyDoc, mindMapLayout, parseCanvas, serializeCanvas, type CanvasDoc } from './lib/jsoncanvas';
import { isBoard, isDrawing, kindOf, labelOf } from './lib/paths';

// The example of the JSON Canvas 1.0 spec, written the way Obsidian writes it (tabs, one key per line).
const SPEC = serializeCanvas({
  nodes: [
    { id: '8a9d56b8ee8db2bb', type: 'group', x: -300, y: -300, width: 1000, height: 640, label: 'Group', color: '4' },
    { id: '6d1ecc1c0cfe9cf7', type: 'text', text: '# Hello\n\nSome *text*', x: -260, y: -260, width: 250, height: 120 },
    { id: 'a7b6ef7ac2cbb9b1', type: 'file', file: 'Notes/Welcome.md', subpath: '#Intro', x: 40, y: -260, width: 400, height: 400, color: '#ff8800' },
    { id: '5c90d5cc1ba0e3d6', type: 'link', url: 'https://jsoncanvas.org/', x: -260, y: 20, width: 300, height: 120 },
  ],
  edges: [
    { id: '9f7c5a2e0e8fb3a1', fromNode: '6d1ecc1c0cfe9cf7', fromSide: 'right', toNode: 'a7b6ef7ac2cbb9b1', toSide: 'left', toEnd: 'arrow', label: 'reads', color: '1' },
    { id: '1b2c3d4e5f6a7b8c', fromNode: '6d1ecc1c0cfe9cf7', fromSide: 'bottom', fromEnd: 'none', toNode: '5c90d5cc1ba0e3d6', toSide: 'top' },
  ],
});

// A file with fields this app does not know: they must come back untouched, in the same place.
const OBSIDIAN = `{
\t"nodes":[
\t\t{"id":"n1","type":"text","text":"a","x":0,"y":0,"width":250,"height":60,"styleAttributes":{"textAlign":"center"},"futureField":[1,2,{"deep":true}]},
\t\t{"id":"n2","type":"file","file":"x.md","x":300,"y":0,"width":400,"height":400,"unknownKey":"kept"}
\t],
\t"edges":[
\t\t{"id":"e1","fromNode":"n1","toNode":"n2","fromSide":"right","toSide":"left","x-extra":null}
\t],
\t"metadata":{"version":"1.0-1.0","frontmatter":{}}
}`;

describe('JSON Canvas files', () => {
  it('the spec example loads and saves without any difference', () => {
    expect(serializeCanvas(parseCanvas(SPEC))).toBe(SPEC);
  });

  it('unknown fields, at every level, come back where they were', () => {
    const doc = parseCanvas(OBSIDIAN);
    expect(doc.metadata).toEqual({ version: '1.0-1.0', frontmatter: {} });
    expect(doc.nodes[0].futureField).toEqual([1, 2, { deep: true }]);
    const again = parseCanvas(serializeCanvas(doc));
    expect(again).toEqual(doc);
    expect(Object.keys(again.nodes[0])).toEqual(['id', 'type', 'text', 'x', 'y', 'width', 'height', 'styleAttributes', 'futureField']);
    expect(Object.keys(again)).toEqual(['nodes', 'edges', 'metadata']);
  });

  it('an edit changes only what was edited', () => {
    const doc = parseCanvas(OBSIDIAN);
    doc.nodes[0].x = 20;
    const out = parseCanvas(serializeCanvas(doc));
    expect(out.nodes[0].x).toBe(20);
    expect(out.nodes[0].futureField).toEqual([1, 2, { deep: true }]);
    expect(out.edges[0]['x-extra']).toBeNull();
    expect(out.metadata).toEqual(doc.metadata);
  });

  it('empty and partial files open as boards', () => {
    expect(parseCanvas('')).toEqual(emptyDoc());
    expect(parseCanvas('{}')).toEqual({ nodes: [], edges: [] });
    expect(() => parseCanvas('[1]')).toThrow();
    expect(() => parseCanvas('{"nodes":')).toThrow();
  });

  it('edge curves leave the sides they name', () => {
    const doc = parseCanvas(SPEC);
    const [a, , b] = doc.nodes.slice(1);
    const g = edgeGeometry(doc.edges[0], a, b);
    expect(g.fromSide).toBe('right');
    expect(g.toSide).toBe('left');
    expect(g.d.startsWith(`M ${a.x + a.width} ${a.y + a.height / 2} C`)).toBe(true);
  });
});

function tree(): CanvasDoc {
  const d = emptyDoc();
  const root = addNode(d, { type: 'text', x: 0, y: 0, id: 'root' });
  // root -> 4 children, each with 0 to 3 children, and one with a deeper branch
  const kids = [0, 1, 3, 2].map((n, i) => {
    const c = addNode(d, { type: 'text', x: 500 + i * 7, y: i * 13, id: `k${i}`, height: 60 + i * 20 });
    addEdge(d, root, c, 'right', 'left');
    for (let j = 0; j < n; j++) {
      const g = addNode(d, { type: 'text', x: 3, y: 5, id: `k${i}g${j}`, width: 200 + j * 30 });
      addEdge(d, c, g, 'right', 'left');
      if (i === 2 && j === 1) {
        const deep = addNode(d, { type: 'text', x: 1, y: 1, id: 'deep' });
        addEdge(d, g, deep);
        addEdge(d, deep, c); // a cycle must not hang the layout
      }
    }
    return c;
  });
  void kids;
  return d;
}

describe('mind-map layout', () => {
  it('no two cards overlap, to the right', () => {
    const d = tree();
    const pos = mindMapLayout(d, 'root', DEFAULT_LAYOUT);
    expect(pos.size).toBe(d.nodes.length - 1);
    for (const n of d.nodes) if (pos.has(n.id)) Object.assign(n, pos.get(n.id));
    expect(overlapping(d.nodes)).toBeNull();
    // children are right of their parents
    for (const e of d.edges) {
      const a = d.nodes.find((n) => n.id === e.fromNode)!;
      const b = d.nodes.find((n) => n.id === e.toNode)!;
      if (e.toNode !== 'k2' && b.id !== 'root') expect(b.x).toBeGreaterThanOrEqual(a.x + a.width);
    }
  });

  it('no two cards overlap, on both sides', () => {
    const d = tree();
    const pos = mindMapLayout(d, 'root', { ...DEFAULT_LAYOUT, direction: 'both' });
    for (const n of d.nodes) if (pos.has(n.id)) Object.assign(n, pos.get(n.id));
    expect(overlapping(d.nodes)).toBeNull();
    const root = d.nodes.find((n) => n.id === 'root')!;
    const left = d.nodes.filter((n) => n.x + n.width <= root.x);
    const right = d.nodes.filter((n) => n.x >= root.x + root.width);
    expect(left.length).toBeGreaterThan(0);
    expect(right.length).toBeGreaterThan(0);
  });

  it('the result is deterministic, whatever the starting positions', () => {
    const a = tree();
    const b = tree();
    for (const n of b.nodes) {
      n.x += 913;
      n.y -= 377;
    }
    const root = b.nodes.find((n) => n.id === 'root')!;
    root.x = 0;
    root.y = 0;
    const pa = [...mindMapLayout(a, 'root')].map(([k, v]) => `${k}:${v.x},${v.y}`).sort();
    const pb = [...mindMapLayout(b, 'root')].map(([k, v]) => `${k}:${v.x},${v.y}`).sort();
    expect(pb).toEqual(pa);
    expect([...mindMapLayout(a, 'root')].map(([k, v]) => `${k}:${v.x},${v.y}`).sort()).toEqual(pa);
  });

  it('only the subtree moves; the root stays', () => {
    const d = tree();
    const other = addNode(d, { type: 'text', x: -999, y: -999, id: 'other' });
    const pos = mindMapLayout(d, 'k2');
    expect(pos.has('root')).toBe(false);
    expect(pos.has(other.id)).toBe(false);
    expect(pos.has('k2')).toBe(false);
  });
});

describe('board editing', () => {
  it('Tab adds a child to the right, Enter adds a sibling below', () => {
    const d = emptyDoc();
    const root = addNode(d, { type: 'text', x: 0, y: 0 });
    const c1 = addChild(d, root, true);
    expect(c1.x).toBeGreaterThan(root.x + root.width);
    expect(d.edges).toHaveLength(1);
    expect(d.edges[0]).toMatchObject({ fromNode: root.id, toNode: c1.id, fromSide: 'right', toSide: 'left' });
    const s = addSibling(d, c1, true);
    expect(s.x).toBe(c1.x);
    expect(s.y).toBeGreaterThanOrEqual(c1.y + c1.height);
    expect(d.edges.filter((e) => e.fromNode === root.id)).toHaveLength(2);
    const c2 = addChild(d, root, true);
    expect(c2.y).toBeGreaterThanOrEqual(s.y + s.height);
    expect(overlapping(d.nodes)).toBeNull();
  });

  it('a sibling of a card without a parent has no edge', () => {
    const d = emptyDoc();
    const a = addNode(d, { type: 'text', x: 0, y: 0 });
    addSibling(d, a, false);
    expect(d.edges).toHaveLength(0);
  });

  it('deleting a card removes its edges', () => {
    const d = emptyDoc();
    const a = addNode(d, { type: 'text', x: 0, y: 0 });
    const b = addChild(d, a, true);
    removeItems(d, new Set([b.id]));
    expect(d.nodes).toHaveLength(1);
    expect(d.edges).toHaveLength(0);
  });

  it('alignment and distribution', () => {
    const d = emptyDoc();
    const a = addNode(d, { type: 'text', x: 10, y: 0, width: 100, height: 50 });
    const b = addNode(d, { type: 'text', x: 60, y: 200, width: 100, height: 50 });
    const c = addNode(d, { type: 'text', x: 400, y: 90, width: 100, height: 50 });
    align([a, b, c], 'left');
    expect([a.x, b.x, c.x]).toEqual([10, 10, 10]);
    align([a, b, c], 'bottom');
    expect(new Set([a.y + a.height, b.y + b.height, c.y + c.height]).size).toBe(1);
    a.x = 0;
    b.x = 150;
    c.x = 700;
    align([a, b, c], 'hdist');
    expect(b.x - (a.x + a.width)).toBe(c.x - (b.x + b.width));
  });

  it('arrow keys move to the connected card in that direction', () => {
    const d = emptyDoc();
    const root = addNode(d, { type: 'text', x: 0, y: 0 });
    const right = addNode(d, { type: 'text', x: 400, y: 0 });
    const down = addNode(d, { type: 'text', x: 0, y: 300 });
    const far = addNode(d, { type: 'text', x: 400, y: 300 });
    addEdge(d, root, right);
    addEdge(d, down, root);
    expect(neighbour(d, root, 1, 0)?.id).toBe(right.id);
    expect(neighbour(d, root, 0, 1)?.id).toBe(down.id);
    expect(neighbour(d, root, -1, 0)).toBeNull();
    expect(neighbour(d, root, 0, -1)).toBeNull();
    expect(far.id).not.toBe(root.id);
  });

  it('copies get fresh ids and keep the edges between them', () => {
    const d = emptyDoc();
    const a = addNode(d, { type: 'text', x: 0, y: 0 });
    const b = addChild(d, a, true);
    const copies = cloneNodes(d, [a, b], 40, 40);
    expect(copies.map((n) => n.id)).not.toContain(a.id);
    expect(d.nodes).toHaveLength(4);
    expect(d.edges).toHaveLength(2);
    expect(new Set(d.nodes.map((n) => n.id)).size).toBe(4);
  });

  it('the static picture of a board is an SVG with the cards in it', () => {
    const svg = boardToSvg(parseCanvas(SPEC));
    expect(svg.startsWith('<svg')).toBe(true);
    expect(svg).toContain('Welcome');
    expect(svg).toContain('reads');
    expect(boardToSvg(emptyDoc())).toContain('<svg');
  });
});

describe('Excalidraw files', () => {
  const drawing = { type: 'excalidraw', version: 2, source: 'obsidian', elements: [{ id: 'a', type: 'rectangle', x: 1, y: 2, width: 30, height: 40 }, { id: 'b', type: 'text', text: 'Hi [[Note]]', x: 0, y: 0, width: 10, height: 10 }], appState: { viewBackgroundColor: '#ffffff' }, files: {} };
  const md = (block: string) => `---\nexcalidraw-plugin: parsed\ntags: [excalidraw]\n---\n==⚠  Switch to EXCALIDRAW VIEW in the MORE OPTIONS menu of this document. ⚠==\n\n\n# Excalidraw Data\n\n## Text Elements\nHi [[Note]] ^b\n\n%%\n## Drawing\n${block}\n%%\n`;

  it('reads a compressed-json block of an Obsidian Excalidraw note', () => {
    const packed = compressToBase64(JSON.stringify(drawing));
    // the plugin writes the base64 in lines of 256 characters
    const wrapped = packed.match(/.{1,256}/g)!.join('\n');
    const d = parseExcalidrawMd(md('```compressed-json\n' + wrapped + '\n```'));
    expect(d.elements).toHaveLength(2);
    expect(d.elements[1].text).toBe('Hi [[Note]]');
  });

  it('reads a plain json block', () => {
    const d = readDrawing('Sketch.excalidraw.md', md('```json\n' + JSON.stringify(drawing) + '\n```'));
    expect(d.elements[0].type).toBe('rectangle');
  });

  it('refuses a note that holds no drawing', () => {
    expect(() => parseExcalidrawMd('# just a note\n')).toThrow();
    expect(() => parseExcalidrawMd(md('```compressed-json\nnot base64 at all!\n```'))).toThrow();
  });

  it('plain .excalidraw files round-trip through the serializer', () => {
    const d = parseExcalidraw(JSON.stringify(drawing));
    const text = serializeDrawing(d.elements, d.appState ?? {}, d.files ?? {});
    const back = parseExcalidraw(text);
    expect(back.elements).toEqual(d.elements);
    expect(back.appState).toEqual({ viewBackgroundColor: '#ffffff' });
    expect(parseExcalidraw('').elements).toEqual([]);
  });

  it('deleted elements are not written', () => {
    const text = serializeDrawing([{ id: 'x', isDeleted: true }, { id: 'y', isDeleted: false }], {}, {});
    expect(parseExcalidraw(text).elements.map((e) => e.id)).toEqual(['y']);
  });
});

describe('file kinds of canvases', () => {
  it('knows drawings, boards and their names', () => {
    expect(kindOf('a/Sketch.excalidraw')).toBe('canvas');
    expect(kindOf('Sketch.excalidraw.md')).toBe('canvas');
    expect(kindOf('Plan.canvas')).toBe('board');
    expect(kindOf('Note.md')).toBe('note');
    expect(isDrawing('x.EXCALIDRAW')).toBe(true);
    expect(isBoard('x.canvas')).toBe(true);
    expect(labelOf('Sketch.excalidraw.md')).toBe('Sketch');
    expect(labelOf('Sketch.excalidraw')).toBe('Sketch');
    expect(labelOf('Plan.canvas')).toBe('Plan');
    expect(labelOf('pic.png')).toBe('pic.png');
  });
});
