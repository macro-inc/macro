/**
 * Calls back once the page has been visible for `timeoutMs` in all. Time spent
 * hidden does not count: the cache is parked then. Returns its cancel function.
 */
export function visibleTimeout(
  onTimeout: () => void,
  timeoutMs: number
): () => void {
  let remainingMs = timeoutMs;
  let startedAt = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const pause = () => {
    if (timer === undefined) return;
    clearTimeout(timer);
    timer = undefined;
    remainingMs = Math.max(0, remainingMs - (performance.now() - startedAt));
  };
  const sync = () => {
    pause();
    if (isPageHidden()) return;
    startedAt = performance.now();
    timer = setTimeout(expire, remainingMs);
  };
  const cancel = () => {
    if (timer !== undefined) clearTimeout(timer);
    if (typeof document !== 'undefined')
      document.removeEventListener('visibilitychange', sync);
  };
  const expire = () => {
    cancel();
    onTimeout();
  };

  if (typeof document !== 'undefined')
    document.addEventListener('visibilitychange', sync);
  sync();
  return cancel;
}

/** How long the page was visible since a stopwatch started. */
export type VisibleStopwatch = {
  elapsedMs(): number;
  /** Freezes the reading and stops listening for visibility changes. */
  stop(): void;
};

/** Counts visible time only, as `visibleTimeout` does. */
export function visibleStopwatch(): VisibleStopwatch {
  let visibleMs = 0;
  let since: number | undefined;
  const settle = () => {
    if (since !== undefined) visibleMs += performance.now() - since;
    since = undefined;
  };
  const sync = () => {
    settle();
    if (!isPageHidden()) since = performance.now();
  };
  if (typeof document !== 'undefined')
    document.addEventListener('visibilitychange', sync);
  sync();
  return {
    elapsedMs: () =>
      visibleMs + (since === undefined ? 0 : performance.now() - since),
    stop() {
      settle();
      if (typeof document !== 'undefined')
        document.removeEventListener('visibilitychange', sync);
    },
  };
}

export const isPageHidden = (): boolean =>
  typeof document !== 'undefined' && document.visibilityState === 'hidden';
