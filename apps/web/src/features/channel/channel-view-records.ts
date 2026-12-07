import { type Accessor, createEffect, on, onCleanup } from 'solid-js';

/**
 * When an open channel records that it was viewed: once on entry (when
 * `ready`, after its first page and last view load) and once on leaving
 * (unmount, even before entry). A background desktop tab leaves when it parks and enters again
 * when it shows, calling `onLeave` or `onReturn` first. Unmounting a parked channel
 * (closing or discarding its tab) records nothing: nobody saw what arrived
 * while it was parked.
 */
export function createChannelViewRecords(options: {
  ready: Accessor<boolean>;
  shown: Accessor<boolean>;
  record: () => void;
  onLeave: () => void;
  onReturn: () => void;
}): void {
  let entered = false;
  let parked = false;
  createEffect(
    on([options.ready, options.shown], ([ready, shown], previous) => {
      parked = !shown;
      if (!entered) {
        if (!ready || !shown) return;
        entered = true;
        options.record();
        return;
      }
      if (shown === previous?.[1]) return;
      if (shown) options.onReturn();
      else options.onLeave();
      options.record();
    })
  );
  onCleanup(() => {
    if (!parked) options.record();
  });
}
