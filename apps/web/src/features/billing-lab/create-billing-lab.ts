import { fireAndForget } from '@core/util/fireAndForget';
import { plural } from '@core/util/string';
import type { BillingInterval } from '@service-auth/generated/schemas/billingInterval';
import type { TeamMember } from '@service-auth/generated/schemas/teamMember';
import type { TeamRole } from '@service-auth/generated/schemas/teamRole';
import { createSignal } from 'solid-js';
import { isUpgrade, type PaidPlanTier, PLAN_BY_TIER } from '../paywall/plans';
import type { BillingContext } from '../settings/context/billing-context';
import { describeSeatPlans } from '../settings/core/billing-state';
import { sortTeamMembers } from '../settings/primitives/team-roster';
import type { TeamRosterSeats } from '../settings/TeamMembers';
import type { UsageContext } from '../usage/context/usage-context';
import {
  formatCreditBalance,
  type UsageBreakdownPeriod,
} from '../usage/core/usage';
import { toUsageSummary } from '../usage/queries/usage-summary';
import {
  advanceDays,
  type BillingSimulation,
  changePlan,
  createScenario,
  fullPeriodCents,
  includedCents,
  joinInvitedTeam,
  moveSeat,
  raiseEndsTrial,
  removeMember,
  renew,
  restOfPeriodCents,
  type ScenarioId,
  setUsage,
} from './core/billing-simulation';
import {
  fixtureSnapshot,
  fixtureUsageBreakdown,
} from './queries/fixture-snapshot';
import {
  fixtureScheduledSeatPlans,
  fixtureTeamMembers,
  labTeamRole,
} from './queries/fixture-team';

/** Names for the sources `fixtureUsageBreakdown` lists. */
const LAB_SOURCE_NAMES: Record<string, string> = {
  'lab-routine-1': 'Morning inbox digest',
  'lab-routine-2': 'Weekly project report',
  'lab-session-1': 'Quarterly planning chat',
};

export type LabSurface = 'billing' | 'usage' | 'team' | 'invite';
export type LabPayment =
  | { kind: 'credits'; amountCents: number }
  | {
      kind: 'subscription';
      tier: PaidPlanTier;
      interval: BillingInterval;
      /** One per billable member when a team owner upgrades. */
      seats: number;
    }
  | { kind: 'methods' };

function defaultSurface(scenario: ScenarioId): LabSurface {
  if (scenario === 'team-owner-seats' || scenario === 'team-owner-trial')
    return 'team';
  if (scenario === 'join-team-with-pro') return 'invite';
  if (scenario.startsWith('team-') || scenario === 'spending-limit')
    return 'usage';
  return 'billing';
}

/** What ending the trial charged, after the move that ended it. */
const trialEndedMessage = (state: BillingSimulation) => {
  const seats = state.team?.length ?? 1;
  return `The Pro trial ended: the billing period restarts today (${dateLabel(state.now)}) and ${formatCreditBalance(fullPeriodCents(state))} is charged now for ${seats} ${plural('seat', seats)} at full price`;
};

/** A member's address, the name the lab's notices use for them. */
const memberLabel = (userId: string) => userId.replace(/^macro\|/, '');

const dateLabel = (value: string) =>
  new Date(value).toLocaleDateString('en-US', {
    month: 'short',
    day: 'numeric',
  });

export function createBillingLab(initial: ScenarioId) {
  const [state, setState] = createSignal(createScenario(initial));
  const [surface, setSurface] = createSignal<LabSurface>(
    defaultSurface(initial)
  );
  const [pending, setPending] = createSignal(false);
  const [failNext, setFailNext] = createSignal(false);
  const [notice, setNotice] = createSignal('');
  const [limitOpen, setLimitOpen] = createSignal(false);
  const [cycleDialogPlan, setCycleDialogPlan] =
    createSignal<PaidPlanTier | null>(null);
  const [payment, setPayment] = createSignal<LabPayment>();
  const [events, setEvents] = createSignal<
    { id: number; at: string; label: string }[]
  >([]);
  let generation = 0;
  let nextEvent = 0;
  const record = (label: string) => {
    setNotice(label);
    setEvents((previous) =>
      [{ id: ++nextEvent, at: state().now, label }, ...previous].slice(0, 12)
    );
  };
  const update = (
    apply: (state: BillingSimulation) => BillingSimulation,
    label: string
  ) => {
    setState(apply);
    record(label);
  };
  const selectScenario = (scenario: ScenarioId) => {
    generation++;
    setState(createScenario(scenario));
    setSurface(defaultSurface(scenario));
    setPending(false);
    setFailNext(false);
    setLimitOpen(false);
    setCycleDialogPlan(null);
    setPayment(undefined);
    setEvents([]);
    setNotice('');
  };
  const perform = async (label: string, action: () => void) => {
    const current = generation;
    setPending(true);
    try {
      await new Promise<void>((resolve) => setTimeout(resolve, 300));
      if (generation !== current) return;
      if (failNext()) {
        setFailNext(false);
        record(`${label} failed — simulated request error`);
        throw new Error('Simulated billing request failure');
      }
      action();
    } finally {
      if (generation === current) setPending(false);
    }
  };
  const openPayment = (value: LabPayment) => {
    setPayment(value);
    record('Opened simulated payment flow');
  };
  const startBillingPayment = async (value: LabPayment) => {
    try {
      await perform('Payment flow', () => openPayment(value));
    } catch {
      // Billing's simulated failure is visible in the lab notice.
    }
  };
  const planChangeMessage = (
    previous: BillingSimulation,
    next: BillingSimulation,
    tier: PaidPlanTier
  ) => {
    const name = PLAN_BY_TIER[tier].name;
    if (next.scheduledPlan)
      return `${name} scheduled for renewal; ${PLAN_BY_TIER[previous.tier].name} stays active`;
    if (previous.tier === tier)
      return 'Scheduled change canceled; active plan and usage preserved';
    if (previous.trialEnd && !next.trialEnd)
      return `${name} active. ${trialEndedMessage(next)}`;
    return `${name} active; included usage reset`;
  };
  const billing: BillingContext = {
    tier: () => state().tier,
    interval: () => state().interval,
    renewalDate: () => state().periodEnd,
    scheduledChange: () => {
      const plan = state().scheduledPlan;
      return plan ? { plan, effectiveAt: state().periodEnd } : undefined;
    },
    hasPaid: () => state().tier !== 'free',
    trialing: () => state().trialEnd !== undefined,
    trialEligible: () => state().tier === 'free',
    aiUsageBilling: () => state().status !== 'before-launch',
    teamRole: () =>
      state().role === 'solo'
        ? undefined
        : state().role === 'owner'
          ? 'owner'
          : 'member',
    teamSeatDescription: () => {
      const { role, team } = state();
      if (role !== 'owner' || !team) return undefined;
      const plans = team.map((member) => member.plan);
      return `${plans.length} ${plural('user', plans.length)} • ${describeSeatPlans(plans)}`;
    },
    // A free team's member pays for nothing; only a paid team bills a seat.
    billedThroughTeam: () =>
      state().role === 'member' && state().tier !== 'free',
    isOwnerOrSolo: () => state().role !== 'member',
    canManageSubscription: () => state().role !== 'member',
    canChangePlan: () => state().role !== 'member',
    changingPlan: pending,
    checkout: (tier, interval) =>
      startBillingPayment({
        kind: 'subscription',
        tier,
        interval,
        seats: state().role === 'owner' ? (state().team?.length ?? 1) : 1,
      }),
    manage: () => startBillingPayment({ kind: 'methods' }),
    openTeamSettings: () => {
      if (state().team) {
        setSurface('team');
        record('Opened Team settings');
        return;
      }
      record('Team settings navigation requested (simulated)');
    },
    changePlan: async (tier) => {
      try {
        await perform('Plan change', () => {
          const previous = state();
          const next = changePlan(previous, tier);
          setState(next);
          record(planChangeMessage(previous, next, tier));
        });
      } catch {
        // The lab notice exposes the simulated failure; no remote mutation runs.
      }
    },
  };
  const manageable = () =>
    state().role !== 'member' && state().tier !== 'free' && !state().unlimited;
  const [breakdownPeriod, setBreakdownPeriod] =
    createSignal<UsageBreakdownPeriod>('current');
  const usage: UsageContext = {
    available: () => state().status !== 'before-launch',
    summary: () =>
      state().status === 'loading' || state().status === 'error'
        ? undefined
        : toUsageSummary(fixtureSnapshot(state())),
    loading: () => state().status === 'loading',
    failed: () => state().status === 'error',
    refresh: () =>
      update(
        (value) => ({ ...value, status: 'ready' }),
        'Usage summary loaded'
      ),
    breakdown: {
      shown: () => true,
      period: breakdownPeriod,
      setPeriod: setBreakdownPeriod,
      data: () =>
        state().status === 'loading' || state().status === 'error'
          ? undefined
          : fixtureUsageBreakdown(state()),
      failed: () => state().status === 'error',
      refresh: () =>
        update(
          (value) => ({ ...value, status: 'ready' }),
          'Usage breakdown loaded'
        ),
      sourceName: (source) => () =>
        LAB_SOURCE_NAMES[source.id] ?? 'Unnamed source',
    },
    creditPurchase: {
      pending,
      supportedAmounts: () => [2_500, 5_000, 10_000],
      // Team members buy on the owner's card too, within the team limit.
      buy: async (amountCents) => {
        if (state().tier === 'free' || state().unlimited)
          throw new Error('Credit purchase unavailable');
        await perform('Credit purchase', () =>
          openPayment({ kind: 'credits', amountCents })
        );
        return { status: 'paid', amountCents };
      },
      // The lab has no Stripe; checkout opens its simulated payment flow.
      checkout: async (amountCents) => {
        if (!manageable()) throw new Error('Credit checkout unavailable');
        await perform('Credit checkout', () =>
          openPayment({ kind: 'credits', amountCents })
        );
        return '#billing-lab-checkout';
      },
    },
    autoReload: {
      settings: () => state().autoReload,
      budget: () => usage.summary()?.autoReload.budget,
      available: manageable,
      pending,
      suspended: () => state().reloadSuspended,
      preview: () => false,
      save: async (settings) => {
        if (!manageable()) throw new Error('Auto-Reload unavailable');
        await perform('Automatic reload update', () =>
          update(
            (value) => ({
              ...value,
              autoReload: settings,
              overageEnabled: settings.enabled,
              reloadSuspended: false,
              overageSuspended: false,
            }),
            'Automatic reload settings saved'
          )
        );
      },
    },
    paymentMethods: {
      pending,
      open: async () => {
        if (!manageable()) throw new Error('Payment methods unavailable');
        await perform('Payment methods', () =>
          openPayment({ kind: 'methods' })
        );
        return 'billing-lab:payment-methods';
      },
    },
    existingUsageBilling: {
      pending,
      turnOff: async () =>
        await perform('Usage billing update', () =>
          update(
            (value) => ({
              ...value,
              overageEnabled: false,
              overageSuspended: false,
              autoReload: { ...value.autoReload, enabled: false },
            }),
            'Usage billing turned off'
          )
        ),
    },
    // Payment completion is explicit in the lab; never navigate to a hosted URL.
    navigateToPayment: () => {},
    openPlans: () => setSurface('billing'),
  };

  // The owner's Team settings over the fixture roster: what the live page
  // reads from the team query, and its seat, role and removal mutations.
  const seatMoveMessage = (userId: string, plan: PaidPlanTier) => {
    const before = state();
    const seat = before.team?.find((member) => member.userId === userId);
    if (!seat) return '';
    const name = memberLabel(userId);
    const to = PLAN_BY_TIER[plan].name;
    if (plan === seat.plan)
      return `${name} keeps ${to}; the scheduled change is canceled`;
    if (isUpgrade(seat.plan, plan) && raiseEndsTrial(before, plan))
      return `${name}: ${PLAN_BY_TIER[seat.plan].name} → ${to} now. ${trialEndedMessage(moveSeat(before, userId, plan))}`;
    if (isUpgrade(seat.plan, plan)) {
      const charge =
        restOfPeriodCents(before, plan) - restOfPeriodCents(before, seat.plan);
      return `${name}: ${PLAN_BY_TIER[seat.plan].name} → ${to} now. ${formatCreditBalance(charge)} prorated for the rest of this period, charged to the team's card`;
    }
    return `${name} moves to ${to} at renewal (${dateLabel(before.periodEnd)}); ${PLAN_BY_TIER[seat.plan].name} stays until then`;
  };
  const moveMemberSeat = async (userId: string, plan: PaidPlanTier) => {
    const message = seatMoveMessage(userId, plan);
    try {
      await perform('Seat change', () =>
        update((value) => moveSeat(value, userId, plan), message)
      );
    } catch {
      // The lab notice shows the simulated failure, as the live toast would.
    }
  };
  const team = {
    members: (): TeamMember[] => sortTeamMembers(fixtureTeamMembers(state())),
    /** Seat plans exist once the team pays. */
    seats: (): TeamRosterSeats | undefined => {
      if (state().tier === 'free') return undefined;
      return {
        annual: state().interval === 'year',
        scheduled: fixtureScheduledSeatPlans(state()),
        pending: pending(),
        renewalDate: state().periodEnd,
        trialing: state().trialEnd !== undefined,
        seatPlans: (state().team ?? []).map((member) => member.plan),
        onChange: (member, plan) =>
          fireAndForget(moveMemberSeat(member.user_id, plan), 'billing-lab'),
      };
    },
    changeRole: (member: TeamMember, role: TeamRole) => {
      const next = labTeamRole(role);
      if (!next) return;
      update(
        (value) => ({
          ...value,
          team: value.team?.map((seat) =>
            seat.userId === member.user_id ? { ...seat, role: next } : seat
          ),
        }),
        `${memberLabel(member.user_id)} is now ${next === 'admin' ? 'an admin' : 'a member'}`
      );
    },
    remove: async (member: TeamMember) => {
      const before = state();
      const seat = before.team?.find((item) => item.userId === member.user_id);
      const name = memberLabel(member.user_id);
      await perform('Member removal', () =>
        update(
          (value) => removeMember(value, member.user_id),
          seat && before.tier !== 'free'
            ? `Removed ${name}. ${formatCreditBalance(restOfPeriodCents(before, seat.plan))} of unused ${PLAN_BY_TIER[seat.plan].name} time is credited to the team's balance for the next invoice`
            : `Removed ${name} from the team`
        )
      );
    },
  };

  const joinInvite = async () => {
    try {
      await perform('Join team', () => {
        const before = state();
        const invite = before.invite;
        if (!invite || before.tier === 'free') return;
        const plan = PLAN_BY_TIER[before.tier].name;
        const refund = formatCreditBalance(
          restOfPeriodCents(before, before.tier)
        );
        const next = joinInvitedTeam(before);
        setState(next);
        record(
          invite.teamPays
            ? `Joined ${invite.teamName}. Your ${plan} plan ended and ${refund} of unused time was refunded to your card; ${invite.teamName} now pays for your ${PLAN_BY_TIER[next.tier].name} seat`
            : `Joined ${invite.teamName}. Your ${plan} plan ended and ${refund} of unused time was refunded to your card; you're on the team's free plan`
        );
        setSurface('billing');
      });
    } catch {
      // The lab notice shows the simulated failure.
    }
  };

  return {
    state,
    surface,
    setSurface,
    pending,
    failNext,
    setFailNext,
    notice,
    events,
    limitOpen,
    setLimitOpen,
    cycleDialogPlan,
    setCycleDialogPlan,
    payment,
    setPayment,
    billing,
    usage,
    team,
    joinInvite,
    setInviteTeamPays: (teamPays: boolean) =>
      setState((value) =>
        value.invite
          ? { ...value, invite: { ...value.invite, teamPays } }
          : value
      ),
    selectScenario,
    setUsage: (percentage: number) =>
      setState((value) => setUsage(value, percentage)),
    setCredits: (cents: number) =>
      setState((value) => ({
        ...value,
        creditBalanceCents: cents,
        blockedReason: cents > 0 ? undefined : value.blockedReason,
      })),
    advance: (days: number) =>
      update(
        (value) => advanceDays(value, days),
        `Advanced ${days} day${days === 1 ? '' : 's'}`
      ),
    renew: () => update(renew, 'Billing cycle renewed; included usage reset'),
    cancelChange: () =>
      update(
        (value) => ({ ...value, scheduledPlan: undefined }),
        'Scheduled change canceled; active plan and usage preserved'
      ),
    exhaust: () =>
      update((value) => setUsage(value, 100), 'Included usage exhausted'),
    completePayment: async () => {
      const selected = payment();
      if (!selected) return;
      await perform('Payment', () => {
        if (selected.kind === 'credits')
          update(
            (value) => ({
              ...value,
              creditBalanceCents:
                value.creditBalanceCents + selected.amountCents,
              blockedReason: undefined,
            }),
            state().role === 'owner'
              ? 'Credits added to the shared team balance'
              : 'Credits added to the simulated account'
          );
        if (selected.kind === 'subscription')
          update(
            (value) => changePlan(value, selected.tier, selected.interval),
            selected.seats > 1
              ? `Team upgraded: ${selected.seats} ${PLAN_BY_TIER[selected.tier].name} seats, one per member`
              : 'Simulated subscription activated'
          );
        if (selected.kind === 'methods')
          update(
            (value) => ({
              ...value,
              reloadSuspended: false,
              overageSuspended: false,
              blockedReason: undefined,
            }),
            'Simulated payment method updated'
          );
        setPayment(undefined);
      });
    },
    percentage: () =>
      Math.round((state().usedCents / includedCents(state())) * 100),
  };
}

export type BillingLab = ReturnType<typeof createBillingLab>;
