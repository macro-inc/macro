/**
 * What the agent may spend: a cap on each run, and a cap on each of its
 * owner's days. Every finished run's cost goes in a ledger on disk, so a
 * restart forgets nothing, and once a day's spend reaches the cap no wake
 * starts until the owner's next day. The owner is told once that day.
 *
 * The daily cap is checked before a wake, against runs that have finished, so
 * a day can end over its cap by at most what the runs in flight spend, each
 * held to the per-run cap. A run that times out reports no cost and is not in
 * the ledger.
 *
 * A wake can also end because its payer is out of AI credits: the brain
 * gateway refuses its model calls (`out_of_ai_credits`, `billing.ts`). That
 * is a pause too: the owner hears it in their DM once a day, and a person
 * whose message woke the agent hears the paused line (`paused.ts`).
 */
import type { Agent, Woke } from '@macro-inc/muppet/core/agent';
import { type Clock, isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, jsonLine, parseLines } from '../context/disk.ts';
import { outOfCredits } from './billing.ts';
import type { Trace } from './trace.ts';

export type Caps = {
  /** No run spends more than this, whatever its profile allows. */
  readonly perRunUsd: number;
  /** Once the owner's day has spent this, nothing wakes until the next day. */
  readonly perDayUsd: number;
};

/** The caps when `agent.json` doesn't set them. */
export const defaultCaps: Caps = { perRunUsd: 5, perDayUsd: 50 };

/** The caps `agent.json` sets, or the defaults. */
export const capsOf = (settings: {
  readonly budgetUsdPerRun?: number | undefined;
  readonly budgetUsdPerDay?: number | undefined;
}): Caps => ({
  perRunUsd: settings.budgetUsdPerRun ?? defaultCaps.perRunUsd,
  perDayUsd: settings.budgetUsdPerDay ?? defaultCaps.perDayUsd,
});

/** A profile whose runs never spend more than `perRunUsd`. */
export const capped =
  <Event, Limits extends { readonly budgetUsd: number }>(
    profile: (event: Event) => Limits,
    perRunUsd: number
  ) =>
  (event: Event): Limits => {
    const limits = profile(event);
    return { ...limits, budgetUsd: Math.min(limits.budgetUsd, perRunUsd) };
  };

/** One finished run in the ledger. */
export const Spend = z.object({
  at: z.string(),
  event: z.string(),
  costUsd: z.number().nonnegative(),
  sessionId: z.string().optional(),
});
export type Spend = z.infer<typeof Spend>;

export type Ledger = {
  readonly add: (day: Temporal.PlainDate, spend: Spend) => Promise<void>;
  /** What the runs of that day spent, in USD. */
  readonly spent: (day: Temporal.PlainDate) => Promise<number>;
  /** That day's finished runs, oldest first. */
  readonly spends: (day: Temporal.PlainDate) => Promise<readonly Spend[]>;
  /** The last day the owner was told its cap was reached, so a restart doesn't tell them again. */
  readonly told: {
    readonly read: () => Promise<string | undefined>;
    readonly write: (day: Temporal.PlainDate) => Promise<void>;
  };
};

const toldFile = 'told';
const dayFile = (day: Temporal.PlainDate): string => `${day.toString()}.jsonl`;

/** The ledger as files in `directory`: one JSON Lines file per day, appended to and never rewritten. */
export const fileLedger = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'append'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): Ledger => {
  const spends = async (day: Temporal.PlainDate): Promise<readonly Spend[]> =>
    parseLines(Spend, await disk.read(join(directory, dayFile(day))));
  return {
    add: (day, spend) =>
      disk.append(join(directory, dayFile(day)), jsonLine(spend)),
    spent: async (day) =>
      (await spends(day)).reduce((sum, { costUsd }) => sum + costUsd, 0),
    spends,
    told: {
      read: async () =>
        (await disk.read(join(directory, toldFile)))?.trim() || undefined,
      write: (day) =>
        disk.write(join(directory, toldFile), `${day.toString()}\n`),
    },
  };
};

/** The directory, in the run bucket, the ledger and every `told` file are kept in. */
export const budgetOwner = 'budget';

/** The agent's one ledger, in its run bucket: what the budget holds wakes to, and what others read. */
export const agentLedger = ({
  disk,
  join,
  state,
}: {
  readonly disk: Disk;
  readonly join: (...parts: readonly string[]) => string;
  readonly state: { readonly run: (owner: string) => string };
}): Ledger => fileLedger({ disk, join, directory: state.run(budgetOwner) });

/** The owner's calendar day at `now`. */
export const dayAt = (
  now: Temporal.Instant,
  timeZone: string
): Temporal.PlainDate => now.toZonedDateTimeISO(timeZone).toPlainDate();

/** What a wake's `record` reports when it ends; anything else it records is not a spend. */
const Finished = z.object({
  event: z.string(),
  session_id: z.string().optional(),
  cost_usd: z.number().nonnegative(),
});
export type Finished = z.infer<typeof Finished>;

/** A `record` for the agent: each finished run with a cost becomes a line in the ledger. */
export const recordSpend =
  ({
    ledger,
    clock,
    timeZone,
  }: {
    readonly ledger: Pick<Ledger, 'add'>;
    readonly clock: Pick<Clock, 'now'>;
    readonly timeZone: string;
  }) =>
  async (entry: object): Promise<void> => {
    const finished = Finished.safeParse(entry);
    if (!finished.success) return;
    const now = clock.now();
    const { event, session_id: sessionId, cost_usd: costUsd } = finished.data;
    await ledger.add(dayAt(now, timeZone), {
      at: isoText(now),
      event,
      costUsd,
      ...(sessionId === undefined ? {} : { sessionId }),
    });
  };

/**
 * What the owner's day has left under its daily cap, in USD, never below
 * 0: for a run that checks its worst case before it starts.
 */
export const dailyRoom =
  ({
    ledger,
    caps,
    clock,
    timeZone,
  }: {
    readonly ledger: Pick<Ledger, 'spent'>;
    readonly caps: Pick<Caps, 'perDayUsd'>;
    readonly clock: Pick<Clock, 'now'>;
    readonly timeZone: string;
  }) =>
  async (): Promise<number> =>
    Math.max(
      0,
      caps.perDayUsd - (await ledger.spent(dayAt(clock.now(), timeZone)))
    );

/** How a refused wake's error starts: the first of the day, which is the one to tell the owner, and the rest. */
const noticePrefix = 'budget: ';
const repeatPrefix = 'budget (already told): ';

const dollars = (usd: number): string => `$${usd.toFixed(2)}`;

/** Whether a wake's error is the budget refusing it: the wake never ran. */
export const budgetRefused = (error: string): boolean =>
  error.startsWith(noticePrefix) || error.startsWith(repeatPrefix);

/** The line for the owner when a wake was refused for the first time today, or undefined for any other failure. */
export const budgetNotice = (error: string): string | undefined =>
  error.startsWith(noticePrefix) ? error.slice(noticePrefix.length) : undefined;

/** How the agent tells its owner it is paused. */
export type OwnerLine = {
  /** Say something in the owner's DM, waiting a bounded time; never throws. */
  readonly tell: (text: string) => Promise<Sending>;
  /** Where a failure to send a line is logged. */
  readonly log: (entry: object) => Promise<void>;
  /** Spans: each pause records whether the owner was told, never the line. */
  readonly trace: Trace;
};

/** How sending a line went: sent, failed, or out of time (the context bounds the wait). */
export type Sending =
  | { readonly outcome: 'sent' }
  | { readonly outcome: 'failed'; readonly error: string }
  | { readonly outcome: 'timed_out' };

/**
 * When the owner was last told the payer is out of AI credits: an instant,
 * so credits coming back (`usage.restored`) can tell a pause before it from
 * one after it.
 */
export type CreditsTold = {
  readonly read: () => Promise<Temporal.Instant | undefined>;
  readonly write: (at: Temporal.Instant) => Promise<void>;
  /** Credits are back: the next time they run out is news the same day. */
  readonly clear: () => Promise<void>;
};

const creditsToldFile = 'told-credits';

/** `CreditsTold` as a file in `directory` (the budget's `run` bucket), beside the daily cap's `told`. */
export const fileCreditsTold = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'remove'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): CreditsTold => ({
  read: async () => {
    const text = (await disk.read(join(directory, creditsToldFile)))?.trim();
    const parsed = z.iso.datetime({ offset: true }).safeParse(text);
    return parsed.success ? Temporal.Instant.from(parsed.data) : undefined;
  },
  write: (at) =>
    disk.write(join(directory, creditsToldFile), `${at.toString()}\n`),
  clear: () => disk.remove(join(directory, creditsToldFile)),
});

/** The owner's line, once a day, when the payer is out of AI credits: the Billing tab's own words. */
export const outOfCreditsLine =
  "I'm out of AI credits, so I've stopped. Add credits or turn on automatic reload in Settings, under Usage.";

/**
 * How a wake that ended out of AI credits fails: this prefix, then the
 * provider's error as the wake gave it, so logs and spans keep what the
 * gateway said. Not a budget refusal: the wake ran.
 */
const creditsPrefix = 'out of AI credits: ';

/** Whether a wake's error is `budgeted` ending it for being out of AI credits (not the daily cap). */
export const creditsRefused = (error: string): boolean =>
  error.startsWith(creditsPrefix);

/**
 * The agent, held to the daily cap. A wake on a day that has spent the cap
 * isn't started: it fails, so the runtime fires `hooks.failed`, and only the
 * first such failure of the day carries a `budgetNotice`. A wake that ends
 * with its payer out of AI credits fails with `creditsRefused`'s prefix,
 * and the owner hears it once a day.
 */
export const budgeted = ({
  agent,
  ledger,
  caps,
  clock,
  timeZone,
  credits,
  owner,
}: {
  readonly agent: Agent;
  readonly ledger: Ledger;
  readonly caps: Pick<Caps, 'perDayUsd'>;
  readonly clock: Pick<Clock, 'now'>;
  readonly timeZone: string;
  readonly credits: CreditsTold;
  readonly owner: OwnerLine;
}): Agent => {
  // One check at a time, so two wakes refused together don't both tell the owner.
  let checking: Promise<unknown> = Promise.resolve();
  const refusal = async (): Promise<Woke | undefined> => {
    const day = dayAt(clock.now(), timeZone);
    const spent = await ledger.spent(day);
    if (spent < caps.perDayUsd) return undefined;
    const why = `I've spent ${dollars(spent)} today, which reaches my daily cap of ${dollars(caps.perDayUsd)} (budgetUsdPerDay in agent.json), so I won't wake again until midnight (${timeZone}).`;
    if ((await ledger.told.read()) === day.toString())
      return { kind: 'failed', error: `${repeatPrefix}${why}` };
    await ledger.told.write(day);
    return { kind: 'failed', error: `${noticePrefix}${why}` };
  };
  /** A wake that ended out of AI credits: the owner told once a day. */
  const outOfCreditsPause = (error: string): Promise<Woke> =>
    owner.trace('agent.credits.out', async (span) => {
      const now = clock.now();
      const told = await credits.read();
      if (
        told !== undefined &&
        dayAt(told, timeZone).equals(dayAt(now, timeZone))
      )
        span.set('agent.credits.told', 'already');
      else {
        const sent = await owner.tell(outOfCreditsLine);
        span.set('agent.credits.told', sent.outcome);
        // A line that timed out may still arrive: kept as told, so it is
        // never said twice. One that failed is tried on the next such wake.
        if (sent.outcome !== 'failed') await credits.write(now);
        if (sent.outcome !== 'sent')
          await owner.log({ credits_line: 'out', ...sent });
      }
      return { kind: 'failed', error: `${creditsPrefix}${error}` };
    });
  return {
    wake: async (wake) => {
      const decided = checking.then(refusal);
      checking = decided.catch(() => undefined);
      const refused = await decided;
      if (refused !== undefined) return refused;
      const woke = await agent.wake(wake);
      if (woke.kind !== 'failed' || !outOfCredits(woke.error)) return woke;
      // In line with the checks, so two wakes out at once tell the owner once.
      const paused = checking.then(() => outOfCreditsPause(woke.error));
      checking = paused.catch(() => undefined);
      return paused;
    },
  };
};

/**
 * Why no new job may start now: the owner's day has spent its cap. Jobs
 * already running go on; a wake past the cap is refused (`budgeted`).
 */
export const capHold = async ({
  ledger,
  caps,
  clock,
  timeZone,
}: {
  readonly ledger: Pick<Ledger, 'spent'>;
  readonly caps: Pick<Caps, 'perDayUsd'>;
  readonly clock: Pick<Clock, 'now'>;
  readonly timeZone: string;
}): Promise<string | undefined> =>
  (await ledger.spent(dayAt(clock.now(), timeZone))) >= caps.perDayUsd
    ? 'daily cap'
    : undefined;
