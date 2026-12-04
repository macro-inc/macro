import { describe, expect, it } from 'vitest';
import { onboardingCheckoutRequest, parseCheckoutReturn } from './checkout';

const WEB_ORIGIN = 'https://macro.com';
const ONBOARDING = `${WEB_ORIGIN}/app/onboarding`;
const webReturn = (appPath: string) => `${WEB_ORIGIN}/app${appPath}`;

describe('onboardingCheckoutRequest', () => {
  it('returns both checkout legs to the onboarding flow with the plan', () => {
    expect(onboardingCheckoutRequest(webReturn, 'premium', 'trial')).toEqual({
      successUrl: `${ONBOARDING}?subscriptionSuccess=true&type=premium`,
      cancelUrl: `${ONBOARDING}?subscriptionCancel=true`,
      plan: 'premium',
      interval: 'month',
      onboardingTrial: true,
    });
  });

  it('buys Business annually when chosen, and Pro monthly whatever is chosen', () => {
    expect(
      onboardingCheckoutRequest(webReturn, 'business', 'standard', 'year')
    ).toMatchObject({
      plan: 'business',
      interval: 'year',
      onboardingTrial: false,
    });
    expect(
      onboardingCheckoutRequest(webReturn, 'premium', 'standard', 'year')
        .interval
    ).toBe('month');
  });

  it('uses standard paid terms for Max', () => {
    expect(
      onboardingCheckoutRequest(webReturn, 'max', 'standard')
    ).toMatchObject({
      plan: 'max',
      onboardingTrial: false,
    });
  });

  it('requests the trial only for Pro', () => {
    const request = onboardingCheckoutRequest(webReturn, 'max', 'trial');
    expect(request.plan).toBe('max');
    expect(request.onboardingTrial).toBe(false);
    expect(request.successUrl).toBe(
      `${ONBOARDING}?subscriptionSuccess=true&type=max`
    );
  });
});

describe('invite offers', () => {
  it('check out with paid terms so the server applies the invite promotion', () => {
    expect(
      onboardingCheckoutRequest(webReturn, 'premium', 'invite-offer')
        .onboardingTrial
    ).toBe(false);
  });
});

describe('parseCheckoutReturn', () => {
  it.each([
    [{}, undefined],
    [{ subscriptionCancel: 'true' }, { t: 'cancelled' }],
    [{ subscriptionSuccess: 'true' }, { t: 'success', tier: 'premium' }],
    [
      { subscriptionSuccess: 'true', type: 'max' },
      { t: 'success', tier: 'max' },
    ],
    [
      { subscriptionSuccess: 'true', type: 'business' },
      { t: 'success', tier: 'business' },
    ],
    [
      { subscriptionSuccess: 'true', type: 'anything' },
      { t: 'success', tier: 'premium' },
    ],
  ])('%o → %o', (params, expected) => {
    expect(parseCheckoutReturn(params)).toEqual(expected);
  });

  it('round-trips the legs the request builds', () => {
    const request = onboardingCheckoutRequest(webReturn, 'max', 'trial');
    const leg = (url: string) =>
      Object.fromEntries(new URL(url).searchParams.entries());
    expect(parseCheckoutReturn(leg(request.successUrl))).toEqual({
      t: 'success',
      tier: 'max',
    });
    expect(parseCheckoutReturn(leg(request.cancelUrl))).toEqual({
      t: 'cancelled',
    });
  });
});
