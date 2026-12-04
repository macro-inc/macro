import type { PaidPlanTier } from '@app/features/paywall/plans';
import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, createSignal, on, onCleanup } from 'solid-js';
import type { OnboardingContext } from '../context/onboarding-context';
import type { CheckoutReturn } from '../core/checkout';

/** Webhook settling can lag the Stripe redirect; poll this long before asking for a retry. */
const LICENSE_POLL_ATTEMPTS = 10;
const LICENSE_POLL_MS = 1_000;

export type PlanState =
  /** No paid license: offer the trial. */
  | { t: 'offer' }
  | { t: 'confirming' }
  /** Paid, or back from checkout: continuing re-checks the license. */
  | { t: 'continue'; stillWaiting: boolean };

/**
 * Stripe owns payment details. A success URL alone is not proof of payment:
 * the flow finishes only once the server reports an active or trialing license.
 * `checkoutReturn` is read reactively: the desktop app keeps the plan step
 * mounted while checkout runs in the system browser, and the success leg
 * arrives later as a `macro://` navigation that only changes the query.
 */
export function createPlanConfirmation(
  context: Pick<OnboardingContext, 'viewer' | 'refreshViewer' | 'track'>,
  options: {
    checkoutReturn: () => CheckoutReturn | undefined;
    onConfirmed: (tier: PaidPlanTier) => Promise<void>;
  }
) {
  const returnedTier = (): PaidPlanTier | undefined => {
    const checkoutReturn = options.checkoutReturn();
    return checkoutReturn?.t === 'success' ? checkoutReturn.tier : undefined;
  };
  const initialTier = returnedTier();
  let tier: PaidPlanTier = initialTier ?? 'premium';
  let handledReturn = false;
  const licensed = () => {
    const viewer = context.viewer();
    return viewer.t === 'signed-in' && viewer.viewer.licensed;
  };
  const [confirming, setConfirming] = createSignal(initialTier !== undefined);
  const [stillWaiting, setStillWaiting] = createSignal(false);
  let disposed = false;
  let polling = false;
  onCleanup(() => {
    disposed = true;
  });

  const confirm = async () => {
    if (polling) return;
    polling = true;
    setConfirming(true);
    setStillWaiting(false);
    try {
      for (let attempt = 0; attempt < LICENSE_POLL_ATTEMPTS; attempt++) {
        if (disposed) return;
        const viewer = await context.refreshViewer();
        if (disposed) return;
        if (viewer.t === 'signed-in' && viewer.viewer.licensed) {
          await options.onConfirmed(tier);
          return;
        }
        await new Promise((resolve) => setTimeout(resolve, LICENSE_POLL_MS));
      }
      setStillWaiting(true);
    } catch {
      setStillWaiting(true);
    } finally {
      polling = false;
      if (!disposed) setConfirming(false);
    }
  };

  /** Counts and confirms a checkout success once, whenever it arrives. */
  const handleReturn = (returned: PaidPlanTier) => {
    if (handledReturn) return;
    handledReturn = true;
    tier = returned;
    context.track('subscription_success', { type: returned });
    fireAndForget(confirm(), 'onboarding');
  };

  if (initialTier !== undefined) handleReturn(initialTier);
  else if (licensed()) fireAndForget(confirm(), 'onboarding');
  createEffect(
    on(
      returnedTier,
      (returned) => {
        if (returned !== undefined) handleReturn(returned);
      },
      { defer: true }
    )
  );

  const state = (): PlanState => {
    if (confirming()) return { t: 'confirming' };
    if (returnedTier() !== undefined || licensed())
      return { t: 'continue', stillWaiting: stillWaiting() };
    return { t: 'offer' };
  };

  return { state, confirm };
}
