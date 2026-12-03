/**
 * Changing itself: what a self skill may see of the teammate's own record,
 * what it may propose, and the gates a proposal passes in the agent's
 * process before it is made. A skill only proposes; the process checks the
 * base limits and the rate limits and makes the change, so no skill can
 * skip a gate. Every proposal, made or refused, is a line in the changes
 * log in memory, which the limits count from.
 */
import type { Schedule } from '@macro-inc/muppet/utilities/schedules';
import { nextOccurrence } from '@macro-inc/muppet/utilities/schedules/rrule';
import { epoch } from '@macro-inc/muppet/utilities/schedules/schedule';
import { milliseconds } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';

/** A schedule as a self skill sees it. */
export type ScheduleView = {
  readonly name: string;
  readonly when: string;
  readonly schedule: Schedule;
  readonly paused: boolean;
};

/** How one skill and version did over a span of time. */
export type SkillTally = {
  readonly skill: string;
  readonly version: number;
  readonly ok: number;
  readonly blocked: number;
  readonly needsOwner: number;
  readonly failed: number;
};

/** One change the teammate proposed to itself, as the changes log keeps it. */
export const SelfChange = z.object({
  id: z.string(),
  at: z.string(),
  kind: z.literal('schedule'),
  /** What it changes: a schedule's name. */
  target: z.string(),
  why: z.string(),
  /** The run that led to it: `wake <id>` or `reflection <id>`. */
  cause: z.string(),
  outcome: z.enum(['applied', 'refused', 'reverted']),
  /** Why it was refused. */
  reason: z.string().optional(),
});
export type SelfChange = z.infer<typeof SelfChange>;

/** What a self skill may read of the teammate's recent record. */
export type History = {
  readonly since: string;
  readonly skills: readonly SkillTally[];
  readonly changes: readonly SelfChange[];
};

/** A change a self skill proposes: today, a schedule's new timing. */
export type Proposal = {
  readonly kind: 'schedule';
  /** The schedule to change: one that exists. */
  readonly name: string;
  /** Its new timing: `every` or `rule`. What it does (`data`) is kept. */
  readonly timing:
    | { readonly every: string }
    | { readonly rule: string; readonly tz?: string };
  readonly why: string;
  readonly cause: string;
};

export type Applied =
  | { readonly kind: 'applied'; readonly id: string }
  | { readonly kind: 'refused'; readonly reason: string };

const minute = 60_000;
const hour = 60 * minute;
const day = 24 * hour;

/** The base limits on a schedule's spacing, by name: the heartbeat's own, then any other. */
export const spacing = {
  tick: { least: 15 * minute, most: 4 * hour },
  other: { least: 15 * minute, most: Number.POSITIVE_INFINITY },
} as const;

/** The rate limits: per target a day, in all a week, and how long an owner's revert freezes a target. */
export const rates = {
  perTargetPerDay: 1,
  perWeek: 3,
  frozenAfterRevertMs: 7 * day,
} as const;

/** The shortest gap between a timing's next firings after `now`, in milliseconds. */
export const gapOf = (
  timing: Proposal['timing'],
  now: Temporal.Instant
): number => {
  if ('every' in timing) return milliseconds(timing.every);
  const anchor = {
    start: Temporal.Instant.from(epoch),
    tz: timing.tz ?? 'UTC',
  };
  let previous = nextOccurrence(timing.rule, anchor, now);
  let shortest = Number.POSITIVE_INFINITY;
  for (let seen = 0; previous !== null && seen < 48; seen += 1) {
    const next = nextOccurrence(timing.rule, anchor, previous);
    if (next === null) break;
    shortest = Math.min(
      shortest,
      next.epochMilliseconds - previous.epochMilliseconds
    );
    previous = next;
  }
  return shortest;
};

const ago = (now: Temporal.Instant, at: string): number =>
  now.epochMilliseconds - Temporal.Instant.from(at).epochMilliseconds;

const words = (ms: number): string =>
  ms % hour === 0 ? `${ms / hour} h` : `${Math.round(ms / minute)} min`;

/**
 * Why a proposal can't be made, if it can't: no such schedule, firings too
 * close together or too far apart for the base, or past a rate limit.
 */
export const refusal = (
  proposal: Proposal,
  state: {
    readonly schedules: readonly ScheduleView[];
    readonly changes: readonly SelfChange[];
    readonly now: Temporal.Instant;
  }
): string | undefined => {
  const { now, changes } = state;
  if (!state.schedules.some((view) => view.name === proposal.name))
    return `no schedule "${proposal.name}"`;
  const limits = proposal.name === 'tick' ? spacing.tick : spacing.other;
  let gap: number;
  try {
    gap = gapOf(proposal.timing, now);
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
  if (gap < limits.least)
    return `it would fire every ${words(gap)}; at most every ${words(limits.least)}`;
  if (gap > limits.most)
    return `it would fire only every ${words(gap)}; at least every ${words(limits.most)}`;
  const applied = changes.filter((change) => change.outcome === 'applied');
  const reverted = changes.find(
    (change) =>
      change.outcome === 'reverted' &&
      change.target === proposal.name &&
      ago(now, change.at) < rates.frozenAfterRevertMs
  );
  if (reverted !== undefined)
    return `your owner reverted a change to "${proposal.name}" on ${reverted.at}: it is frozen for 7 days`;
  if (
    applied.filter(
      (change) => change.target === proposal.name && ago(now, change.at) < day
    ).length >= rates.perTargetPerDay
  )
    return `"${proposal.name}" already changed today`;
  if (
    applied.filter((change) => ago(now, change.at) < 7 * day).length >=
    rates.perWeek
  )
    return `${rates.perWeek} changes this week already`;
  return undefined;
};

/** The schedule with its new timing, keeping what it does and why it exists. */
export const retimed = (
  current: Schedule,
  timing: Proposal['timing']
): Schedule => {
  const kept = {
    ...(current.why === undefined ? {} : { why: current.why }),
    ...(current.data === undefined ? {} : { data: current.data }),
    ...(current.grace === undefined ? {} : { grace: current.grace }),
    ...(current.internal === undefined ? {} : { internal: current.internal }),
  };
  if ('every' in timing) return { ...kept, every: timing.every };
  const catchUp = 'rule' in current ? current.catchUp : undefined;
  return {
    ...kept,
    rule: timing.rule,
    ...(timing.tz === undefined ? {} : { tz: timing.tz }),
    ...(catchUp === undefined ? {} : { catchUp }),
  };
};

/** A skills work-log line, as far as a tally reads it. */
const RunLine = z.object({
  skill: z.string(),
  version: z.number(),
  outcome: z.enum(['ok', 'blocked', 'needs_owner', 'failed']),
});

/** Skill runs by skill and version, from work-log entries; entries of other shapes are not runs. */
export const tallied = (entries: readonly unknown[]): readonly SkillTally[] => {
  const tallies = new Map<string, SkillTally>();
  for (const entry of entries) {
    const line = RunLine.safeParse(entry);
    if (!line.success) continue;
    const { skill, version, outcome } = line.data;
    const key = `${skill}@${version}`;
    const now = tallies.get(key) ?? {
      skill,
      version,
      ok: 0,
      blocked: 0,
      needsOwner: 0,
      failed: 0,
    };
    tallies.set(key, {
      ...now,
      ok: now.ok + (outcome === 'ok' ? 1 : 0),
      blocked: now.blocked + (outcome === 'blocked' ? 1 : 0),
      needsOwner: now.needsOwner + (outcome === 'needs_owner' ? 1 : 0),
      failed: now.failed + (outcome === 'failed' ? 1 : 0),
    });
  }
  return [...tallies.values()];
};
