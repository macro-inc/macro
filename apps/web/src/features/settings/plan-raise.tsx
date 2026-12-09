import {
  isUpgrade,
  type PaidPlanTier,
  PLAN_BY_TIER,
  type PlanTier,
  planPriceAt,
} from '@app/features/paywall/plans';
import { formatLocale, t } from '@app/lib/i18n';
import type { BillingInterval } from '@service-auth/generated/schemas/billingInterval';
import type { ConfirmDialogDisplayProps } from '@ui';
import { For } from 'solid-js';
import type { BillingState } from './core/billing-state';

/**
 * Whether moving a seat to `to` ends the subscription's free trial. Trials
 * are Pro-only, so the first seat above Pro ends one: the billing period
 * restarts that day and every seat is charged at full price. A seat already
 * above Pro means the trial has ended, whatever a stale status says.
 */
export function raiseEndsTrial(input: {
  trialing: boolean;
  to: PlanTier;
  /** Every seat's plan on the subscription, not only the rows shown. */
  seatPlans: readonly PlanTier[];
}): boolean {
  if (!input.trialing || !isUpgrade('premium', input.to)) return false;
  return !input.seatPlans.some((plan) => isUpgrade('premium', plan));
}

/** Whether Billing moving the viewer's own plan to `plan` ends a trial. */
export function planChangeEndsTrial(
  state: Pick<BillingState, 'hasPaid' | 'trialing' | 'teamPlans'>,
  plan: PaidPlanTier
): boolean {
  if (!state.hasPaid) return false;
  return raiseEndsTrial({
    trialing: state.trialing === true,
    to: plan,
    seatPlans: state.teamPlans ?? [],
  });
}

/** A plan's price as its card shows it, at the subscription's interval. */
function planPrice(
  plan: PaidPlanTier,
  interval: BillingInterval,
  perSeat: boolean
): string {
  // Plan prices are whole US dollars, written as the plan cards write them.
  const price = `$${planPriceAt(plan, interval)}`;
  const annual =
    interval === 'year' && PLAN_BY_TIER[plan].annualPrice !== undefined;
  if (perSeat) {
    return annual
      ? t('planRaise.priceAnnual', { price })
      : t('planRaise.priceMonthly', { price });
  }
  return annual
    ? t('planRaise.soloPriceAnnual', { price })
    : t('planRaise.soloPriceMonthly', { price });
}

function renewalDateLabel(value: string | undefined): string | undefined {
  if (!value) return;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return;
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  }).format(date);
}

function Paragraphs(props: { lines: string[] }) {
  return (
    <div class="flex flex-col gap-2">
      <For each={props.lines}>{(line) => <p>{line}</p>}</For>
    </div>
  );
}

/**
 * The confirmation before an owner or admin raises a seat in Team settings.
 * A raise applies now: the team's card pays the prorated difference for the
 * rest of the period, and the higher price runs from renewal. On a trialing
 * team the first seat above Pro instead ends the trial (`endsTrial`). No
 * amount is shown: the server has no preview for seat moves.
 */
export function seatRaiseConfirmation(input: {
  name: string;
  /** The viewer is moving their own seat. */
  self: boolean;
  from: PaidPlanTier;
  to: PaidPlanTier;
  interval: BillingInterval;
  renewalDate?: string;
  endsTrial: boolean;
}): ConfirmDialogDisplayProps {
  const plan = PLAN_BY_TIER[input.to].name;
  const from = PLAN_BY_TIER[input.from].name;
  const price = planPrice(input.to, input.interval, true);
  const name = input.name;

  if (input.endsTrial) {
    return {
      title: t('planRaise.trialTitle'),
      body: (
        <Paragraphs
          lines={[
            input.self
              ? t('planRaise.trialSeatSelf')
              : t('planRaise.trialSeat', { name }),
            input.self
              ? t('planRaise.trialSeatPriceSelf', { price })
              : t('planRaise.trialSeatPrice', { name, price }),
            t('planRaise.seatBackDown'),
          ]}
        />
      ),
      confirmLabel: t('planRaise.trialConfirm', { plan }),
    };
  }

  const date = renewalDateLabel(input.renewalDate);
  return {
    title: input.self
      ? t('planRaise.seatTitleSelf', { plan })
      : t('planRaise.seatTitle', { name, plan }),
    body: (
      <Paragraphs
        lines={[
          input.self
            ? t('planRaise.seatNowSelf', { from, plan })
            : t('planRaise.seatNow', { name, from, plan }),
          date
            ? t('planRaise.renewalPrice', { date, price })
            : t('planRaise.renewalPriceUndated', { price }),
          t('planRaise.seatBackDown'),
        ]}
      />
    ),
    confirmLabel: t('planRaise.seatConfirm', { plan }),
  };
}

/**
 * The warning before Billing moves a trialing subscriber to a plan above Pro:
 * a solo subscriber pays the full price today; a team owner's move ends the
 * whole team's trial.
 */
export function planRaiseTrialWarning(
  state: Pick<BillingState, 'teamRole'>,
  to: PaidPlanTier,
  interval: BillingInterval
): ConfirmDialogDisplayProps {
  const plan = PLAN_BY_TIER[to].name;
  if (state.teamRole === 'owner') {
    return {
      title: t('planRaise.trialTitle'),
      body: t('planRaise.trialOwner', { plan }),
      confirmLabel: t('planRaise.trialUpgradeConfirm'),
    };
  }
  return {
    title: t('planRaise.trialTitleSolo'),
    body: t('planRaise.trialSolo', {
      plan,
      price: planPrice(to, interval, false),
    }),
    confirmLabel: t('planRaise.trialUpgradeConfirm'),
  };
}
