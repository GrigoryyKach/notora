// A small bus: the app announces which files changed on disk, and drawn query results listen.

import type { FileChange } from '../editor/env';

const listeners = new Set<(c: FileChange) => void>();

export function onFilesChanged(cb: (c: FileChange) => void): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

export function emitFilesChanged(c: FileChange) {
  for (const l of [...listeners]) l(c);
}
