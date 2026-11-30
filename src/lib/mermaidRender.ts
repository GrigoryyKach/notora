// Mermaid diagrams: the library (several hundred KB in many chunks) is imported on the first diagram, never at start-up.
// Nothing is fetched: Mermaid draws SVG from the text, and its output is sanitised (`securityLevel: 'strict'`).

type Mermaid = typeof import('mermaid').default;
let loading: Promise<Mermaid> | null = null;
let counter = 0;

function load(): Promise<Mermaid> {
  loading ??= import('mermaid').then((m) => m.default);
  return loading;
}

/** Draws `source` into `host`. Errors are shown in the block itself. */
export async function renderMermaid(host: HTMLElement, source: string, dark: boolean): Promise<void> {
  const id = `nt-mermaid-${++counter}`;
  try {
    const mermaid = await load();
    mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: dark ? 'dark' : 'default', fontFamily: 'inherit', logLevel: 5 });
    const { svg } = await mermaid.render(id, source);
    host.classList.remove('cm-mermaid-error');
    host.innerHTML = svg;
  } catch (e) {
    host.classList.add('cm-mermaid-error');
    const msg = String(e instanceof Error ? e.message : e).split('\n').slice(0, 4).join('\n');
    host.replaceChildren();
    const title = document.createElement('div');
    title.className = 'cm-mermaid-error-title';
    title.textContent = 'Mermaid';
    const body = document.createElement('pre');
    body.textContent = msg;
    host.append(title, body);
  } finally {
    // A diagram with a mistake leaves its scratch element behind.
    // (The finished diagram carries the same id: it stays.)
    for (const n of [document.getElementById(id), document.getElementById('d' + id)]) if (n && !host.contains(n)) n.remove();
  }
}
