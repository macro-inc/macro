import type { BillingInterval } from '@service-auth/generated/schemas/billingInterval';
import { match } from 'ts-pattern';
import {
  isUpgrade,
  type PaidPlanTier,
  type PlanTier,
  planPriceAt,
} from '../../paywall/plans';
import type { AutoReloadSettings } from '../../usage/core/usage';
import { DEFAULT_AUTO_RELOAD } from '../../usage/core/usage';

/** Deliberately fixed fixture values; production pricing still comes from the API. */
export const FIXTURE_ALLOWANCES: Record<PlanTier, number> = {
  free: 100,
  premium: 2_000,
  business: 6_000,
  max: 20_000,
};

export const SCENARIOS = [
  {
    id: 'max-to-pro',
    group: 'Plan changes',
    title: 'Max → Pro at renewal',
    description:
      'A downgrade is scheduled. Max access and usage stay in place until renewal.',
  },
  {
    id: 'max',
    group: 'Plan changes',
    title: 'Max, mid-cycle',
    description: 'Inspect Max access and usage during an active billing cycle.',
  },
  {
    id: 'pro',
    group: 'Plan changes',
    title: 'Pro, ready to upgrade',
    description:
      'Upgrade to Max and inspect the fresh allowance without moving the renewal date.',
  },
  {
    id: 'pro-trial',
    group: 'Plan changes',
    title: 'Pro trial, upgrading',
    description:
      'A solo Pro trial. Upgrading to Business or Max ends the trial and charges the full price today.',
  },
  {
    id: 'canceling',
    group: 'Plan changes',
    title: 'Subscription ending',
    description:
      'Paid access lasts until renewal, then the account becomes Free.',
  },
  {
    id: 'free',
    group: 'Usage & credits',
    title: 'Free account',
    description: 'Preview the plan cards, free allowance, and upgrade flow.',
  },
  {
    id: 'free-exhausted',
    group: 'Usage & credits',
    title: 'Free limit reached',
    description: 'The free allowance is exhausted. View the upgrade prompt.',
  },
  {
    id: 'pro-exhausted',
    group: 'Usage & credits',
    title: 'Pro limit reached',
    description: 'Included AI is exhausted and no credits remain.',
  },
  {
    id: 'credits',
    group: 'Usage & credits',
    title: 'Using additional credits',
    description:
      'Included usage is exhausted. A prepaid balance keeps AI available.',
  },
  {
    id: 'reload-paused',
    group: 'Usage & credits',
    title: 'Automatic reload paused',
    description:
      'A reload payment failed. Inspect the paused state and retry controls.',
  },
  {
    id: 'spending-limit',
    group: 'Usage & credits',
    title: 'Monthly reload limit reached',
    description:
      'A monthly auto-reload cap is reached. Adjust the limit, add credits, or wait for reset.',
  },
  {
    id: 'payment-failed',
    group: 'Usage & credits',
    title: 'Usage payment failed',
    description: 'Preview the payment-failure message and payment-method flow.',
  },
  {
    id: 'team-member',
    group: 'Teams',
    title: 'Team-paid Max member',
    description:
      'The team pays for this seat; billing controls belong to the owner.',
  },
  {
    id: 'free-team-owner',
    group: 'Teams',
    title: 'Free team owner upgrading',
    description:
      'A free team of four. Upgrading buys a seat for every member and moves the whole team to the plan.',
  },
  {
    id: 'free-team-member',
    group: 'Teams',
    title: 'Free team member',
    description:
      'A member of a free team. Only the owner can upgrade, and the upgrade covers every member.',
  },
  {
    id: 'team-owner-seats',
    group: 'Teams',
    title: 'Team owner changing seats',
    description:
      'Team settings for a paid team. Raise a member’s seat (charged now, prorated), lower one (at renewal), or remove a member (unused time credited).',
  },
  {
    id: 'team-owner-trial',
    group: 'Teams',
    title: 'Team on a Pro trial',
    description:
      'Team settings for a team of four Pro seats in its free trial. Its first seat above Pro ends the trial and charges every seat today.',
  },
  {
    id: 'join-team-with-pro',
    group: 'Teams',
    title: 'Joining a team with Pro',
    description:
      'Someone paying for Pro accepts a team invite. Joining ends their plan and refunds the unused time.',
  },
  {
    id: 'team-owner',
    group: 'Teams',
    title: 'Mixed-plan team owner',
    description:
      'Manage shared credits and automatic reload for one Max seat and three Pro seats. Included usage is per seat.',
  },
  {
    id: 'team-owner-exhausted',
    group: 'Teams',
    title: 'Team credits exhausted',
    description:
      'The owner has exhausted their included usage and the shared credit balance is empty. Buy credits or enable automatic reload.',
  },
  {
    id: 'team-owner-reload-paused',
    group: 'Teams',
    title: 'Team reload paused',
    description:
      'A reload on the owner’s card failed. Update payment methods and save the team’s reload settings to retry.',
  },
  {
    id: 'team-owner-spending-limit',
    group: 'Teams',
    title: 'Team monthly reload limit',
    description:
      'The team’s $50 monthly auto-reload cap is spent. The owner can raise it or buy shared credits manually.',
  },
  {
    id: 'team-agent-account',
    group: 'Teams',
    title: 'Agent account on a team',
    description:
      'An agent account on a paying team: a free seat with no Macro AI. Usage and the limit dialog say so, with no plan, credit, or reload offers.',
  },
  {
    id: 'unlimited',
    group: 'Access & loading',
    title: 'Unlimited access',
    description: 'Inspect the unlimited allowance and hidden credit controls.',
  },
  {
    id: 'loading',
    group: 'Access & loading',
    title: 'Loading usage',
    description: 'The usage summary has not arrived yet.',
  },
  {
    id: 'error',
    group: 'Access & loading',
    title: 'Usage unavailable',
    description: 'Inspect the error state and Try again action.',
  },
  {
    id: 'before-launch',
    group: 'Access & loading',
    title: 'Before billing launch',
    description: 'Inspect disabled usage controls before launch.',
  },
] as const;

export type ScenarioId = (typeof SCENARIOS)[number]['id'];
export type LabTeamRole = 'owner' | 'admin' | 'member';
/** A person on the viewer's team, as the owner's Team settings lists them. */
export type LabTeamMember = {
  userId: string;
  role: LabTeamRole;
  /** The seat's plan; meaningful once the team pays. */
  plan: PaidPlanTier;
  /** A cheaper plan the seat moves to at renewal. */
  scheduledPlan?: PaidPlanTier;
};
/** A team invite the viewer can accept. */
export type LabInvite = { teamName: string; teamPays: boolean };
export type LimitReason =
  | 'allowance_exhausted'
  | 'free_allowance_exhausted'
  | 'overage_limit_reached'
  | 'overage_payment_failed'
  | 'agent_account';
export type BillingSimulation = {
  scenario: ScenarioId;
  tier: PlanTier;
  interval?: BillingInterval;
  scheduledPlan?: PlanTier;
  now: string;
  periodStart: string;
  periodEnd: string;
  /** While the subscription is in its Pro trial: when the trial ends. */
  trialEnd?: string;
  usedCents: number;
  creditBalanceCents: number;
  creditsConsumedCents: number;
  role: 'solo' | 'owner' | 'member';
  unlimited: boolean;
  status: 'ready' | 'loading' | 'error' | 'before-launch';
  blockedReason?: LimitReason;
  overageEnabled: boolean;
  overageSuspended: boolean;
  overageLimitCents: number;
  autoReload: AutoReloadSettings;
  reloadSuspended: boolean;
  reloadSpentCents: number;
  /** The owner's team, first entry the owner (the viewer). A free team's
   * upgrade buys one seat per member. */
  team?: LabTeamMember[];
  invite?: LabInvite;
};

export const LAB_TEAM_NAME = 'Northwind';
export const LAB_OWNER_ID = 'macro|maya@example.com';

function labTeam(
  plans: readonly [PaidPlanTier, PaidPlanTier, PaidPlanTier, PaidPlanTier]
): LabTeamMember[] {
  return [
    { userId: LAB_OWNER_ID, role: 'owner', plan: plans[0] },
    { userId: 'macro|sam@example.com', role: 'admin', plan: plans[1] },
    { userId: 'macro|ada@example.com', role: 'member', plan: plans[2] },
    { userId: 'macro|lee@example.com', role: 'member', plan: plans[3] },
  ];
}

/** The plan a person joining a paid team gets: Pro, or Business on an
 * annually billed team, where Pro isn't sold. */
export function joiningSeatPlan(interval?: BillingInterval): PaidPlanTier {
  return interval === 'year' ? 'business' : 'premium';
}

export function parseScenario(value: string | null): ScenarioId {
  return (
    SCENARIOS.find((scenario) => scenario.id === value)?.id ?? 'max-to-pro'
  );
}

export function includedCents(state: BillingSimulation): number {
  // The live summary reports the viewer's seat allowance, not a pooled team quota.
  return FIXTURE_ALLOWANCES[state.tier];
}

export function createScenario(scenario: ScenarioId): BillingSimulation {
  const state: BillingSimulation = {
    scenario,
    tier: 'premium',
    interval: 'month',
    now: '2026-10-15T12:00:00.000Z',
    periodStart: '2026-10-01T12:00:00.000Z',
    periodEnd: '2026-11-01T12:00:00.000Z',
    usedCents: 1_000,
    creditBalanceCents: 0,
    creditsConsumedCents: 0,
    role: 'solo',
    unlimited: false,
    status: 'ready',
    overageEnabled: false,
    overageSuspended: false,
    overageLimitCents: 5_000,
    autoReload: { ...DEFAULT_AUTO_RELOAD },
    reloadSuspended: false,
    reloadSpentCents: 0,
  };
  const teamOwner: BillingSimulation = {
    ...state,
    tier: 'max',
    role: 'owner',
    usedCents: 15_000,
    creditBalanceCents: 2_500,
    team: labTeam(['max', 'premium', 'premium', 'premium']),
    overageEnabled: true,
    autoReload: {
      ...state.autoReload,
      enabled: true,
      monthlySpendLimitCents: 5_000,
    },
  };
  return match(scenario)
    .returnType<BillingSimulation>()
    .with('max-to-pro', () => ({
      ...state,
      tier: 'max',
      usedCents: 12_000,
      scheduledPlan: 'premium',
    }))
    .with('max', () => ({ ...state, tier: 'max', usedCents: 12_000 }))
    .with('pro-trial', () => ({ ...state, trialEnd: state.periodEnd }))
    .with('canceling', () => ({ ...state, scheduledPlan: 'free' }))
    .with('free', () => ({
      ...state,
      tier: 'free',
      interval: undefined,
      usedCents: 45,
    }))
    .with('free-exhausted', () => ({
      ...state,
      tier: 'free',
      interval: undefined,
      usedCents: 100,
      blockedReason: 'free_allowance_exhausted',
    }))
    .with('pro-exhausted', () => ({
      ...state,
      usedCents: 2_000,
      blockedReason: 'allowance_exhausted',
    }))
    .with('credits', () => ({
      ...state,
      usedCents: 2_000,
      creditBalanceCents: 2_500,
    }))
    .with('reload-paused', () => ({
      ...state,
      usedCents: 2_000,
      overageEnabled: true,
      reloadSuspended: true,
      autoReload: { ...state.autoReload, enabled: true },
    }))
    .with('spending-limit', () => ({
      ...state,
      usedCents: 2_000,
      overageEnabled: true,
      autoReload: {
        ...state.autoReload,
        enabled: true,
        monthlySpendLimitCents: 5_000,
      },
      reloadSpentCents: 5_000,
      blockedReason: 'allowance_exhausted',
    }))
    .with('payment-failed', () => ({
      ...state,
      usedCents: 2_000,
      overageEnabled: true,
      overageSuspended: true,
      blockedReason: 'overage_payment_failed',
      reloadSuspended: true,
      autoReload: { ...state.autoReload, enabled: true },
    }))
    .with('team-member', () => ({
      ...state,
      tier: 'max',
      role: 'member',
      usedCents: 12_000,
    }))
    .with('free-team-owner', () => ({
      ...state,
      tier: 'free',
      interval: undefined,
      role: 'owner',
      usedCents: 45,
      team: labTeam(['premium', 'premium', 'premium', 'premium']),
    }))
    .with('free-team-member', () => ({
      ...state,
      tier: 'free',
      interval: undefined,
      role: 'member',
      usedCents: 45,
    }))
    .with('team-owner-seats', () => ({
      ...teamOwner,
      team: labTeam(['max', 'business', 'max', 'premium']).map((member) =>
        member.userId === 'macro|ada@example.com'
          ? { ...member, scheduledPlan: 'premium' }
          : member
      ),
    }))
    .with('team-owner-trial', () => ({
      ...teamOwner,
      tier: 'premium',
      usedCents: 1_000,
      creditBalanceCents: 0,
      overageEnabled: false,
      autoReload: { ...state.autoReload },
      trialEnd: state.periodEnd,
      team: labTeam(['premium', 'premium', 'premium', 'premium']),
    }))
    .with('join-team-with-pro', () => ({
      ...state,
      invite: { teamName: LAB_TEAM_NAME, teamPays: true },
    }))
    .with('team-owner', () => teamOwner)
    .with('team-owner-exhausted', () => ({
      ...teamOwner,
      usedCents: FIXTURE_ALLOWANCES.max,
      creditBalanceCents: 0,
      overageEnabled: false,
      autoReload: { ...teamOwner.autoReload, enabled: false },
      blockedReason: 'allowance_exhausted',
    }))
    .with('team-owner-reload-paused', () => ({
      ...teamOwner,
      usedCents: FIXTURE_ALLOWANCES.max,
      creditBalanceCents: 0,
      reloadSuspended: true,
      blockedReason: 'allowance_exhausted',
    }))
    .with('team-owner-spending-limit', () => ({
      ...teamOwner,
      usedCents: FIXTURE_ALLOWANCES.max,
      creditBalanceCents: 500,
      reloadSpentCents: 5_000,
    }))
    .with('team-agent-account', () => ({
      ...state,
      tier: 'max',
      role: 'member',
      usedCents: 0,
      blockedReason: 'agent_account',
    }))
    .with('unlimited', () => ({ ...state, tier: 'max', unlimited: true }))
    .with('loading', () => ({ ...state, status: 'loading' }))
    .with('error', () => ({ ...state, status: 'error' }))
    .with('before-launch', () => ({ ...state, status: 'before-launch' }))
    .with('pro', () => state)
    .exhaustive();
}

function nextPlanInterval(
  state: BillingSimulation,
  tier: PlanTier,
  interval?: BillingInterval
): BillingInterval | undefined {
  if (tier === 'free') return undefined;
  if (state.tier === 'free') return interval ?? 'month';
  return state.interval ?? 'month';
}

/** UI fixture transitions only; the backend remains the billing-policy authority. */
export function changePlan(
  state: BillingSimulation,
  tier: PlanTier,
  interval?: BillingInterval
): BillingSimulation {
  if (state.role === 'member') return state;
  if (tier === state.tier)
    return {
      ...state,
      scheduledPlan: undefined,
      team: withOwnerSeat(state.team, (seat) => ({
        ...seat,
        scheduledPlan: undefined,
      })),
    };
  if (!isUpgrade(state.tier, tier))
    return {
      ...state,
      scheduledPlan: tier,
      team:
        tier === 'free'
          ? state.team
          : withOwnerSeat(state.team, (seat) => ({
              ...seat,
              scheduledPlan: tier,
            })),
    };
  if (tier === 'free') return state;
  const paying = raiseEndsTrial(state, tier) ? endTrial(state) : state;
  return {
    ...paying,
    tier,
    interval: nextPlanInterval(state, tier, interval),
    scheduledPlan: undefined,
    usedCents: 0,
    blockedReason: undefined,
    team:
      // A free team that starts paying buys a seat for every member, all on
      // the one plan; a paying owner's upgrade moves only their own seat.
      state.tier === 'free'
        ? state.team?.map((member) => ({
            ...member,
            plan: tier,
            scheduledPlan: undefined,
          }))
        : withOwnerSeat(state.team, (seat) => ({
            ...seat,
            plan: tier,
            scheduledPlan: undefined,
          })),
  };
}

/**
 * Whether moving a seat to `plan` ends the Pro trial: the subscription's first
 * seat above Pro does (a solo subscriber's plan is their one seat).
 */
export function raiseEndsTrial(
  state: BillingSimulation,
  plan: PaidPlanTier
): boolean {
  if (!state.trialEnd || !isUpgrade('premium', plan)) return false;
  return !(state.team ?? []).some((member) =>
    isUpgrade('premium', member.plan)
  );
}

/** The trial ends now: the billing period restarts today, at full price. */
function endTrial(state: BillingSimulation): BillingSimulation {
  const periodEnd = new Date(state.now);
  periodEnd.setUTCMonth(periodEnd.getUTCMonth() + 1);
  return {
    ...state,
    trialEnd: undefined,
    periodStart: state.now,
    periodEnd: periodEnd.toISOString(),
  };
}

/** What every seat costs for a full period, in cents: what ending a trial
 * charges. A solo subscriber has one seat, their plan. */
export function fullPeriodCents(state: BillingSimulation): number {
  const interval = state.interval ?? 'month';
  const seats: PlanTier[] = state.team?.map((member) => member.plan) ?? [
    state.tier,
  ];
  return seats.reduce(
    (total, plan) => total + planPriceAt(plan, interval) * 100,
    0
  );
}

function withOwnerSeat(
  team: LabTeamMember[] | undefined,
  update: (seat: LabTeamMember) => LabTeamMember
): LabTeamMember[] | undefined {
  return team?.map((member) =>
    member.role === 'owner' ? update(member) : member
  );
}

/** The part of the current period still to run, from 0 to 1. */
export function remainingFraction(state: BillingSimulation): number {
  const start = Date.parse(state.periodStart);
  const end = Date.parse(state.periodEnd);
  const now = Date.parse(state.now);
  return Math.min(1, Math.max(0, (end - now) / (end - start)));
}

/** What a plan costs for the rest of this period, in cents. Fixture math:
 * Stripe computes the real proration. */
export function restOfPeriodCents(
  state: BillingSimulation,
  plan: PaidPlanTier
): number {
  const price = planPriceAt(plan, state.interval ?? 'month');
  return Math.round(price * 100 * remainingFraction(state));
}

/**
 * The owner moves a member's seat, as Team settings does: a higher plan
 * applies now (the prorated difference is charged to the team's card), a
 * lower one waits for renewal, and the current plan cancels a scheduled
 * change. The owner's own seat is their Billing plan.
 */
export function moveSeat(
  state: BillingSimulation,
  userId: string,
  plan: PaidPlanTier
): BillingSimulation {
  const seat = state.team?.find((member) => member.userId === userId);
  if (!seat || state.tier === 'free' || state.role !== 'owner') return state;
  if (seat.role === 'owner') return changePlan(state, plan);
  const paying =
    isUpgrade(seat.plan, plan) && raiseEndsTrial(state, plan)
      ? endTrial(state)
      : state;
  return {
    ...paying,
    team: state.team?.map((member) => {
      if (member.userId !== userId) return member;
      if (plan === member.plan) return { ...member, scheduledPlan: undefined };
      if (isUpgrade(member.plan, plan))
        return { ...member, plan, scheduledPlan: undefined };
      return { ...member, scheduledPlan: plan };
    }),
  };
}

/** The owner removes someone; the team then bills one seat fewer. */
export function removeMember(
  state: BillingSimulation,
  userId: string
): BillingSimulation {
  if (state.role !== 'owner') return state;
  return {
    ...state,
    team: state.team?.filter(
      (member) => member.role === 'owner' || member.userId !== userId
    ),
  };
}

/**
 * The viewer accepts the invite. Their personal plan ends now (the unused
 * time is refunded); on a paid team the team pays for their seat at the plan
 * new members get, and on a free team they become free.
 */
export function joinInvitedTeam(state: BillingSimulation): BillingSimulation {
  const invite = state.invite;
  if (!invite || state.role !== 'solo') return state;
  const tier = invite.teamPays ? joiningSeatPlan(state.interval) : 'free';
  return {
    ...state,
    invite: undefined,
    role: 'member',
    tier,
    interval: tier === 'free' ? undefined : state.interval,
    scheduledPlan: undefined,
    usedCents: 0,
    blockedReason: undefined,
  };
}

export function renew(state: BillingSimulation): BillingSimulation {
  const nextEnd = new Date(state.periodEnd);
  nextEnd.setUTCMonth(nextEnd.getUTCMonth() + 1);
  const nextTier = state.scheduledPlan ?? state.tier;
  return {
    ...state,
    team: state.team?.map((member) => ({
      ...member,
      plan: member.scheduledPlan ?? member.plan,
      scheduledPlan: undefined,
    })),
    tier: nextTier,
    interval: nextTier === 'free' ? undefined : state.interval,
    scheduledPlan: undefined,
    // The trial runs one period; renewal starts paid billing.
    trialEnd: undefined,
    now: state.periodEnd,
    reloadSpentCents:
      state.periodEnd.slice(0, 7) === state.now.slice(0, 7)
        ? state.reloadSpentCents
        : 0,
    periodStart: state.periodEnd,
    periodEnd: nextEnd.toISOString(),
    usedCents: 0,
    creditsConsumedCents: 0,
    blockedReason: undefined,
  };
}

export function advanceDays(
  state: BillingSimulation,
  days: number
): BillingSimulation {
  const now = new Date(state.now);
  now.setUTCDate(now.getUTCDate() + days);
  let next = state;
  while (now.getTime() >= Date.parse(next.periodEnd)) next = renew(next);
  return {
    ...next,
    now: now.toISOString(),
    reloadSpentCents:
      now.toISOString().slice(0, 7) === next.now.slice(0, 7)
        ? next.reloadSpentCents
        : 0,
  };
}

export function setUsage(
  state: BillingSimulation,
  percentage: number
): BillingSimulation {
  const usedCents = Math.round(
    (includedCents(state) * Math.min(100, Math.max(0, percentage))) / 100
  );
  return {
    ...state,
    usedCents,
    blockedReason:
      usedCents >= includedCents(state) &&
      state.creditBalanceCents === 0 &&
      !state.overageEnabled &&
      !state.unlimited
        ? state.tier === 'free'
          ? 'free_allowance_exhausted'
          : 'allowance_exhausted'
        : undefined,
  };
}
