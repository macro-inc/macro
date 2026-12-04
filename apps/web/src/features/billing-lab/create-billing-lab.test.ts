import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createBillingLab } from './create-billing-lab';

describe('billing lab actions', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('adds credits only after the simulated checkout completes', async () => {
    const lab = createBillingLab('credits');
    const checkout = lab.usage.creditPurchase.buy(2_500);
    await vi.runAllTimersAsync();
    await checkout;
    expect(lab.payment()).toEqual({ kind: 'credits', amountCents: 2_500 });
    expect(lab.state().creditBalanceCents).toBe(2_500);
    const payment = lab.completePayment();
    await vi.runAllTimersAsync();
    await payment;
    expect(lab.state().creditBalanceCents).toBe(5_000);
    expect(lab.payment()).toBeUndefined();
  });

  it('fails one checkout without changing the balance, then permits a retry', async () => {
    const lab = createBillingLab('pro');
    lab.setFailNext(true);
    const failed = expect(lab.usage.creditPurchase.buy(2_500)).rejects.toThrow(
      'Simulated billing request failure'
    );
    await vi.runAllTimersAsync();
    await failed;
    expect(lab.state().creditBalanceCents).toBe(0);
    expect(lab.payment()).toBeUndefined();
    expect(lab.failNext()).toBe(false);
    expect(lab.pending()).toBe(false);
    const retry = lab.usage.creditPurchase.buy(2_500);
    await vi.runAllTimersAsync();
    await retry;
    expect(lab.payment()?.kind).toBe('credits');
  });

  it('keeps manual purchases outside the reload budget and preserves spend when raising the cap', async () => {
    const lab = createBillingLab('spending-limit');
    expect(lab.usage.autoReload.budget?.()).toEqual({
      limitCents: 5_000,
      spentCents: 5_000,
      resetsAt: '2026-11-01T00:00:00.000Z',
      limitReached: true,
    });
    const checkout = lab.usage.creditPurchase.buy(2_500);
    await vi.runAllTimersAsync();
    await checkout;
    const complete = lab.completePayment();
    await vi.runAllTimersAsync();
    await complete;
    expect(lab.state().creditBalanceCents).toBe(2_500);
    expect(lab.usage.autoReload.budget?.()?.spentCents).toBe(5_000);
    const save = lab.usage.autoReload.save({
      ...lab.state().autoReload,
      monthlySpendLimitCents: 10_000,
    });
    await vi.runAllTimersAsync();
    await save;
    expect(lab.usage.autoReload.budget?.()).toMatchObject({
      limitCents: 10_000,
      spentCents: 5_000,
    });
  });

  it('rejects billing settings for a team-paid member without opening a payment flow or changing them', async () => {
    const lab = createBillingLab('team-member');
    await expect(
      lab.usage.autoReload.save({ ...lab.state().autoReload, enabled: true })
    ).rejects.toThrow('Auto-Reload unavailable');
    await expect(lab.usage.paymentMethods.open()).rejects.toThrow(
      'Payment methods unavailable'
    );
    expect(lab.payment()).toBeUndefined();
    expect(lab.pending()).toBe(false);
    expect(lab.state().autoReload.enabled).toBe(false);
  });

  it.each([
    'team-owner',
    'team-owner-exhausted',
    'team-owner-reload-paused',
    'team-owner-spending-limit',
  ] as const)(
    'lets the payer manage shared credits in %s',
    async (scenario) => {
      const lab = createBillingLab(scenario);
      expect(lab.surface()).toBe('usage');
      expect(lab.usage.summary()?.billingAccess).toBe('payer');
      expect(lab.billing.teamSeatDescription()).toBe(
        '4 users • 3 Pro seats, 1 Max seat'
      );
      const before = lab.state().creditBalanceCents;
      const spent = lab.state().reloadSpentCents;
      const checkout = lab.usage.creditPurchase.buy(2_500);
      await vi.runAllTimersAsync();
      await checkout;
      const complete = lab.completePayment();
      await vi.runAllTimersAsync();
      await complete;
      expect(lab.state().creditBalanceCents).toBe(before + 2_500);
      expect(lab.state().reloadSpentCents).toBe(spent);
      expect(lab.notice()).toBe('Credits added to the shared team balance');
      const save = lab.usage.autoReload.save({
        enabled: true,
        minimumBalanceCents: 1_000,
        targetBalanceCents: 10_000,
        monthlySpendLimitCents: 10_000,
      });
      await vi.runAllTimersAsync();
      await save;
      expect(lab.state().autoReload.monthlySpendLimitCents).toBe(10_000);
      expect(lab.state().reloadSuspended).toBe(false);
      expect(lab.state().role).toBe('owner');
    }
  );

  it('discards an in-flight plan change after selecting another scenario', async () => {
    const lab = createBillingLab('pro');
    const upgrade = lab.billing.changePlan('max');
    lab.selectScenario('free');
    await vi.runAllTimersAsync();
    await upgrade;
    expect(lab.state().tier).toBe('free');
    expect(lab.state().usedCents).toBe(45);
    expect(lab.events()).toEqual([]);
    expect(lab.pending()).toBe(false);
  });

  it('exposes the subscription interval on paid scenarios and keeps it on free checkout', async () => {
    const pro = createBillingLab('pro');
    expect(pro.billing.interval?.()).toBe('month');

    const free = createBillingLab('free');
    expect(free.billing.interval?.()).toBeUndefined();
    const checkout = free.billing.checkout('business', 'year');
    await vi.runAllTimersAsync();
    await checkout;
    expect(free.payment()).toEqual({
      kind: 'subscription',
      tier: 'business',
      interval: 'year',
      seats: 1,
    });
    const complete = free.completePayment();
    await vi.runAllTimersAsync();
    await complete;
    expect(free.state().tier).toBe('business');
    expect(free.billing.interval?.()).toBe('year');
  });

  it('retains a failed payment for retry without activating the subscription', async () => {
    const lab = createBillingLab('free');
    const checkout = lab.billing.checkout('max', 'year');
    await vi.runAllTimersAsync();
    await checkout;
    lab.setFailNext(true);
    const failed = expect(lab.completePayment()).rejects.toThrow();
    await vi.runAllTimersAsync();
    await failed;
    expect(lab.state().tier).toBe('free');
    expect(lab.payment()?.kind).toBe('subscription');
    const retry = lab.completePayment();
    await vi.runAllTimersAsync();
    await retry;
    expect(lab.state().tier).toBe('max');
    expect(lab.state().interval).toBe('year');
    expect(lab.state().usedCents).toBe(0);
    expect(lab.payment()).toBeUndefined();
  });

  it('opens and resets the billing-cycle dialog state when changing scenarios', () => {
    const lab = createBillingLab('pro');
    expect(lab.cycleDialogPlan()).toBeNull();
    lab.setCycleDialogPlan('business');
    expect(lab.cycleDialogPlan()).toBe('business');
    lab.selectScenario('free');
    expect(lab.cycleDialogPlan()).toBeNull();
  });

  it('upgrades a free team by buying a seat for every member', async () => {
    const lab = createBillingLab('free-team-owner');
    expect(lab.surface()).toBe('billing');
    expect(lab.billing.hasPaid()).toBe(false);
    expect(lab.billing.teamRole()).toBe('owner');
    const checkout = lab.billing.checkout('business', 'month');
    await vi.runAllTimersAsync();
    await checkout;
    expect(lab.payment()).toEqual({
      kind: 'subscription',
      tier: 'business',
      interval: 'month',
      seats: 4,
    });
    const complete = lab.completePayment();
    await vi.runAllTimersAsync();
    await complete;
    expect(lab.state().tier).toBe('business');
    expect(lab.billing.teamSeatDescription()).toBe(
      '4 users • 4 Business seats'
    );
    expect(lab.notice()).toBe(
      'Team upgraded: 4 Business seats, one per member'
    );
  });

  it('opens Team settings from Billing for a team owner', () => {
    const lab = createBillingLab('team-owner');
    lab.billing.openTeamSettings?.();
    expect(lab.surface()).toBe('team');
    expect(lab.team.members()).toHaveLength(4);
  });

  it('offers a free team member no plans and bills them nothing', () => {
    const lab = createBillingLab('free-team-member');
    expect(lab.billing.teamRole()).toBe('member');
    expect(lab.billing.canChangePlan()).toBe(false);
    expect(lab.billing.billedThroughTeam()).toBe(false);
    expect(lab.billing.tier()).toBe('free');
  });

  it('opens the seat scenario on Team settings with a pending downgrade', () => {
    const lab = createBillingLab('team-owner-seats');
    expect(lab.surface()).toBe('team');
    expect(lab.team.seats()?.scheduled).toEqual({
      'macro|ada@example.com': { plan: 'premium' },
    });
    expect(createBillingLab('free-team-owner').team.seats()).toBeUndefined();
  });

  it('fails one seat change without moving the seat', async () => {
    const lab = createBillingLab('team-owner-seats');
    lab.setFailNext(true);
    const member = lab.team
      .members()
      .find((item) => item.user_id === 'macro|lee@example.com');
    if (!member) throw new Error('missing member');
    lab.team.seats()?.onChange(member, 'max');
    await vi.runAllTimersAsync();
    expect(lab.notice()).toBe('Seat change failed — simulated request error');
    expect(
      lab.state().team?.find((item) => item.userId === member.user_id)?.plan
    ).toBe('premium');
  });

  it('buys one seat for a person without a team', async () => {
    const lab = createBillingLab('free');
    const checkout = lab.billing.checkout('premium', 'month');
    await vi.runAllTimersAsync();
    await checkout;
    expect(lab.payment()).toMatchObject({ kind: 'subscription', seats: 1 });
  });
});
