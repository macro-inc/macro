import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import type { PlanTier } from '../../paywall/plans';
import { MIN_RELOAD_CENTS, type UsageBreakdown } from '../../usage/core/usage';
import {
  type BillingSimulation,
  includedCents,
} from '../core/billing-simulation';

/** Each plan's default member reload limit, as the backend's plan catalog sets it. */
const PLAN_RELOAD_LIMITS: Record<PlanTier, number | undefined> = {
  free: undefined,
  premium: 20_000,
  business: 40_000,
  max: 100_000,
};

/** Adapt local fixture facts to the same decoder used by the live Usage view. */
export function fixtureSnapshot(state: BillingSimulation): AiUsageSnapshot {
  const included = includedCents(state);
  const now = new Date(state.now);
  const limit = state.autoReload.monthlySpendLimitCents;
  return {
    tier: state.tier,
    unlimited: state.unlimited,
    payer: 'billing-lab',
    can_manage_billing: state.role !== 'member',
    seats: state.role === 'solo' ? 1 : (state.team?.length ?? 4),
    period_start: state.periodStart,
    period_end: state.periodEnd,
    included_cents: included,
    used_cents: state.usedCents,
    remaining_cents: Math.max(0, included - state.usedCents),
    credit_balance_cents: state.creditBalanceCents,
    credits_shared_with_team: state.role !== 'solo',
    credits_consumed_cents: state.creditsConsumedCents,
    overage_enabled: state.overageEnabled,
    overage_limit_cents: state.overageLimitCents,
    overage_charged_cents:
      state.blockedReason === 'overage_limit_reached'
        ? state.overageLimitCents
        : 0,
    overage_suspended: state.overageSuspended,
    uncovered_cents: 0,
    blocked_reason: state.blockedReason,
    auto_reload: {
      minimum_balance_cents: state.autoReload.minimumBalanceCents,
      target_balance_cents: state.autoReload.targetBalanceCents,
      monthly_spend_limit_cents: state.autoReload.monthlySpendLimitCents,
      monthly_budget:
        limit === null
          ? null
          : {
              committed_cents: state.reloadSpentCents,
              resets_at: new Date(
                Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 1)
              ).toISOString(),
              limit_reached: limit - state.reloadSpentCents < MIN_RELOAD_CENTS,
            },
      suspended: state.reloadSuspended,
      active: state.autoReload.enabled && !state.reloadSuspended,
    },
    credit_purchase:
      state.tier === 'free' || state.unlimited
        ? undefined
        : {
            // Members fall back to the plan's default team limit, as on the
            // backend; a payer without a limit is uncapped.
            monthly_limit_cents:
              limit ??
              (state.role === 'member'
                ? (PLAN_RELOAD_LIMITS[state.tier] ?? null)
                : null),
            committed_cents: state.reloadSpentCents,
            resets_at: new Date(
              Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 1)
            ).toISOString(),
          },
  };
}

/**
 * A made-up split of the simulated usage: routines, chats and documents, with
 * a few named sources, so the Usage page's breakdown can be previewed.
 */
export function fixtureUsageBreakdown(
  state: BillingSimulation
): UsageBreakdown {
  const snapshot = fixtureSnapshot(state);
  const limitUsed =
    snapshot.unlimited || snapshot.included_cents <= 0
      ? null
      : (snapshot.used_cents / snapshot.included_cents) * 100;
  const share = (percentOfUsage: number) => ({
    percentOfUsage,
    percentOfLimit:
      limitUsed === null ? null : (percentOfUsage * limitUsed) / 100,
  });
  if (snapshot.used_cents <= 0) {
    return {
      periodStart: snapshot.period_start,
      periodEnd: snapshot.period_end,
      categories: [],
    };
  }
  return {
    periodStart: snapshot.period_start,
    periodEnd: snapshot.period_end,
    categories: [
      {
        category: 'routines',
        ...share(45),
        top: [
          { source: { kind: 'routine', id: 'lab-routine-1' }, ...share(30) },
          { source: { kind: 'routine', id: 'lab-routine-2' }, ...share(15) },
        ],
      },
      {
        category: 'chats_and_agents',
        ...share(35),
        top: [
          {
            source: { kind: 'agent_session', id: 'lab-session-1' },
            ...share(20),
          },
        ],
      },
      { category: 'documents', ...share(15), top: [] },
      { category: 'sdk_and_api', ...share(5), top: [] },
    ],
  };
}
