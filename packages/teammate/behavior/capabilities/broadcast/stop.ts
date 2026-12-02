/**
 * Whether Macro staff have stopped this teammate, in this process's memory:
 * the broadcast handler sets it, and the guard and the
 * `halted` agent read it. It is one flag per process, so this module holds
 * it; the state file (`state.ts`) is the record, and a process that never
 * handled a broadcast (`bin/agent guard`) reads that instead. It knows no
 * brain: a brain that can end its running session subscribes with `onStop`.
 */

/** Why a tool call is refused while stopped: every brain reads it. */
export const stopReason =
  'Macro staff stopped all teammates; end now and do nothing else.';

/** How a wake's error starts when a stop refused or ended it. */
export const stoppedPrefix = 'stopped: ';

/** Whether a wake's error is a stop's: the wake never ran, or was ended by it. */
export const stopRefused = (error: string): boolean =>
  error.startsWith(stoppedPrefix);

export type StopFlag = {
  readonly stopped: () => boolean;
  /**
   * Calls `listener` when a stop comes, or at once if one stands, so a brain
   * or a script ends what it is running. Returns how to stop listening.
   */
  readonly onStop: (listener: () => void) => () => void;
  readonly set: (stopped: boolean) => void;
};

export const stopFlag = (): StopFlag => {
  let stopped = false;
  const listeners = new Set<() => void>();
  return {
    stopped: () => stopped,
    onStop: (listener) => {
      if (stopped) {
        listener();
        return () => undefined;
      }
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    set: (next) => {
      const stopping = next && !stopped;
      stopped = next;
      if (!stopping) return;
      // Each listener once: what it ended is over.
      const told = [...listeners];
      listeners.clear();
      for (const listener of told) listener();
    },
  };
};

/** This process's one flag. */
export const stop = stopFlag();
