import { type Accessor, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  createPreviewSlotPool,
  type PreviewSlotPool,
} from './create-preview-slots';

/** A card claiming a slot while `inView`, unmounted by `dispose`. */
function card(pool: PreviewSlotPool, inView: Accessor<boolean>) {
  return createRoot((dispose) => ({ live: pool.claim(inView), dispose }));
}

describe('createPreviewSlotPool', () => {
  it('runs cards in view up to the limit, and the next in line when one leaves', () => {
    const pool = createPreviewSlotPool(1);
    const [firstInView, setFirstInView] = createSignal(true);
    const first = card(pool, firstInView);
    const second = card(pool, () => true);
    expect(first.live()).toBe(true);
    expect(second.live()).toBe(false);

    setFirstInView(false);
    expect(first.live()).toBe(false);
    expect(second.live()).toBe(true);

    // Unmounting gives the slot back.
    second.dispose();
    setFirstInView(true);
    expect(first.live()).toBe(true);
    first.dispose();
  });
});
