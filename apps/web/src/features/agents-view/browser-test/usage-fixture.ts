import { authKeys } from '@queries/auth/keys';
import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import type { QueryClient } from '@tanstack/solid-query';

/**
 * Seeds the billing summary the composers' AI usage reads: `low` and `out`
 * per the page's `?usage`, otherwise 40% of the month used.
 */
export function seedAiUsage(client: QueryClient, usage: string | null) {
  const used = usage === 'out' ? 1_000 : usage === 'low' ? 850 : 400;
  const summary: AiUsageSnapshot = {
    tier: 'premium',
    unlimited: false,
    payer: 'macro|fixture',
    can_manage_billing: true,
    seats: 1,
    period_start: '2026-12-01T00:00:00Z',
    period_end: '2027-01-01T12:00:00Z',
    included_cents: 1_000,
    used_cents: used,
    credits_consumed_cents: 0,
    credit_balance_cents: 0,
    overage_enabled: false,
    overage_limit_cents: 0,
    overage_charged_cents: 0,
    overage_suspended: false,
    uncovered_cents: 0,
    remaining_cents: 1_000 - used,
    ...(usage === 'out' ? { blocked_reason: 'allowance_exhausted' } : {}),
  };
  client.setQueryData(authKeys.aiBillingSummary.queryKey, summary);
}
