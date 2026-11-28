// What a landed direct read of a by-ID read knows of its records from the
// cache's answers and its catch-ups: which the cache shows, which are gone,
// which wait for the cache to drop a row, and which a new round must decide
// again. Pure: `createByIdRead` feeds it each answer and catch-up.
import type { CacheRevision } from '../../../graphql-cache/protocol';
import type { GraphqlSoupItem } from '../../../service-clients/service-storage/graphql-soup';
import { updatedAtMicros } from './reconciliation';

/** A Soup record, as far as the evidence reads it: its identity and time. */
export type HeldRecord = { __typename: string; id: string };

/** The cache's rows in its current answer, by key. */
export type HeldRows = ReadonlyMap<string, HeldRecord>;

export const NO_KEYS: ReadonlySet<string> = new Set();
const NO_TICKS: ReadonlyMap<string, number> = new Map();
const NO_VERSIONS: ReadonlyMap<string, number> = new Map();

export const sameKeys = (
  a: ReadonlySet<string> | undefined,
  b: ReadonlySet<string> | undefined
) =>
  a === b ||
  (a !== undefined &&
    b !== undefined &&
    a.size === b.size &&
    [...a].every((key) => b.has(key)));

/** A landed direct read's pages, until a refresh reads them again. */
export type DirectPages = { landed: object | undefined; reread: number };

export const samePages = (a: DirectPages, b: DirectPages) =>
  a.landed === b.landed && a.reread === b.reread;

/** What the cache's answers and catch-ups have shown of a landed direct read's records. */
export type CacheEvidence = DirectPages & {
  round: number;
  /** Keys of the read's records with a row in an answer of this round. */
  shown: ReadonlySet<string>;
  /**
   * Keys with a row in this round's latest answer that the direct read does
   * not have yet: the cache's own window, which records outrank each other in.
   */
  windowed: ReadonlySet<string>;
  /**
   * Keys that left this round's answers before the direct read had them:
   * out of the window, or removed. Once the read has one, the cache matches
   * it as the read's own, so a cache that still leaves it out removed it.
   */
  left: ReadonlySet<string>;
  /**
   * Keys of `left` the read has since had, without a row in this round's
   * answers: hidden while the cache leaves them out, shown while it matches
   * them, row or not. A later round, whose cache may never have heard of a
   * removal, keeps hidden those hidden when it starts.
   */
  arrived: ReadonlySet<string>;
  /**
   * Keys whose direct copies must not show, in any round of these pages,
   * until the cache shows the record's row again or a catch-up's server
   * returns it: a record the cache showed
   * and then left out (deleted, or no longer the viewer's), one a catch-up
   * asked for and the server left out, or one of `arrived` the cache leaves
   * out.
   */
  hidden: ReadonlySet<string>;
  /**
   * Keys a catch-up found the server no longer returns while the cache still
   * had a row of them: the row shows, and once the cache drops it they are
   * hidden, so a new owner that never heard of the record does not bring its
   * direct copy back. A newer row than the one held then (`pendingAt`) says
   * the cache heard of the record since, which ends it.
   */
  pending: ReadonlySet<string>;
  /** The time, in microseconds, of each `pending` key's row when it was found. */
  pendingAt: ReadonlyMap<string, number>;
  /**
   * Keys of `hidden` and `pending` carried into this round from an earlier
   * one, which this round has not confirmed: its cache may never have heard
   * of what hid them, or heard of more. Each is lacking without a row, so the
   * catch-up asks the server once, and its answer decides: a record it
   * returns shows, one it leaves out stays hidden. Until then a removal the
   * cache or the server confirmed stays hidden unless the cache shows its
   * row; a record hidden only because the cache left it out once the read
   * had it follows the new cache's answer, as an arrival does.
   */
  unproven: ReadonlySet<string>;
  /**
   * The refresh tick at which each of `hidden`, `pending`, `left` and
   * `arrived` was found: when it last became hidden or pending, or else
   * when it entered evidence.
   */
  hiddenAt: ReadonlyMap<string, number>;
  /** The last `CatchUpAnswers.count` for these pages that evidence has taken in. */
  answersTaken: number;
};

/**
 * What the catch-ups of a landed direct read's pages found of the records
 * they asked for. `count` counts the catch-ups that landed; each key holds
 * the count of the last one that answered for it, and, if it still returned
 * the record, the server's copy and the round and revision the cache kept it
 * at. A record found again (gone, back, gone) is new evidence, and the
 * record holds each key once.
 */
export type CatchUpAnswers = DirectPages & {
  count: number;
  keys: Readonly<Record<string, CatchUpAnswer>>;
};

type CatchUpAnswer = {
  at: number;
  copy?: GraphqlSoupItem;
  written?: { round: number; revision: CacheRevision };
};

type FoundEvidence = Pick<
  CacheEvidence,
  | 'hidden'
  | 'pending'
  | 'pendingAt'
  | 'left'
  | 'arrived'
  | 'unproven'
  | 'hiddenAt'
>;

/** The evidence a round of the cache's answers keeps only while it lasts. */
type RoundEvidence = Pick<FoundEvidence, 'left' | 'arrived'>;

export const NO_EVIDENCE: FoundEvidence = {
  hidden: NO_KEYS,
  pending: NO_KEYS,
  pendingAt: NO_VERSIONS,
  left: NO_KEYS,
  arrived: NO_KEYS,
  unproven: NO_KEYS,
  hiddenAt: NO_TICKS,
};

/**
 * The keys of `evidence` found at or after `since`: what the cache or a
 * catch-up learned while a refresh's request was out, which its answer,
 * computed before, does not supersede.
 */
const hiddenSince = (evidence: CacheEvidence, since: number): FoundEvidence => {
  const kept = new Map([...evidence.hiddenAt].filter(([, at]) => at >= since));
  if (!kept.size) return NO_EVIDENCE;
  const keep = (keys: ReadonlySet<string>) =>
    new Set([...keys].filter((key) => kept.has(key)));
  return {
    hidden: keep(evidence.hidden),
    pending: keep(evidence.pending),
    pendingAt: new Map(
      [...evidence.pendingAt].filter(([key]) => kept.has(key))
    ),
    left: keep(evidence.left),
    arrived: keep(evidence.arrived),
    unproven: keep(evidence.unproven),
    hiddenAt: kept,
  };
};

/**
 * What a new round starts unproven: every key hidden or pending so far. Its
 * cache, and the server, decide each again.
 */
const unprovenFrom = ({
  hidden,
  pending,
}: Pick<FoundEvidence, 'hidden' | 'pending'>): ReadonlySet<string> =>
  hidden.size || pending.size ? new Set([...hidden, ...pending]) : NO_KEYS;

/**
 * The arrivals hidden only because the cache left them out: the ones a new
 * round decides by its own cache's answer. A removal the cache or the server
 * confirmed is not one of them.
 */
const leftOutArrivals = ({
  arrived,
  hidden,
}: Pick<FoundEvidence, 'arrived' | 'hidden'>): ReadonlySet<string> => {
  const keys = [...arrived].filter((key) => hidden.has(key));
  return keys.length ? new Set(keys) : NO_KEYS;
};

/**
 * What an evidence step starts from: what it carries of `previous` for
 * `read` (all of it for the same pages; for the same landed pages, what a
 * refresh whose request went out at `sentAt` does not supersede), and this
 * round's part, which a new round starts with every hidden or pending key
 * unproven and the ones hidden only because the cache left them out as
 * arrivals.
 */
export const carriedEvidence = (
  previous: CacheEvidence,
  read: DirectPages,
  round: number,
  sentAt: () => number
): {
  carried: FoundEvidence;
  thisRound: RoundEvidence;
  cacheRound: boolean;
} => {
  const sameLanded =
    read.landed !== undefined && read.landed === previous.landed;
  // Only this round's cache tells a record it dropped from one that left its
  // window.
  const cacheRound = sameLanded && previous.round === round;
  const kept = samePages(previous, read)
    ? previous
    : sameLanded
      ? hiddenSince(previous, sentAt())
      : NO_EVIDENCE;
  if (cacheRound)
    return {
      carried: kept,
      thisRound: { left: kept.left, arrived: kept.arrived },
      cacheRound,
    };
  return {
    carried: { ...kept, unproven: unprovenFrom(kept) },
    thisRound: { left: NO_KEYS, arrived: leftOutArrivals(kept) },
    cacheRound,
  };
};

/** What catch-ups answered for `read` since the answer `taken`. */
type Answered = {
  /** Keys the server left out. */
  found: readonly string[];
  /** Keys it returned. */
  returned: readonly string[];
  taken: number;
};

export const answeredSince = (
  answers: CatchUpAnswers | undefined,
  read: DirectPages,
  taken: number
): Answered => {
  if (!answers || !samePages(answers, read))
    return { found: [], returned: [], taken };
  const found: string[] = [];
  const returned: string[] = [];
  for (const [key, answer] of Object.entries(answers.keys)) {
    if (answer.at <= taken) continue;
    (answer.copy ? returned : found).push(key);
  }
  return { found, returned, taken: answers.count };
};

/**
 * The keys of `answers` the server returned and the cache kept in `round`
 * at `revision` or before: an answer of the cache's at `revision` has heard
 * of each of them, so one it leaves out was removed since, as if it had
 * shown it. Revisions compare only within one round's cache.
 */
export const writtenBy = (
  answers: CatchUpAnswers | undefined,
  read: DirectPages,
  round: number,
  revision: CacheRevision
): readonly string[] => {
  if (!answers || !samePages(answers, read)) return [];
  const at = BigInt(revision);
  return Object.entries(answers.keys).flatMap(([key, { written }]) =>
    written?.round === round && BigInt(written.revision) <= at ? [key] : []
  );
};

/** What the cache's current answer shows of a direct read's records. */
type CacheSeen = Pick<CacheEvidence, 'shown' | 'windowed'> & {
  /** Keys it showed before and leaves out now: removed. */
  dropped: readonly string[];
  /** Keys out of its answer that left it before the read had them. */
  leaving: readonly string[];
  /** The keys it matches, with a row or not; undefined without an answer. */
  matched: ReadonlySet<string> | undefined;
};

/**
 * Compares the cache's answer, when it has one (`held` rows of `matched`
 * keys), with what it showed before, and with `written`, the records it has
 * heard of from a catch-up since; `direct` is what the read has.
 */
export const seenInAnswer = (
  before: Pick<CacheEvidence, 'shown' | 'windowed' | 'left'>,
  answer: { held: HeldRows; matched: readonly string[] } | undefined,
  direct: ReadonlySet<string>,
  written: readonly string[] = []
): CacheSeen => {
  const { shown, windowed, left } = before;
  if (!answer)
    return {
      shown,
      windowed,
      dropped: [],
      leaving: [...left],
      matched: undefined,
    };
  const matched = new Set(answer.matched);
  const heldKeys = [...answer.held.keys()];
  const heard = new Set([
    ...shown,
    ...written.filter((key) => direct.has(key)),
  ]);
  const nextShown = new Set([
    ...[...heard].filter((key) => matched.has(key)),
    ...heldKeys.filter((key) => direct.has(key)),
  ]);
  const nextWindowed = new Set(heldKeys.filter((key) => !direct.has(key)));
  return {
    shown: sameKeys(nextShown, shown) ? shown : nextShown,
    windowed: sameKeys(nextWindowed, windowed) ? windowed : nextWindowed,
    dropped: [...heard].filter((key) => !matched.has(key)),
    leaving: [...left, ...windowed].filter((key) => !matched.has(key)),
    matched,
  };
};

/**
 * Pending keys whose row in the cache's answer is newer than the one it held
 * when a catch-up found the server leaving them out: the cache heard of the
 * record since, so that answer no longer says it is gone.
 */
const restoredKeys = (
  { pending, pendingAt }: Pick<FoundEvidence, 'pending' | 'pendingAt'>,
  held: HeldRows | undefined
): ReadonlySet<string> => {
  if (!held || !pending.size) return NO_KEYS;
  const restored = [...pending].filter((key) => {
    const row = held.get(key);
    const at = pendingAt.get(key);
    return row !== undefined && at !== undefined && updatedAtMicros(row) > at;
  });
  return restored.length ? new Set(restored) : NO_KEYS;
};

/**
 * The keys of `left` the read has had in this round, without a row; and
 * those of them hidden: each while the cache leaves it out, or without an
 * answer, as before.
 */
const sortArrived = (
  round: ReadonlySet<string>,
  arriving: readonly string[],
  matched: ReadonlySet<string> | undefined,
  wasHidden: (key: string) => boolean,
  keep: (key: string) => boolean
) => {
  const arrived = new Set([...round, ...arriving].filter(keep));
  const newly = new Set(arriving);
  const hidden = [...arrived].filter((key) =>
    matched ? !matched.has(key) : wasHidden(key) || newly.has(key)
  );
  return { arrived, hidden };
};

/**
 * Sorts what is known to be gone by whether the cache still holds its row:
 * `hidden` without one, `pending` with one; `left` keys wait for the read to
 * have them, and `arrived` ones follow whether the cache matches them. A key
 * the server returned is none of these. `unproven` keys stay until the cache
 * holds their row or a catch-up answers for them. Each key keeps the tick it
 * was found at, or takes `tick` when it is new to evidence, has just become
 * hidden or pending from neither, or the cache has just dropped it or a
 * catch-up has just found it gone: what hides it now was learned now. A key
 * moving between hidden and pending keeps its tick, since the omission that
 * hides it is the same; only the cache's row changed.
 */
export const sortFound = (
  carried: FoundEvidence,
  round: RoundEvidence,
  seen: Pick<CacheSeen, 'dropped' | 'leaving' | 'matched'> &
    Omit<Answered, 'taken'>,
  held: HeldRows | undefined,
  direct: ReadonlySet<string>,
  tick: number
): FoundEvidence => {
  const unheld = (key: string) => !held?.has(key);
  const found = new Set(seen.found);
  const returned = new Set(seen.returned);
  const restored = restoredKeys(carried, held);
  const hidden = [...carried.hidden].filter((key) => !returned.has(key));
  const pending = [...carried.pending].filter(
    (key) => !restored.has(key) && !returned.has(key)
  );
  const arrival = sortArrived(
    round.arrived,
    seen.leaving.filter((key) => direct.has(key)),
    seen.matched,
    (key) => carried.hidden.has(key) || carried.pending.has(key),
    (key) => unheld(key) && !found.has(key) && !returned.has(key)
  );
  const nextHidden = new Set([
    ...[...hidden, ...seen.dropped, ...seen.found, ...pending].filter(
      (key) => unheld(key) && !arrival.arrived.has(key)
    ),
    ...arrival.hidden,
  ]);
  const nextPending = new Set(
    [...pending, ...seen.found].filter((key) => !unheld(key))
  );
  const nextLeft = new Set(seen.leaving.filter((key) => !direct.has(key)));
  const nextUnproven = new Set(
    [...carried.unproven].filter(
      (key) =>
        !found.has(key) &&
        !returned.has(key) &&
        (unheld(key) || nextPending.has(key))
    )
  );
  // A restored key found gone again is pending from its new row.
  const pendingSince = (key: string) =>
    (restored.has(key) ? undefined : carried.pendingAt.get(key)) ??
    versionOf(held, key);
  const learned = new Set([...found, ...seen.dropped]);
  return sortedEvidence(carried, round, tick, learned, pendingSince, {
    hidden: nextHidden,
    pending: nextPending,
    left: nextLeft,
    arrived: arrival.arrived,
    unproven: nextUnproven,
  });
};

/**
 * Keeps each of `carried`'s and `round`'s sets that `next` holds the same keys
 * as, and the evidence whole if all are, so its readers see no change; ticks
 * the keys newly hidden or pending and those `learned` gone just now.
 */
const sortedEvidence = (
  carried: FoundEvidence,
  round: RoundEvidence,
  tick: number,
  learned: ReadonlySet<string>,
  pendingSince: (key: string) => number,
  next: Pick<
    FoundEvidence,
    'hidden' | 'pending' | 'left' | 'arrived' | 'unproven'
  >
): FoundEvidence => {
  const { hidden } = carried;
  const {
    hidden: nextHidden,
    pending: nextPending,
    left: nextLeft,
    arrived: nextArrived,
    unproven: nextUnproven,
  } = next;
  const same = {
    hidden: sameKeys(nextHidden, hidden),
    pending: sameKeys(nextPending, carried.pending),
    left: sameKeys(nextLeft, round.left),
    arrived: sameKeys(nextArrived, round.arrived),
    unproven: sameKeys(nextUnproven, carried.unproven),
  };
  const sameRound = round.left === carried.left && same.left;
  // A round that starts drops the keys that left the last one, and their ticks.
  if (
    !learned.size &&
    same.hidden &&
    same.pending &&
    sameRound &&
    same.arrived &&
    same.unproven &&
    round.arrived === carried.arrived
  )
    return {
      ...round,
      hidden,
      pending: carried.pending,
      pendingAt: carried.pendingAt,
      unproven: carried.unproven,
      hiddenAt: carried.hiddenAt,
    };
  const wasHidden = (key: string) =>
    hidden.has(key) || carried.pending.has(key);
  const newlyHidden = (key: string) =>
    learned.has(key) ||
    ((nextHidden.has(key) || nextPending.has(key)) && !wasHidden(key));
  return {
    hidden: same.hidden ? hidden : nextHidden,
    pending: same.pending ? carried.pending : nextPending,
    pendingAt: same.pending
      ? carried.pendingAt
      : new Map([...nextPending].map((key) => [key, pendingSince(key)])),
    left: same.left ? round.left : nextLeft,
    arrived: same.arrived ? round.arrived : nextArrived,
    unproven: same.unproven ? carried.unproven : nextUnproven,
    hiddenAt: new Map(
      [...nextHidden, ...nextPending, ...nextLeft, ...nextArrived].map(
        (key) => {
          const at = newlyHidden(key) ? undefined : carried.hiddenAt.get(key);
          return [key, at ?? tick];
        }
      )
    ),
  };
};

/** The time, in microseconds, of `key`'s row in `held`. */
const versionOf = (held: HeldRows | undefined, key: string) => {
  const row = held?.get(key);
  return row ? updatedAtMicros(row) : Number.NaN;
};

/** Whether `next` holds exactly what `previous` did, for the same pages and round. */
export const sameEvidence = (previous: CacheEvidence, next: CacheEvidence) =>
  (
    [
      'shown',
      'windowed',
      'hidden',
      'pending',
      'pendingAt',
      'left',
      'arrived',
      'unproven',
    ] as const
  ).every((field) => previous[field] === next[field]) &&
  previous.answersTaken === next.answersTaken;
