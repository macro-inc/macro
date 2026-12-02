import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import {
  askForSlot,
  leaveSlot,
  NO_PREVIEW_SLOTS,
  type PreviewSlots,
} from '../core/preview-slots';

/**
 * How many artifact previews run their page at once on the Artifacts page:
 * about the cards a full window shows.
 */
export const MAX_LIVE_PREVIEWS = 8;

export type PreviewSlotPool = {
  /**
   * A card's slot, asked for while `wanted` (the card is in view) and given
   * up when it is not or the card unmounts. Call in the card's owner.
   * Whether the card may run its page.
   */
  claim(wanted: Accessor<boolean>): Accessor<boolean>;
};

/** The slots one Artifacts page shares among its cards. */
export function createPreviewSlotPool(
  limit: number = MAX_LIVE_PREVIEWS
): PreviewSlotPool {
  const [slots, setSlots] = createSignal<PreviewSlots>(NO_PREVIEW_SLOTS);
  let next = 0;
  return {
    claim(wanted) {
      next += 1;
      const id = next;
      const leave = () => setSlots((current) => leaveSlot(current, id, limit));
      // The card's visibility comes from an observer; follow it.
      createEffect(
        on(wanted, (want) => {
          if (want) setSlots((current) => askForSlot(current, id, limit));
          else leave();
        })
      );
      onCleanup(leave);
      return () => slots().live.includes(id);
    },
  };
}
