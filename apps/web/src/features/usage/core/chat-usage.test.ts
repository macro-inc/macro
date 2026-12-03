import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import { describe, expect, it } from 'vitest';
import { chatUsage } from './chat-usage';

const snapshot: AiUsageSnapshot = {
  tier: 'premium',
  unlimited: false,
  payer: 'macro|payer',
  can_manage_billing: true,
  seats: 1,
  period_start: '2026-12-01T00:00:00Z',
  period_end: '2027-01-01T00:00:00Z',
  included_cents: 1_000,
  used_cents: 400,
  credits_consumed_cents: 0,
  credit_balance_cents: 0,
  overage_enabled: false,
  overage_limit_cents: 0,
  overage_charged_cents: 0,
  overage_suspended: false,
  uncovered_cents: 0,
  remaining_cents: 600,
};

describe('chatUsage', () => {
  it('shows the monthly limit Settings shows, and nothing when unmetered', () => {
    expect(chatUsage(snapshot)).toEqual({
      percent: 40,
      level: 'ok',
      periodEnd: '2027-01-01T00:00:00Z',
    });
    expect(chatUsage({ ...snapshot, unlimited: true })).toBeUndefined();
  });

  it('warns once a fifth of the allowance or less is left to use', () => {
    expect(
      chatUsage({ ...snapshot, used_cents: 790, remaining_cents: 210 })?.level
    ).toBe('ok');
    expect(
      chatUsage({ ...snapshot, used_cents: 800, remaining_cents: 200 })?.level
    ).toBe('low');
  });

  it('counts credits and reload headroom as usage still available', () => {
    // The allowance is spent, but credits keep the user going.
    expect(
      chatUsage({
        ...snapshot,
        used_cents: 1_000,
        credit_balance_cents: 2_500,
        remaining_cents: 2_000,
      })
    ).toMatchObject({ percent: 100, level: 'ok' });
  });

  it('is out when the gate blocks or nothing is left', () => {
    expect(
      chatUsage({
        ...snapshot,
        used_cents: 1_000,
        remaining_cents: 0,
      })?.level
    ).toBe('out');
    expect(
      chatUsage({
        ...snapshot,
        blocked_reason: 'overage_payment_failed',
      })?.level
    ).toBe('out');
  });
});
