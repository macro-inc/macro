/**
 * Which artifact previews on the Artifacts page run their page. Each live
 * preview is a running page and a content token, so at most a few run at
 * once: a card in view asks for a slot, holds it until it leaves the view,
 * and waits in line while every slot is taken.
 */

/** The cards running their page, and those waiting for a slot, in order. */
export type PreviewSlots = {
  live: readonly number[];
  waiting: readonly number[];
};

export const NO_PREVIEW_SLOTS: PreviewSlots = { live: [], waiting: [] };

/** `id` asks for a slot: it goes live when one is free, else waits in line. */
export function askForSlot(
  slots: PreviewSlots,
  id: number,
  limit: number
): PreviewSlots {
  if (slots.live.includes(id) || slots.waiting.includes(id)) return slots;
  if (slots.live.length < limit) {
    return { live: [...slots.live, id], waiting: slots.waiting };
  }
  return { live: slots.live, waiting: [...slots.waiting, id] };
}

/**
 * `id` gives up its slot or its place in line; the first card waiting takes a
 * freed slot.
 */
export function leaveSlot(
  slots: PreviewSlots,
  id: number,
  limit: number
): PreviewSlots {
  if (!slots.live.includes(id) && !slots.waiting.includes(id)) return slots;
  const live = slots.live.filter((held) => held !== id);
  const waiting = slots.waiting.filter((queued) => queued !== id);
  const free = Math.max(0, limit - live.length);
  return {
    live: [...live, ...waiting.slice(0, free)],
    waiting: waiting.slice(free),
  };
}
