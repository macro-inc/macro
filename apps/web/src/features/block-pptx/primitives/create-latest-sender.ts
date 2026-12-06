/**
 * Sends values as they change without a timer: a value goes out at once
 * when nothing is in flight; values that arrive while a send is running
 * collapse to the latest, which goes out as soon as that send settles. Typing
 * reaches the engine (and peers) on the next turn instead of after a quiet
 * period, and a slow engine sees one send per round trip, not one per key.
 */

export interface LatestSender<Value> {
  /** Sends `value` now, or after the send in flight; replaces any waiting value. */
  push: (value: Value) => void;
  /** Resolves once everything pushed so far has been sent. */
  flush: () => Promise<void>;
}

export function createLatestSender<Value>(
  send: (value: Value) => Promise<unknown>,
  onError: (error: unknown) => void
): LatestSender<Value> {
  let waiting: { value: Value } | undefined;
  let running: Promise<void> | undefined;

  const drain = async () => {
    while (waiting) {
      const { value } = waiting;
      waiting = undefined;
      try {
        await send(value);
      } catch (error) {
        onError(error);
      }
    }
    running = undefined;
  };

  return {
    push(value) {
      waiting = { value };
      running ??= drain();
    },
    async flush() {
      while (running) await running;
    },
  };
}
