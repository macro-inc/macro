/**
 * Coalesces dependency-driven query rereads while this page is hidden, or
 * while every reader of the query is in a parked desktop tab (`parked`).
 * Initial queries, explicit refetches, writes, and worker recovery never
 * enter this queue. Its listeners (visibility, and `onShown` for parked
 * readers showing) exist only while there is deferred work; teardown must
 * forget an operation before its key can be reused.
 */
export function createDeferredQueryRereads(
  run: (key: number, registrationOnly: boolean) => void,
  options: {
    parked?: (key: number) => boolean;
    onShown?: (listener: () => void) => () => void;
  } = {}
) {
  const page = typeof document === 'undefined' ? undefined : document;
  const parked = options.parked ?? (() => false);
  const pending = new Map<number, boolean>();
  let listening = false;
  let stopShown: (() => void) | undefined;

  const stopListening = () => {
    if (!listening) return;
    page?.removeEventListener('visibilitychange', flush);
    stopShown?.();
    stopShown = undefined;
    listening = false;
  };

  function request(key: number, registrationOnly = false): void {
    // An ordinary invalidation must not be weakened by a later recovery-only
    // registration request, which is forbidden from falling back to the API.
    const onlyRegister = (pending.get(key) ?? true) && registrationOnly;
    pending.delete(key);
    if (page?.visibilityState === 'hidden' || parked(key)) {
      pending.set(key, onlyRegister);
      if (!listening) {
        page?.addEventListener('visibilitychange', flush);
        stopShown = options.onShown?.(flush);
        listening = true;
      }
      return;
    }
    if (pending.size === 0) stopListening();
    run(key, onlyRegister);
  }

  function flush(): void {
    if (page?.visibilityState === 'hidden') return;
    const entries = [...pending];
    pending.clear();
    stopListening();
    // Use request again in case the page hides, or a reader is still parked,
    // during a catch-up callback.
    for (const [key, registrationOnly] of entries) {
      request(key, registrationOnly);
    }
  }

  return {
    request,
    forget(key: number) {
      pending.delete(key);
      if (pending.size === 0) stopListening();
    },
  };
}
