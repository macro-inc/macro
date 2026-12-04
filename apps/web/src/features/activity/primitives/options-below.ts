import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createElementSize } from '@solid-primitives/resize-observer';
import type { Accessor } from 'solid-js';

/** Narrower than this, a feed line can't hold an option, its "+N", the record and the count. */
const INLINE_OPTIONS_MIN_WIDTH = 640;

/**
 * Whether a feed lists a change to several options under its line: when the
 * feed is narrow (a phone, a narrow split), or on touch, where the "+N"
 * tooltip can't open.
 */
export function createOptionsBelow(
  feed: Accessor<HTMLElement | undefined>
): Accessor<boolean> {
  const size = createElementSize(feed);
  return () =>
    isTouchDevice() ||
    (size.width ?? Number.POSITIVE_INFINITY) < INLINE_OPTIONS_MIN_WIDTH;
}
