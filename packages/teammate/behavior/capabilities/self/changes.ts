/**
 * The teammate's changes to itself, as a log in its memory: one line per
 * change it proposed, made or refused, and per owner revert. The rate limits
 * count from it, so it is committed with the rest of memory.
 */
import { z } from 'zod';

export const owner = 'self';
export const changesFile = 'changes.jsonl';

export const SelfChange = z.object({
  id: z.string(),
  at: z.string(),
  /** What kind of thing changed: a file of its own layer, or a schedule. */
  kind: z.enum(['file', 'schedule']),
  /** Which one: `PRINCIPLES.md`, a schedule's name. */
  target: z.string(),
  why: z.string(),
  /** The run that led to it: `wake <id>` or `reflection <id>`. */
  cause: z.string(),
  outcome: z.enum(['applied', 'refused', 'reverted', 'revert_pending']),
  /** The change this line is part of: one id for every file of a change, which its Activity row and a revert request name. */
  change: z.string().optional(),
  /** The file's git blob before and after the change; null when it didn't exist. */
  before: z.string().nullable().optional(),
  after: z.string().nullable().optional(),
  /** Why it was refused. */
  reason: z.string().optional(),
  /** The commit it landed as. */
  commit: z.string().optional(),
});
export type SelfChange = z.infer<typeof SelfChange>;

/**
 * The changes in the log's text, the latest line of each id standing (a
 * change recorded as applied just before it lands, then refused if landing
 * failed); a line that isn't one is skipped.
 */
export const changesIn = (text: string | undefined): readonly SelfChange[] => {
  const latest = new Map<string, SelfChange>();
  for (const line of (text ?? '').split('\n')) {
    if (line.trim() === '') continue;
    try {
      const change = SelfChange.safeParse(JSON.parse(line));
      if (change.success) latest.set(change.data.id, change.data);
    } catch {
      // Not a change: skipped.
    }
  }
  return [...latest.values()];
};

const day = 24 * 60 * 60_000;

/** The rate limits: per target a day, in all a week, and how long an owner's revert freezes a target. */
export const rates = {
  perTargetPerDay: 1,
  perWeek: 3,
  frozenAfterRevertMs: 7 * day,
} as const;

const ago = (now: Temporal.Instant, at: string): number =>
  now.epochMilliseconds - Temporal.Instant.from(at).epochMilliseconds;

/** Why a change to `target` can't be made now, if a rate limit says so. */
export const rateRefusal = (
  target: string,
  changes: readonly Pick<SelfChange, 'at' | 'target' | 'outcome'>[],
  now: Temporal.Instant
): string | undefined => {
  const reverted = changes.find(
    (change) =>
      change.outcome === 'reverted' &&
      change.target === target &&
      ago(now, change.at) < rates.frozenAfterRevertMs
  );
  if (reverted !== undefined)
    return `your owner reverted a change to "${target}" on ${reverted.at}: it is frozen for 7 days`;
  const applied = changes.filter((change) => change.outcome === 'applied');
  if (
    applied.filter(
      (change) => change.target === target && ago(now, change.at) < day
    ).length >= rates.perTargetPerDay
  )
    return `"${target}" already changed today`;
  if (
    applied.filter((change) => ago(now, change.at) < 7 * day).length >=
    rates.perWeek
  )
    return `${rates.perWeek} changes this week already`;
  return undefined;
};
