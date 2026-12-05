import { type PaidPlanTier, PLAN_BY_TIER } from '@app/features/paywall/plans';
import { t } from '@app/lib/i18n';
import { fetchAiBillingSummary } from '@queries/auth';
import { type ConfirmDialogDisplayProps, confirmDialog } from '@ui';
import { ResultAsync } from 'neverthrow';

type BillingPosition = {
  tier: PaidPlanTier | 'free';
  unlimited: boolean;
  can_manage_billing: boolean;
};

/**
 * The personal paid plan joining a team would end: the viewer's own paid,
 * metered plan, which they pay for themself. Joining any team ends it (a paid
 * team then pays for their seat; on a free team they become free). Someone
 * joining a team is on none (one team at a time), so any plan they pay for is
 * their own.
 */
export function planEndedByJoining(
  summary: BillingPosition
): PaidPlanTier | undefined {
  if (summary.tier === 'free' || summary.unlimited) return;
  if (!summary.can_manage_billing) return;
  return summary.tier;
}

/** The warning shown before joining a team ends the viewer's `plan`. */
export function joinEndsPlanWarning(input: {
  plan: PaidPlanTier;
  teamName?: string;
}): ConfirmDialogDisplayProps {
  const plan = PLAN_BY_TIER[input.plan].name;
  return {
    title: t('teamJoin.endsPlanTitle', { plan }),
    body: input.teamName
      ? t('teamJoin.endsPlanBody', { plan, team: input.teamName })
      : t('teamJoin.endsPlanBodyUnnamed', { plan }),
    confirmLabel: t('teamJoin.endsPlanConfirm'),
  };
}

/**
 * Before the viewer joins a team: when they pay for a personal plan, warn
 * that joining ends it and resolve whether they still want to join. Without
 * a personal plan, or when their billing can't be read, joining goes ahead;
 * the server ends the plan either way.
 */
export async function confirmJoiningTeam(teamName?: string): Promise<boolean> {
  const summary = await ResultAsync.fromPromise(
    fetchAiBillingSummary(),
    (error) => error
  );
  if (summary.isErr()) return true;

  const plan = planEndedByJoining(summary.value);
  if (!plan) return true;

  return await confirmDialog(joinEndsPlanWarning({ plan, teamName }));
}
