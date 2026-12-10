import { type Accessor, createEffect, on, untrack } from 'solid-js';

/**
 * An open composer follows the zones it opens in, as the grid follows the
 * device's: when one of `zones` changes (the device's, the person's own), an
 * untouched draft moves to the zone it would open in now (`apply`). It waits
 * while the composer is busy (a picker or menu open, a save under way):
 * rewriting the draft then would close the menu and drop what it staged. A
 * changed draft keeps its zone and moments.
 */
export function createComposerZoneFollow(input: {
  zones: Accessor<readonly (string | undefined)[]>;
  busy: Accessor<boolean>;
  isDirty: () => boolean;
  apply: () => void;
}) {
  let followed = untrack(input.zones).join('|');
  createEffect(
    on([input.zones, input.busy], ([zones, busy]) => {
      const key = zones.join('|');
      if (busy || key === followed) return;
      followed = key;
      if (!input.isDirty()) input.apply();
    })
  );
}
