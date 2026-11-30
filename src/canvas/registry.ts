// The canvas that is on screen, for the self-test and the benchmark (they drive the app from inside the window).
import type { CanvasController } from './host';

export const canvasRegistry: { current: CanvasController | null } = { current: null };
