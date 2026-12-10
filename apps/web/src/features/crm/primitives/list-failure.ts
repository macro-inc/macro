import { createEffect, on } from 'solid-js';

/**
 * Calls `onFailure` once each time one of a record's lists starts failing
 * while shown. A record's lists fail once the record is archived or out of
 * reach, and archiving sends teammates no event, so the record view reads the
 * record again to find out.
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
