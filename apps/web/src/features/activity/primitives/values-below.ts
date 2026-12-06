import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createElementSize } from '@solid-primitives/resize-observer';
import type { Accessor } from 'solid-js';

/** Narrower than this, a feed line can't hold a change's value, the record and the count. */
const INLINE_VALUES_MIN_WIDTH = 640;

/**
 * Whether a feed lists a property change's values under its line: when the
 * feed is narrow (a phone, a narrow split), where the record would be cut
 * off, or on touch, where a "+N" tooltip can't open.
 */
export function createValuesBelow(
  feed: Accessor<HTMLElement | undefined>
): Accessor<boolean> {
  const size = createElementSize(feed);
  return () =>
    isTouchDevice() ||
    (size.width ?? Number.POSITIVE_INFINITY) < INLINE_VALUES_MIN_WIDTH;
}
