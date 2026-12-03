import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { getFreePlanCheckoutRequest } from '../core/billing-state';
import { BillingPlanCard } from './billing-plan-card';

afterEach(cleanup);

it.each([true, false, undefined])(
  'only advertises and requests a confirmed trial (eligible=%s)',
  (trialEligible) => {
    const checkout = vi.fn();
    render(() => (
      <BillingPlanCard
        plan="premium"
        interval="year"
        state={{
          hasPaid: false,
          tier: 'free',
          aiUsageEnabled: false,
          pending: false,
          trialEligible,
        }}
        onSelectPlan={(plan, interval) =>
          checkout(
            getFreePlanCheckoutRequest(plan, trialEligible === true, interval)
          )
        }
      />
    ));
    expect(screen.queryByText('Free for one month!') !== null).toBe(
      trialEligible === true
    );
    const button = screen.getByRole('button', { name: 'Get Pro' });
    expect(button.hasAttribute('disabled')).toBe(trialEligible === undefined);
    fireEvent.click(button);
    if (trialEligible === undefined) {
      expect(checkout).not.toHaveBeenCalled();
    } else {
      expect(checkout).toHaveBeenCalledWith({
        plan: 'premium',
        interval: 'month',
        onboardingTrial: trialEligible,
      });
    }
  }
);

it.each([
  ['owner', true],
  ['member', false],
  [undefined, false],
] as const)(
  'tells a free team owner the upgrade covers every member (role=%s)',
  (teamRole, shown) => {
    render(() => (
      <BillingPlanCard
        plan="business"
        interval="month"
        state={{
          hasPaid: false,
          tier: 'free',
          teamRole,
          aiUsageEnabled: false,
          pending: false,
          trialEligible: false,
        }}
        onSelectPlan={() => {}}
      />
    ));
    expect(
      screen.queryByText(
        'Upgrades your whole team: one seat for each member.'
      ) !== null
    ).toBe(shown);
  }
);
