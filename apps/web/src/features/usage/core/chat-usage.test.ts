import type {
  AiAutoReloadSnapshot,
  AiUsageSnapshot,
} from '@service-auth/ai-billing-types';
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

const RELOAD: AiAutoReloadSnapshot = {
  minimum_balance_cents: 500,
  target_balance_cents: 2_500,
  monthly_spend_limit_cents: 10_000,
  monthly_budget: {
    committed_cents: 2_000,
    resets_at: '2027-01-01T00:00:00Z',
    limit_reached: false,
  },
  suspended: false,
  active: true,
};

// The allowance is spent and a small balance is left.
const SPENT = { ...snapshot, used_cents: 1_000, remaining_cents: 100 };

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

  it('trusts automatic reload to keep a small balance going, until its monthly limit', () => {
    expect(chatUsage(SPENT)?.level).toBe('low');
    expect(chatUsage({ ...SPENT, auto_reload: RELOAD })?.level).toBe('ok');
    expect(
      chatUsage({
        ...SPENT,
        auto_reload: {
          ...RELOAD,
          monthly_budget: {
            committed_cents: 10_000,
            resets_at: '2027-01-01T00:00:00Z',
            limit_reached: true,
          },
        },
      })?.level
    ).toBe('low');
    expect(
      chatUsage({
        ...SPENT,
        remaining_cents: 0,
        auto_reload: { ...RELOAD, active: false, suspended: true },
        blocked_reason: 'overage_payment_failed',
      })
    ).toMatchObject({ level: 'out' });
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

  it('gives an agent account its own level, never a meter or a warning', () => {
    // Whatever the rest of the snapshot says, an agent account has no Macro AI.
    for (const agent of [
      { ...snapshot, blocked_reason: 'agent_account' as const },
      {
        ...snapshot,
        used_cents: 900,
        remaining_cents: 0,
        blocked_reason: 'agent_account' as const,
      },
      {
        ...snapshot,
        unlimited: true,
        blocked_reason: 'agent_account' as const,
      },
    ]) {
      expect(chatUsage(agent)).toEqual({ level: 'agent' });
    }
  });
});
