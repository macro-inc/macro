import { debounce } from '@core/util/debounce';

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

/** Drops DOM nodes and callbacks from the events Google's tag pushed. */
export function releaseClickedElements(dataLayer: readonly unknown[]) {
  for (const entry of dataLayer) {
    if (!isGoogleTagEvent(entry)) continue;
    for (const [key, value] of Object.entries(entry)) {
      if (value instanceof Node || typeof value === 'function') {
        delete entry[key];
      }
    }
  }
}

/**
 * Runs `releaseClickedElements` once clicks have settled for a few seconds.
 * Capture-phase listeners on `target` see every click, including ones whose
 * propagation the app stops.
 */
export function releaseClickedElementsAfterClicks(
  dataLayer: readonly unknown[],
  target: EventTarget = window
) {
  const release = debounce(() => releaseClickedElements(dataLayer), SETTLE_MS);
  for (const type of CLICK_EVENT_TYPES) {
    target.addEventListener(type, release, { capture: true, passive: true });
  }
}
