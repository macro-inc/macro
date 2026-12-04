export type UsageSummary = {
  monthlyPercent: number;
  periodEnd: string;
  unlimited: boolean;
  creditBalanceCents: number;
  creditScope: 'personal' | 'team';
  billingAccess: 'free' | 'payer' | 'team-member';
  existingUsageBilling?: { limitCents: number; suspended: boolean };
  autoReload: {
    settings: AutoReloadSettings;
    suspended: boolean;
    budget?: AutoReloadBudget;
  };
  /** The monthly credit limit on one-time purchases and what is left of it;
   * absent when there is no limit. A team member always has one. */
  purchaseLimit?: { limitCents: number; remainingCents: number };
};

export type UsagePreviewPlan = 'free' | 'paid';

export type AutoReloadSettings = {
  enabled: boolean;
  minimumBalanceCents: number;
  targetBalanceCents: number;
  monthlySpendLimitCents: number | null;
};

export const DEFAULT_AUTO_RELOAD: AutoReloadSettings = {
  enabled: false,
  minimumBalanceCents: 500,
  targetBalanceCents: 2_500,
  monthlySpendLimitCents: null,
};

/** The smallest reload the backend will charge, so target must exceed minimum by this much. */
export const MIN_RELOAD_CENTS = 50;

export const MAX_TARGET_BALANCE_CENTS = 500_000;

/**
 * The monthly spend limit also caps usage billing, which the backend clamps to
 * at least this much (`OVERAGE_LIMIT_MIN_CENTS`), so a smaller limit would be
 * silently raised.
 */
export const MIN_MONTHLY_SPEND_LIMIT_CENTS = 500;

export function monthlyUsagePercent(usedCents: number, includedCents: number) {
  if (includedCents <= 0) return usedCents > 0 ? 100 : 0;
  return Math.min(100, Math.max(0, (usedCents / includedCents) * 100));
}

export function formatCreditBalance(cents: number) {
  return new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency: 'USD',
    minimumFractionDigits: cents % 100 === 0 ? 0 : 2,
  }).format(cents / 100);
}

/** Parse decimal dollars without rounding fractional cents or accepting exponents. */
export function parseDollarInput(value: string): number | undefined {
  const match = /^(\d+)(?:\.(\d{1,2}))?$/.exec(value.trim());
  if (!match) return;
  const cents =
    Number(match[1]) * 100 + Number((match[2] ?? '').padEnd(2, '0'));
  return Number.isSafeInteger(cents) && cents > 0 ? cents : undefined;
}

export function validateAutoReload(
  settings: AutoReloadSettings
): string | undefined {
  if (settings.minimumBalanceCents <= 0)
    return 'Enter a minimum balance greater than $0.';
  if (
    settings.targetBalanceCents <
    settings.minimumBalanceCents + MIN_RELOAD_CENTS
  ) {
    return `Target balance must be greater than minimum balance by at least ${formatCreditBalance(MIN_RELOAD_CENTS)}.`;
  }
  if (settings.targetBalanceCents > MAX_TARGET_BALANCE_CENTS) {
    return `Target balance can be at most ${formatCreditBalance(MAX_TARGET_BALANCE_CENTS)}.`;
  }
  if (
    settings.monthlySpendLimitCents !== null &&
    settings.monthlySpendLimitCents < MIN_MONTHLY_SPEND_LIMIT_CENTS
  ) {
    return `Monthly spend limit must be at least ${formatCreditBalance(MIN_MONTHLY_SPEND_LIMIT_CENTS)}, or leave it blank.`;
  }
}

/** Reload purchases use UTC calendar months, independently of subscription renewal. */
export type AutoReloadBudget = {
  /** Authoritative cap status, including insufficient room for the minimum charge. */
  limitReached?: boolean;
  spentCents: number;
  limitCents: number;
  resetsAt: string;
};

/** The billing period a usage breakdown covers. */
export type UsageBreakdownPeriod = 'current' | 'previous';

/** What AI usage went to; a call belongs to the first that applies. */
export type UsageCategory =
  | 'agent_teammates'
  | 'routines'
  | 'chats_and_agents'
  | 'documents'
  | 'sdk_and_api'
  | 'other';

export const USAGE_CATEGORY_LABELS: Record<UsageCategory, string> = {
  agent_teammates: 'Agent teammates',
  routines: 'Routines',
  chats_and_agents: 'Chats & agents',
  documents: 'Documents',
  sdk_and_api: 'SDK & API',
  other: 'Other',
};

/** The routine, agent teammate or agent session behind part of a category. */
export type UsageSource = {
  kind: 'routine' | 'agent_teammate' | 'agent_session';
  id: string;
};

/** A part of a period's usage. `percentOfLimit` is `null` without a limit. */
export type UsageShare = {
  percentOfUsage: number;
  percentOfLimit: number | null;
};

export type UsageCategoryShare = UsageShare & {
  category: UsageCategory;
  /** Its largest sources, largest first. */
  top: Array<UsageShare & { source: UsageSource }>;
};

export type UsageBreakdown = {
  periodStart: string;
  periodEnd: string;
  /** Categories with usage, largest first. */
  categories: UsageCategoryShare[];
};

/** A whole percent, or "<1%" for a share that would round down to nothing. */
export function formatShare(percent: number): string {
  if (percent > 0 && percent < 0.5) return '<1%';
  return `${Math.round(percent)}%`;
}

/** "30% of usage · 12% of limit", or only the usage share without a limit. */
export function describeShare(share: UsageShare): string {
  const usage = `${formatShare(share.percentOfUsage)} of usage`;
  return share.percentOfLimit === null
    ? usage
    : `${usage} · ${formatShare(share.percentOfLimit)} of limit`;
}
