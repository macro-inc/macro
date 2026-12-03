/**
 * When Home's widgets may start, and whether each one's page loaded. Every
 * artifact's origin downloads and parses the page runtime on its own, so the
 * widgets wait until Home's own content has painted and the browser is idle;
 * and a page that fails, or never says it is ready, collapses rather than
 * holding its slot.
 */

import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { ArtifactLoadState } from '../components/artifact-surface';

/** The longest Home waits for an idle moment before starting widgets. */
const IDLE_TIMEOUT_MS = 2000;
/** Where the browser has no idle callback (Safari), start after this. */
const IDLE_FALLBACK_MS = 300;

/** True once the browser has been idle after this mounted. */
export function createIdleStart(): Accessor<boolean> {
  const [started, setStarted] = createSignal(false);
  const start = () => setStarted(true);
  if ('requestIdleCallback' in window) {
    const handle = window.requestIdleCallback(start, {
      timeout: IDLE_TIMEOUT_MS,
    });
    onCleanup(() => window.cancelIdleCallback(handle));
  } else {
    const timer = setTimeout(start, IDLE_FALLBACK_MS);
    onCleanup(() => clearTimeout(timer));
  }
  return started;
}

/**
 * One widget page's load: what the surface reports, and `failed` when it
 * isn't ready within `timeoutMs`. A failed page stays failed until it mounts
 * again.
 */
export function createWidgetLoad(timeoutMs: number) {
  const [state, setState] = createSignal<ArtifactLoadState>('loading');
  const timer = setTimeout(() => {
    if (state() === 'loading') setState('failed');
  }, timeoutMs);
  onCleanup(() => clearTimeout(timer));

  const report = (next: ArtifactLoadState) => {
    if (state() === 'failed') return;
    if (next !== 'loading') clearTimeout(timer);
    setState(next);
  };
  return { state, report };
}
