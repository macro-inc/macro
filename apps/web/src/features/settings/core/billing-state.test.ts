import type { PlanTier } from '@app/features/paywall/plans';
import { describe, expect, it } from 'vitest';
import {
  type BillingInput,
  describeSeatPlans,
  getBillingState,
  getFreePlanCheckoutRequest,
  resolvePlanTier,
} from './billing-state';
import { formatBillingAmount } from './format-billing-amount';

const baseline: BillingInput = {
  hasPaid: false,
  canManageSubscription: true,
  aiUsageEnabled: false,
  pending: false,
};

describe('billing presentation policy', () => {
  it('requests a confirmed first-month trial when a Free account selects Pro', () => {
    expect(getFreePlanCheckoutRequest('premium', true, 'year')).toEqual({
      plan: 'premium',
      interval: 'month',
      onboardingTrial: true,
    });
  });

  it('keeps Max checkout on paid terms', () => {
    expect(getFreePlanCheckoutRequest('max', true, 'year')).toEqual({
      plan: 'max',
      interval: 'year',
      onboardingTrial: false,
    });
  });

  it('buys Business monthly or annually as chosen', () => {
    expect(getFreePlanCheckoutRequest('business', true, 'month')).toEqual({
      plan: 'business',
      interval: 'month',
      onboardingTrial: false,
    });
    expect(getFreePlanCheckoutRequest('business', false, 'year')).toEqual({
      plan: 'business',
      interval: 'year',
      onboardingTrial: false,
    });
  });

  it('lets a returning customer purchase Pro without requesting another trial', () => {
    expect(getFreePlanCheckoutRequest('premium', false, 'month')).toEqual({
      plan: 'premium',
      interval: 'month',
      onboardingTrial: false,
    });
  });

  it.each<PlanTier>(['free', 'premium', 'max'])(
    'hides options for a team-paid member on %s',
    (tier) => {
      expect(
        getBillingState({
          ...baseline,
          teamRole: 'member',
          hasPaid: tier !== 'free',
          summary: { tier, canManageBilling: false },
        }).canChangePlan
      ).toBe(false);
    }
  );

  it.each([undefined, 'owner'] as const)(
    'allows a confirmed payer with role %s, but still requires subscription permission',
    (teamRole) => {
      const input: BillingInput = {
        ...baseline,
        teamRole,
        summary: { tier: 'free', canManageBilling: true },
      };
      expect(getBillingState(input).canChangePlan).toBe(true);
      expect(
        getBillingState({ ...input, canManageSubscription: false })
          .canChangePlan
      ).toBe(false);
    }
  );

  it.each<PlanTier>(['free', 'premium'])(
    'never offers a plan to a member who is not the owner, even one paying for themself (%s)',
    (tier) => {
      // A free team's member is their own payer, as is a member still on a
      // personal plan; only the owner buys for the team.
      const state = getBillingState({
        ...baseline,
        teamRole: 'member',
        hasPaid: tier !== 'free',
        summary: { tier, canManageBilling: true },
      });
      expect(state.canChangePlan).toBe(false);
      expect(state.canManageBilling).toBe(true);
      expect(state.billedThroughTeam).toBe(false);
    }
  );

  it.each([false, true])(
    'uses the license fallback while hiding unconfirmed member options (paid=%s)',
    (hasPaid) => {
      const state = getBillingState({
        ...baseline,
        hasPaid,
        teamRole: 'member',
      });
      expect(state.tier).toBe(hasPaid ? 'premium' : 'free');
      expect(state.canChangePlan).toBe(false);
    }
  );

  it('prefers the resolved Max tier over the paid license fallback', () => {
    expect(
      getBillingState({
        ...baseline,
        hasPaid: true,
        summary: { tier: 'max', canManageBilling: true },
      }).tier
    ).toBe('max');
  });

  it.each<[PlanTier | undefined, boolean, PlanTier]>([
    ['max', false, 'max'],
    ['free', true, 'free'],
    [undefined, true, 'premium'],
    [undefined, false, 'free'],
  ])(
    'resolves summary tier %s with paid access %s to %s',
    (summaryTier, hasPaid, expected) => {
      expect(resolvePlanTier(summaryTier, hasPaid)).toBe(expected);
    }
  );

  it('describes mixed seat plans without conflating Pro and Max', () => {
    expect(describeSeatPlans(['premium', 'premium', 'max'])).toBe(
      '2 Pro seats, 1 Max seat'
    );
    expect(describeSeatPlans(['business', 'max', 'business'])).toBe(
      '2 Business seats, 1 Max seat'
    );
  });
});

it.each([
  ['usd', 12345, '$123.45'],
  ['jpy', 3000, '¥3,000'],
  ['kwd', 1234, 'KWD\u00a01.234'],
  ['isk', 100000, 'ISK\u00a01,000'],
  ['ugx', 100000, 'UGX\u00a01,000'],
] as const)(
  'formats %s provider amounts in their real units',
  (currency, amount, expected) => {
    expect(formatBillingAmount(amount, currency, 'en-US')).toBe(expected);
  }
);
