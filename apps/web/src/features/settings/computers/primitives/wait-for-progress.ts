import { sleep } from '@core/util/sleep';
import type { Span } from '@macro-inc/observability';
import { PURCHASE_POLL_MS } from '../core/purchase-wait';

/** `stopped`: the caller stopped waiting, e.g. its dialog closed. */
type WaitEnded = 'settled' | 'timeout' | 'stopped';

function settled<Progress extends string>(
  progress: Progress | 'waiting' | undefined
): progress is Exclude<Progress, 'waiting'> {
  return progress !== undefined && progress !== 'waiting';
}

/**
 * Reads `read` every `pollMs` (default `PURCHASE_POLL_MS`) until it answers something other
 * than `waiting`, `waitMs` passes (`slow`), or `stopped()`. A read
 * that fails (`undefined`) is tried again until the deadline. The span's
 * `wait.ended` tells a timeout from a stop.
 */
export async function waitForProgress<Progress extends string>(options: {
  read: () => Promise<Progress | 'waiting' | undefined>;
  waitMs: number;
  pollMs?: number;
  span: Span;
  stopped: () => boolean;
}): Promise<Exclude<Progress, 'waiting'> | 'slow'> {
  const started = Date.now();
  let polls = 0;
  // Why the wait ended: both a timeout and a stop answer `slow`.
  let ended: WaitEnded = 'stopped';
  try {
    while (!options.stopped()) {
      polls += 1;
      const progress = await options.read();
      if (settled(progress)) {
        ended = 'settled';
        return progress;
      }
      if (Date.now() - started >= options.waitMs) {
        ended = 'timeout';
        return 'slow';
      }
      await sleep(options.pollMs ?? PURCHASE_POLL_MS);
    }
    return 'slow';
  } finally {
    options.span.setAttr('wait.polls', polls);
    options.span.setAttr('wait.ms', Date.now() - started);
    options.span.setAttr('wait.ended', ended);
  }
}
