import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import { match } from 'ts-pattern';
import { monthlyUsagePercent } from './usage';

/**
 * How close the user is to being cut off: `low` once what they can still use
 * this period (allowance left, plus credits) is at most this share of their
 * monthly allowance, unless automatic reload keeps refilling the credits.
 */
export const LOW_USAGE_REMAINING_SHARE = 0.2;

export type ChatUsageLevel = 'ok' | 'low' | 'out';

/**
 * What gets the user going again once usage is out: the month resetting (the
 * free plan, or nothing more specific known), more credits, or fixing the
 * payment that automatic reload failed on.
 */
export type ChatUsageOutReason = 'resets' | 'add-credits' | 'payment-failed';

/** The usage the AI composers show: the Settings › Usage monthly limit. */
export type ChatUsage = {
  /** Share of this period's included AI used, 0–100, as Settings shows it. */
  percent: number;
  level: ChatUsageLevel;
  /** Set when `level` is `out`. */
  outReason?: ChatUsageOutReason;
  /** RFC 3339; when the allowance resets. */
  periodEnd: string;
};

/** What the composers show for a usage snapshot; nothing for unmetered plans. */
export function chatUsage(snapshot: AiUsageSnapshot): ChatUsage | undefined {
  if (snapshot.unlimited) return;
  const level = chatUsageLevel(snapshot);
  return {
    percent: monthlyUsagePercent(snapshot.used_cents, snapshot.included_cents),
    level,
    ...(level === 'out' ? { outReason: outReason(snapshot) } : {}),
    periodEnd: snapshot.period_end,
  };
}

function chatUsageLevel(snapshot: AiUsageSnapshot): ChatUsageLevel {
  if (snapshot.blocked_reason || snapshot.remaining_cents <= 0) return 'out';
  // `remaining_cents` counts the credit balance but not future reloads, which
  // keep it between the reload thresholds until the monthly reload limit.
  const reload = snapshot.auto_reload;
  if (reload?.active && !reload.monthly_budget?.limit_reached) return 'ok';
  if (
    snapshot.remaining_cents <=
    snapshot.included_cents * LOW_USAGE_REMAINING_SHARE
  )
    return 'low';
  return 'ok';
}

function outReason(snapshot: AiUsageSnapshot): ChatUsageOutReason {
  if (snapshot.tier === 'free') return 'resets';
  return match(snapshot.blocked_reason)
    .with('overage_payment_failed', () => 'payment-failed' as const)
    .with(
      'allowance_exhausted',
      'overage_limit_reached',
      () => 'add-credits' as const
    )
    .with('free_allowance_exhausted', undefined, () => 'resets' as const)
    .exhaustive(() => 'resets' as const);
}

/** The allowance's reset day, `Jan 1`, in the given locale. */
export function formatUsageReset(
  periodEnd: string,
  locale: string
): string | undefined {
  const date = new Date(periodEnd);
  if (Number.isNaN(date.getTime())) return;
  return new Intl.DateTimeFormat(locale, {
    month: 'short',
    day: 'numeric',
  }).format(date);
}
