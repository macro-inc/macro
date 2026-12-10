import { createEffect, on } from 'solid-js';

/**
 * Calls `onFailure` once each time one of a record's lists starts failing
 * while shown. A record's lists fail once the record is archived or out of
 * reach. Archive and restore reach teammates live; reading the record again
 * covers what that push misses, such as a client offline when it went out.
 */
export function whenListFails(failing: () => boolean, onFailure: () => void) {
  createEffect(
    on(
      failing,
      (failed, wasFailed) => {
        if (failed && !wasFailed) onFailure();
      },
      { defer: true }
    )
  );
}
