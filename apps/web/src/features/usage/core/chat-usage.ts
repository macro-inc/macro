import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import { monthlyUsagePercent } from './usage';

/**
 * How close the user is to being cut off: `low` once what they can still use
 * this period (allowance left, plus credits and reload headroom) is at most
 * this share of their monthly allowance.
 */
export const LOW_USAGE_REMAINING_SHARE = 0.2;

export type ChatUsageLevel = 'ok' | 'low' | 'out';

/** The usage the AI composers show: the Settings › Usage monthly limit. */
export type ChatUsage = {
  /** Share of this period's included AI used, 0–100, as Settings shows it. */
  percent: number;
  level: ChatUsageLevel;
  /** RFC 3339; when the allowance resets. */
  periodEnd: string;
};

/** What the composers show for a usage snapshot; nothing for unmetered plans. */
export function chatUsage(snapshot: AiUsageSnapshot): ChatUsage | undefined {
  if (snapshot.unlimited) return;
  return {
    percent: monthlyUsagePercent(snapshot.used_cents, snapshot.included_cents),
    level: chatUsageLevel(snapshot),
    periodEnd: snapshot.period_end,
  };
}

function chatUsageLevel(snapshot: AiUsageSnapshot): ChatUsageLevel {
  if (snapshot.blocked_reason || snapshot.remaining_cents <= 0) return 'out';
  if (
    snapshot.remaining_cents <=
    snapshot.included_cents * LOW_USAGE_REMAINING_SHARE
  )
    return 'low';
  return 'ok';
}
