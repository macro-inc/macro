/**
 * Google's tag (gtag.js) enhanced measurement handles every click. Form
 * interaction tracking pushes a `gtm.click-v2` event for any click, and
 * outbound and download tracking push `gtm.linkClick` for link clicks. Each
 * event carries the clicked element as `gtm.element`, and a link click also
 * carries an `eventCallback` that closes over it. Nothing trims
 * `window.dataLayer`, so those entries kept every view opened by a click
 * alive after it closed.
 *
 * The tag copies what it needs from an event while it handles it, so once
 * clicks settle, drop the element and callback references from the events
 * the tag pushed itself (`gtm.` names). Commands and events the app queued
 * are left alone: the tag may not have handled them yet. A Tag Manager
 * container that loads after a release replays these events without their
 * elements; the app's container is empty, so nothing reads them.
 */
const SETTLE_MS = 3000;
const GOOGLE_TAG_EVENT_PREFIX = 'gtm.';
const CLICK_EVENT_TYPES = ['click', 'auxclick', 'submit'] as const;

type GoogleTagEvent = Record<string, unknown> & { event: string };

function isGoogleTagEvent(entry: unknown): entry is GoogleTagEvent {
  if (typeof entry !== 'object' || entry === null) return false;
  if (!('event' in entry)) return false;
  return (
    typeof entry.event === 'string' &&
    entry.event.startsWith(GOOGLE_TAG_EVENT_PREFIX)
  );
}

/**
 * Drops DOM nodes and callbacks from the events Google's tag pushed, in the
 * entries from `start` up to `end`.
 */
export function releaseClickedElements(
  dataLayer: readonly unknown[],
  start = 0,
  end = dataLayer.length
) {
  for (let index = start; index < end; index++) {
    const entry = dataLayer[index];
    if (!isGoogleTagEvent(entry)) continue;
    for (const [key, value] of Object.entries(entry)) {
      if (value instanceof Node || typeof value === 'function') {
        delete entry[key];
      }
    }
  }
}

/**
 * Releases each entry between `SETTLE_MS` and twice that after it was
 * pushed, while clicks keep arriving. A click starts the timer when none is
 * running; each tick releases the entries that were already there at the
 * previous tick (or at the click), so an entry is never released before the
 * tag has had `SETTLE_MS` to handle it, and a steady stream of clicks cannot
 * postpone a release. The timer stops once a tick finds nothing new. Each
 * entry is scanned once. Capture-phase listeners on `target` see every
 * click, including ones whose propagation the app stops.
 */
export function releaseClickedElementsAfterClicks(
  dataLayer: readonly unknown[],
  target: EventTarget = window
) {
  let releasedUpTo = 0;
  let settledUpTo = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const tick = () => {
    const end = Math.min(settledUpTo, dataLayer.length);
    releaseClickedElements(dataLayer, Math.min(releasedUpTo, end), end);
    releasedUpTo = end;
    settledUpTo = dataLayer.length;
    timer =
      settledUpTo > releasedUpTo ? setTimeout(tick, SETTLE_MS) : undefined;
  };

  const onClick = () => {
    if (timer !== undefined) return;
    settledUpTo = dataLayer.length;
    timer = setTimeout(tick, SETTLE_MS);
  };

  for (const type of CLICK_EVENT_TYPES) {
    target.addEventListener(type, onClick, { capture: true, passive: true });
  }
}
