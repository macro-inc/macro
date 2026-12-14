/**
 * Frecency: how often and how lately someone opens an item, as one number.
 *
 * Each item keeps a score that every open raises by one and that halves every
 * `FRECENCY_HALF_LIFE_MS` (an exponentially decaying visit count, stored as
 * the score at the last open so nothing needs updating as time passes). A
 * channel opened every day for a week scores about 5.3; a document opened
 * once a minute ago scores 1. Opens of one item close together (a reload, the
 * same item routed through two views) count once.
 */

import { z } from 'zod';

export const FRECENCY_HALF_LIFE_MS = 7 * 24 * 60 * 60 * 1000;

/** Opens of the same item within this window count as one. */
export const VISIT_COALESCE_MS = 10 * 60 * 1000;

/** Items kept per person; the lowest scoring are forgotten past this. */
export const FRECENCY_CAPACITY = 1000;

export const FRECENCY_ENTRY_SCHEMA = z.object({
  /** The score as of `at`. */
  score: z.number().nonnegative(),
  /** Epoch ms of the last counted open. */
  at: z.number(),
});

export const FRECENCY_TABLE_SCHEMA = z.record(
  z.string(),
  FRECENCY_ENTRY_SCHEMA
);

export type FrecencyEntry = z.infer<typeof FRECENCY_ENTRY_SCHEMA>;
export type FrecencyTable = Record<string, FrecencyEntry>;

/** The decay a score takes over `ageMs`: 1 now, 0.5 one half-life later. */
function decay(ageMs: number): number {
  return 2 ** (-Math.max(0, ageMs) / FRECENCY_HALF_LIFE_MS);
}

/** An entry's score at `nowMs`. */
export function decayedScore(
  entry: FrecencyEntry | undefined,
  nowMs: number
): number {
  if (!entry) return 0;
  return entry.score * decay(nowMs - entry.at);
}

/**
 * The table after one open of `id` at `nowMs`. Returns the same table when the
 * open coalesces with the previous one, so callers can skip a write.
 */
export function recordVisit(
  table: FrecencyTable,
  id: string,
  nowMs: number,
  capacity: number = FRECENCY_CAPACITY
): FrecencyTable {
  const previous = table[id];
  if (previous && nowMs - previous.at < VISIT_COALESCE_MS) return table;
  const next: FrecencyTable = {
    ...table,
    [id]: { score: decayedScore(previous, nowMs) + 1, at: nowMs },
  };
  return prune(next, nowMs, capacity);
}

/** The `capacity` highest scoring entries at `nowMs`. */
export function prune(
  table: FrecencyTable,
  nowMs: number,
  capacity: number = FRECENCY_CAPACITY
): FrecencyTable {
  const ids = Object.keys(table);
  if (ids.length <= capacity) return table;
  const kept = ids
    .map((id) => [id, decayedScore(table[id], nowMs)] as const)
    .sort((left, right) => right[1] - left[1])
    .slice(0, capacity);
  return Object.fromEntries(kept.map(([id]) => [id, table[id]]));
}

/**
 * An item's frecency at `nowMs`. An item with no recorded opens (from before
 * opens were recorded, or opened on another device) counts as opened once at
 * its last view, so recorded and unrecorded items order on one scale.
 */
export function frecencyScore(
  entry: FrecencyEntry | undefined,
  lastViewedMs: number | undefined,
  nowMs: number
): number {
  const recorded = decayedScore(entry, nowMs);
  const viewedOnce =
    lastViewedMs !== undefined && lastViewedMs > 0
      ? decay(nowMs - lastViewedMs)
      : 0;
  return Math.max(recorded, viewedOnce);
}

/** How much repeated opens lift a typed-query match: logarithmic, so the
 * tenth open matters less than the second. */
export const FRECENCY_BOOST_WEIGHT = 0.5;

/** A ranking boost (0 for never opened) for a frecency score. */
export function frecencyBoost(score: number): number {
  return FRECENCY_BOOST_WEIGHT * Math.log2(1 + Math.max(0, score));
}

/**
 * Orders items by frecency, highest first. Items that score the same (and
 * items never opened, which score 0) keep their order.
 */
export function sortByFrecency<T>(
  items: readonly T[],
  score: (item: T) => number
): T[] {
  return items
    .map((item, index) => ({ item, index, score: score(item) }))
    .sort((left, right) => right.score - left.score || left.index - right.index)
    .map(({ item }) => item);
}
