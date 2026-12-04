import type { PaidPlanTier } from '@app/features/paywall/plans';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CheckoutReturn } from '../core/checkout';
import { createFakeOnboarding } from '../tests/fake-onboarding-context';
import { createPlanConfirmation } from './plan-confirmation';

let dispose: (() => void) | undefined;
afterEach(() => dispose?.());

function setup(initial: CheckoutReturn | undefined) {
  // The license appears on the first re-read, as once the webhook settled.
  const fake = createFakeOnboarding({ webhookPollsRemaining: 1 });
  const [checkoutReturn, setCheckoutReturn] = createSignal(initial);
  const confirmed: PaidPlanTier[] = [];
  const plan = createRoot((cleanup) => {
    dispose = cleanup;
    return createPlanConfirmation(fake.context, {
      checkoutReturn,
      onConfirmed: async (tier) => {
        confirmed.push(tier);
      },
    });
  });
  return { fake, plan, setCheckoutReturn, confirmed };
}

describe('plan confirmation', () => {
  it('confirms a checkout that returns while the plan step is already open', async () => {
    const { fake, plan, setCheckoutReturn, confirmed } = setup(undefined);
    expect(plan.state()).toEqual({ t: 'offer' });

    // The desktop app keeps the step mounted; the macro:// link only changes the query.
    setCheckoutReturn({ t: 'success', tier: 'max' });

    expect(plan.state()).toEqual({ t: 'confirming' });
    await vi.waitFor(() => expect(confirmed).toEqual(['max']));
    expect(fake.calls()).toContain('refreshViewer');
    expect(fake.events()).toEqual([
      { event: 'subscription_success', data: { type: 'max' } },
    ]);
  });

  it('confirms a checkout return it opened with once, however often the query repeats it', async () => {
    const { fake, setCheckoutReturn, confirmed } = setup({
      t: 'success',
      tier: 'premium',
    });
    setCheckoutReturn({ t: 'success', tier: 'premium' });

    await vi.waitFor(() => expect(confirmed).toEqual(['premium']));
    expect(
      fake.events().filter((e) => e.event === 'subscription_success')
    ).toHaveLength(1);
  });

  it('keeps offering plans after a cancelled checkout', () => {
    const { plan, setCheckoutReturn } = setup(undefined);
    setCheckoutReturn({ t: 'cancelled' });
    expect(plan.state()).toEqual({ t: 'offer' });
  });
});
