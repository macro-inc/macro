import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import { monthlyUsagePercent } from './usage';

/**
 * How close the user is to being cut off: `low` once what they can still use
 * this period (allowance left, plus credits) is at most this share of their
 * monthly allowance, unless automatic reload keeps refilling the credits.
 */
export const LOW_USAGE_REMAINING_SHARE = 0.2;

export type ChatUsageLevel = 'ok' | 'low' | 'out';

/** The usage the AI composers meter: the Settings › Usage monthly limit. */
export type MeteredChatUsage = {
  /** Share of this period's included AI used, 0–100, as Settings shows it. */
  percent: number;
  level: ChatUsageLevel;
  /** RFC 3339; when the allowance resets. */
  periodEnd: string;
};

/** An agent account: it has no Macro AI to meter, only its own model key. */
export type AgentChatUsage = { level: 'agent' };

export type ChatUsage = MeteredChatUsage | AgentChatUsage;

/**
 * What the composers show for a usage snapshot: the agent notice for an agent
 * account, else the meter; nothing for unmetered plans.
 */
export function chatUsage(snapshot: AiUsageSnapshot): ChatUsage | undefined {
  if (snapshot.blocked_reason === 'agent_account') return { level: 'agent' };
  if (snapshot.unlimited) return;
  return {
    percent: monthlyUsagePercent(snapshot.used_cents, snapshot.included_cents),
    level: chatUsageLevel(snapshot),
    periodEnd: snapshot.period_end,
  };
}

export function isMeteredChatUsage(
  usage: ChatUsage | undefined
): usage is MeteredChatUsage {
  return usage !== undefined && usage.level !== 'agent';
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
