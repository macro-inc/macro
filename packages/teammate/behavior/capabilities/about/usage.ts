/**
 * What the agent costs and has done lately, worked out from what each part
 * knows: Macro's meter (every model call at API prices, by UTC day, from
 * `macro.me.agentUsage`), its own ledger of finished runs (`budget.ts`, by
 * its owner's days), its budget caps, whether it is paused for credits, and
 * its jobs. Like `picture.ts`, a part that can't be read now goes under
 * `unavailable` with why, never as a guess.
 */
import type { RunOutcome, Status } from '../jobs/digest.ts';
import {
  partTimeoutMs,
  type Settled,
  type Unavailable,
  within,
} from './picture.ts';

/** Macro's meter for the agent, in USD. */
export type MeteredSpend = {
  readonly todayUsd: number;
  readonly last7DaysUsd: number;
  readonly last30DaysUsd: number;
  /** The part of the last 30 days counted against the owner's AI allowance. */
  readonly countedLast30DaysUsd: number;
};

/** One finished run in the agent's ledger. */
export type RunLine = { readonly event: string; readonly costUsd: number };

/** One of the owner's days in the ledger. */
export type DayRuns = {
  /** `YYYY-MM-DD`, in the owner's time zone. */
  readonly day: string;
  readonly runs: readonly RunLine[];
};

/** One job, as far as usage needs it. */
export type JobLine = {
  readonly status: Status;
  /** How its latest run ended, and when. */
  readonly outcome: RunOutcome | undefined;
  readonly endedAt: string | undefined;
};

/** Where usage is read from. Each may throw or be slow. */
export type UsagePorts = {
  /** Macro's meter, asked now. */
  readonly metered: () => Promise<MeteredSpend>;
  /**
   * Macro's meter as last read, without waiting: undefined until a read has
   * answered. A read older than its time to live starts a new one behind.
   */
  readonly meteredGlance: () => MeteredSpend | undefined;
  /** The ledger's owner days, today first, `days` of them. */
  readonly runs: (days: number) => Promise<readonly DayRuns[]>;
  readonly jobs: () => Promise<readonly JobLine[]>;
  /** Whether the owner was told AI credits ran out, and that hasn't lifted. */
  readonly pausedForCredits: () => Promise<boolean>;
};

/** What is known without asking anything. */
export type UsageFacts = {
  readonly budget: { readonly perRunUsd: number; readonly perDayUsd: number };
  /** The start of each period, in the owner's days: today, 7 and 30 days. */
  readonly since: Periods<Temporal.Instant>;
};

/** One value for each period usage is told in. */
export type Periods<Value> = {
  readonly today: Value;
  readonly last7Days: Value;
  readonly last30Days: Value;
};

/** Runs of one kind of wake. */
export type KindTally = { readonly wakes: number; readonly spentUsd: number };

/** Finished runs in a period, and what they spent, in total and by kind of wake. */
export type RunTally = KindTally & {
  readonly byKind: Readonly<Record<string, KindTally>>;
};

/** How the jobs whose latest run ended in a period ended. */
export type JobEnds = {
  readonly done: number;
  readonly failed: number;
  readonly cancelled: number;
};

/** Jobs still the agent's: waiting, running, blocked on a person, or paused for credits. */
export type OpenJobs = {
  readonly queued: number;
  readonly running: number;
  readonly blocked: number;
  readonly paused: number;
};

/** What `myUsage` returns. */
export type MyUsage = {
  /** Macro's meter: every model call at API prices, by UTC day. What your owner is charged from. */
  readonly metered?: MeteredSpend;
  /** Your own ledger of finished runs (wakes), by your owner's days: what your budget holds you to. */
  readonly runs?: Periods<RunTally>;
  readonly budget: {
    readonly perRunUsd: number;
    readonly perDayUsd: number;
    /** What today's cap leaves, by your ledger. */
    readonly leftTodayUsd?: number;
  };
  readonly credits?: { readonly pausedForCredits: boolean };
  readonly jobs?: {
    readonly open: OpenJobs;
    /** By when their latest run ended. */
    readonly ended: Periods<JobEnds>;
  };
  readonly unavailable: readonly Unavailable[];
};

/** How many of the owner's days the ledger is read for. */
export const ledgerDays = 30;

const cents = (usd: number): number => Math.round(usd * 100) / 100;

const tally = (days: readonly DayRuns[]): RunTally => {
  const byKind = new Map<string, KindTally>();
  for (const { event, costUsd } of days.flatMap(({ runs }) => runs)) {
    const kind = byKind.get(event) ?? { wakes: 0, spentUsd: 0 };
    byKind.set(event, {
      wakes: kind.wakes + 1,
      spentUsd: kind.spentUsd + costUsd,
    });
  }
  const kinds = [...byKind];
  return {
    wakes: kinds.reduce((sum, [, kind]) => sum + kind.wakes, 0),
    spentUsd: cents(kinds.reduce((sum, [, kind]) => sum + kind.spentUsd, 0)),
    byKind: Object.fromEntries(
      kinds.map(([event, kind]) => [
        event,
        { wakes: kind.wakes, spentUsd: cents(kind.spentUsd) },
      ])
    ),
  };
};

const ends = (jobs: readonly JobLine[], since: Temporal.Instant): JobEnds => {
  const ended = jobs.filter(
    ({ endedAt }) =>
      endedAt !== undefined &&
      Temporal.Instant.compare(Temporal.Instant.from(endedAt), since) >= 0
  );
  const count = (outcome: RunOutcome): number =>
    ended.filter((job) => job.outcome === outcome).length;
  return {
    done: count('done'),
    failed: count('failed') + count('timed_out'),
    cancelled: count('cancelled'),
  };
};

const open = (jobs: readonly JobLine[]): OpenJobs => {
  const count = (status: Status): number =>
    jobs.filter((job) => job.status === status).length;
  return {
    queued: count('queued'),
    running: count('running'),
    blocked: count('blocked'),
    paused: count('paused'),
  };
};

/** Reads every part at once and puts the usage together. */
export const usage = async (
  ports: UsagePorts,
  facts: UsageFacts,
  timeoutMs: number = partTimeoutMs
): Promise<MyUsage> => {
  const [metered, runs, jobs, paused] = await Promise.all([
    within(ports.metered, timeoutMs),
    within(() => ports.runs(ledgerDays), timeoutMs),
    within(ports.jobs, timeoutMs),
    within(ports.pausedForCredits, timeoutMs),
  ]);
  const unavailable: Unavailable[] = [];
  const take = <Value>(
    part: string,
    settled: Settled<Value>
  ): Value | undefined => {
    if (settled.kind === 'ok') return settled.value;
    unavailable.push({ part, why: settled.why });
    return undefined;
  };
  const meter = take("Macro's meter", metered);
  const days = take('your ledger', runs);
  const jobLines = take('jobs', jobs);
  const pausedForCredits = take('credits', paused);

  const tallies =
    days === undefined
      ? undefined
      : {
          today: tally(days.slice(0, 1)),
          last7Days: tally(days.slice(0, 7)),
          last30Days: tally(days.slice(0, 30)),
        };
  return {
    ...(meter === undefined
      ? {}
      : {
          metered: {
            todayUsd: cents(meter.todayUsd),
            last7DaysUsd: cents(meter.last7DaysUsd),
            last30DaysUsd: cents(meter.last30DaysUsd),
            countedLast30DaysUsd: cents(meter.countedLast30DaysUsd),
          },
        }),
    ...(tallies === undefined ? {} : { runs: tallies }),
    budget: {
      perRunUsd: facts.budget.perRunUsd,
      perDayUsd: facts.budget.perDayUsd,
      ...(tallies === undefined
        ? {}
        : {
            leftTodayUsd: cents(
              Math.max(0, facts.budget.perDayUsd - tallies.today.spentUsd)
            ),
          }),
    },
    ...(pausedForCredits === undefined
      ? {}
      : { credits: { pausedForCredits } }),
    ...(jobLines === undefined
      ? {}
      : {
          jobs: {
            open: open(jobLines),
            ended: {
              today: ends(jobLines, facts.since.today),
              last7Days: ends(jobLines, facts.since.last7Days),
              last30Days: ends(jobLines, facts.since.last30Days),
            },
          },
        }),
    unavailable,
  };
};

/** The start of each period: the owner's today, and the owner's day 6 and 29 days before it. */
export const periodStarts = (
  now: Temporal.Instant,
  timeZone: string
): Periods<Temporal.Instant> => {
  const today = now.toZonedDateTimeISO(timeZone).toPlainDate();
  const start = (daysBefore: number): Temporal.Instant =>
    today
      .subtract({ days: daysBefore })
      .toZonedDateTime({ timeZone })
      .toInstant();
  return { today: start(0), last7Days: start(6), last30Days: start(29) };
};

/**
 * Macro's meter read through a cache: `fresh` asks now and keeps the
 * answer; `glance` gives the kept answer at once, starting one read behind
 * when it is older than `ttlMs` (or there is none), so a wake never waits on
 * the network for it.
 */
export const meteredCache = ({
  read,
  now,
  ttlMs,
}: {
  readonly read: () => Promise<MeteredSpend>;
  /** Milliseconds, as `Date.now`. */
  readonly now: () => number;
  readonly ttlMs: number;
}): Pick<UsagePorts, 'metered' | 'meteredGlance'> => {
  let kept: { readonly value: MeteredSpend; readonly at: number } | undefined;
  let reading: Promise<MeteredSpend> | undefined;
  const settle = async (
    pending: Promise<MeteredSpend>
  ): Promise<MeteredSpend> => {
    try {
      const value = await pending;
      kept = { value, at: now() };
      return value;
    } finally {
      reading = undefined;
    }
  };
  // One read at a time; `read` is called inside an async function, so even a
  // synchronous throw settles after `reading` is set.
  const fresh = (): Promise<MeteredSpend> => {
    reading ??= settle((async () => read())());
    return reading;
  };
  const refresh = async (): Promise<void> => {
    try {
      await fresh();
    } catch {
      // A failure leaves the last answer; the next glance tries again.
    }
  };
  return {
    metered: fresh,
    meteredGlance: () => {
      if (kept === undefined || now() - kept.at > ttlMs) {
        // Behind the wake, never waited on.
        void refresh();
      }
      return kept?.value;
    },
  };
};

/** Cents from Macro's meter as USD. */
export const meteredOf = (costs: {
  readonly today: { readonly modelCostCents: number };
  readonly last7Days: { readonly modelCostCents: number };
  readonly last30Days: {
    readonly modelCostCents: number;
    readonly countedCostCents: number;
  };
}): MeteredSpend => ({
  todayUsd: costs.today.modelCostCents / 100,
  last7DaysUsd: costs.last7Days.modelCostCents / 100,
  last30DaysUsd: costs.last30Days.modelCostCents / 100,
  countedLast30DaysUsd: costs.last30Days.countedCostCents / 100,
});
