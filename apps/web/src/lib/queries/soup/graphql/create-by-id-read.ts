import { fireAndForget } from '@core/util/fireAndForget';
import type { Span, TraceContext } from '@macro-inc/observability';
import { until } from '@solid-primitives/promise';
import type { OperationResult } from '@urql/core';
import type { ResultAsync } from 'neverthrow';
import {
  type Accessor,
  batch,
  createComputed,
  createEffect,
  createMemo,
  createRoot,
  createSignal,
  getOwner,
  on,
  onCleanup,
  runWithOwner,
  untrack,
} from 'solid-js';
import { unwrap } from 'solid-js/store';
import { anyAbortSignal } from '../../../core/util/abort-signal';
import { visibleTimeout } from '../../../graphql-cache/host/visible-timeout';
import type { GraphqlSoupItem } from '../../../service-clients/service-storage/graphql-soup';
import { type ReadSurface, recordCacheRead } from '../../cache-read';
import {
  createCacheReadPolicy,
  type DirectRead,
} from '../../cache-read-policy';
import { createHiddenDeferral } from '../../visible-refresh';
import type { GraphqlSoupRefreshOutcome } from './active-queries';
import {
  type EntityHydration,
  type FirstPageInput,
  hydrationSource,
  nextEntityHydration,
  type ReadChain,
  sameChain,
} from './by-id-read';
import type { PredicateQueryStatus } from './create-predicate-query';
import {
  buildGraphqlEntitiesSoupInput,
  type SoupEntityRef,
  soupEntityRefKey,
} from './entity-input';
import type { CatchUpReadFailure } from './read-through-cache';
import {
  createDirectRecordChoice,
  soupItemKey,
  updatedAtMicros,
} from './reconciliation';

type ByIdReadOptions = {
  scope: Accessor<FirstPageInput | undefined>;
  /** The records a by-ID read looks up; undefined for a list read. */
  entities: Accessor<readonly SoupEntityRef[] | undefined>;
  /** The read may reach the server: enabled, not local-only, not paused. */
  canFetch: Accessor<boolean>;
  /**
   * The cache generation, which a reset or a new host advances. Each advance
   * comes with `reset()`, so reading it untracked is enough.
   */
  generation: () => number;
};

/** What the cache shows a by-ID read, for deciding which records it lacks. */
type CacheView = {
  enabled: Accessor<boolean>;
  /** Server pages are loading, continuing or failed: the chain must hold. */
  holding: Accessor<boolean>;
  readable: Accessor<boolean>;
  status: Accessor<PredicateQueryStatus>;
  /** Keys of the records on screen. */
  known: Accessor<ReadonlySet<string>>;
};

/** A Soup record, as far as the evidence reads it: its identity and time. */
type HeldRecord = { __typename: string; id: string };

/** The cache's rows in its current answer, by key. */
type HeldRows = ReadonlyMap<string, HeldRecord>;

/** How the cache catches up with a landed direct read. */
type CatchUpView = {
  status: Accessor<PredicateQueryStatus>;
  /**
   * The cache's answer: the keys it matches, and the rows it can show, which
   * leave out a key whose record it lacks or cannot select.
   */
  answer: Accessor<
    | {
        keys: readonly string[];
        records: readonly { recordKey: string; record: HeldRecord }[];
      }
    | undefined
  >;
  /** Keys of the records the direct read shows. */
  directKeys: Accessor<ReadonlySet<string>>;
  /**
   * Reads `input`'s pages through the cache, which keeps their records, in
   * `trace`; lands once they have, with the records the server returned, or
   * undefined if it had more pages than were read; fails with why one did
   * not land.
   */
  read: (
    input: FirstPageInput,
    pages: number,
    signal: AbortSignal,
    trace: TraceContext
  ) => ResultAsync<readonly GraphqlSoupItem[] | undefined, CatchUpReadFailure>;
};

/**
 * How long a catch-up read may take, the cache's write included, in visible
 * time (a hidden page's cache is parked), before it counts as failed.
 */
export const CATCH_UP_DEADLINE_MS = 30_000;

const NO_KEYS: ReadonlySet<string> = new Set();
const NO_COPIES: ReadonlyMap<string, GraphqlSoupItem> = new Map();
const NO_TICKS: ReadonlyMap<string, number> = new Map();
const NO_VERSIONS: ReadonlyMap<string, number> = new Map();

const sameKeys = (
  a: ReadonlySet<string> | undefined,
  b: ReadonlySet<string> | undefined
) =>
  a === b ||
  (a !== undefined &&
    b !== undefined &&
    a.size === b.size &&
    [...a].every((key) => b.has(key)));

/** A landed direct read's pages, until a refresh reads them again. */
type DirectPages = { landed: object | undefined; reread: number };

/**
 * The refreshes that read a landed direct read's pages again: how many, and
 * the tick at which the last one's request went out.
 */
type Rereads = { count: number; sentAt: number };

/** One explicit refresh of a direct chain, while it reads. */
type Reread = {
  /**
   * The tick at which its request went out, as near as the read can tell:
   * when it was asked for, or, for one queued behind a Load More, when that
   * page answered, just before it.
   */
  sentAt: number;
  /** It was asked for while a Load More was in flight, and waits for it. */
  queued: boolean;
  /**
   * The pages its server answered, in order: a refresh rereads the chain
   * from its first page, so an answer to a page the chain asked for before
   * (a Load More the refresh queued behind) is not the refresh's.
   */
  pages: Set<number>;
  /** Which first-page answer it read, shared by the refreshes that joined it. */
  answer?: number;
};

const samePages = (a: DirectPages, b: DirectPages) =>
  a.landed === b.landed && a.reread === b.reread;

/** A round of catch-ups: one per landed read's pages, scope and generation. */
type CatchUpRound = {
  landed: DirectRead<FirstPageInput>;
  reread: number;
  input: FirstPageInput;
  round: number;
};

const sameCatchUpRound = (
  a: CatchUpRound | undefined,
  b: CatchUpRound | undefined
) =>
  a?.landed === b?.landed &&
  a?.reread === b?.reread &&
  a?.input === b?.input &&
  a?.round === b?.round;

/** What the cache's answers and catch-ups have shown of a landed direct read's records. */
type CacheEvidence = DirectPages & {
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
   * until the cache shows the record's row again: a record the cache showed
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
 * the count of the last one that answered for it, and the server's copy if
 * it still returned the record, so one found again (gone, back, gone) is new
 * evidence, and the record holds each key once.
 */
type CatchUpAnswers = DirectPages & {
  count: number;
  keys: Readonly<Record<string, { at: number; copy?: GraphqlSoupItem }>>;
};

/** Why a catch-up read failed, without the server's own words. */
type CatchUpFailure =
  | 'timed-out'
  | Exclude<CatchUpReadFailure['kind'], 'aborted'>;

/**
 * How many reads an explicit refresh makes, at most, while resets and scope
 * changes keep cancelling them.
 */
const REFRESH_ATTEMPTS = 3;

/**
 * How one read of an explicit refresh ended: `replaced` if a reset replaced
 * its chain or its pages, or the reader moved to another scope; the refresh
 * then reads again.
 */
type RefreshStep = GraphqlSoupRefreshOutcome | 'replaced';

/** What an explicit refresh needs of the read's query. */
type RefreshQuery = {
  /**
   * Reads the pages again; resolves with how many pages the read holds, or
   * `cancelled` if a pagination reset cancelled it, which settles it at once
   * on the pages the reset kept.
   */
  refetch: () => Promise<number | 'cancelled'>;
  /** A Load More is in flight: a refetch waits for it. */
  paging: () => boolean;
  /** The read's pages have settled, loaded or failed. */
  settled: () => boolean;
  error: () => Error | undefined;
  /** The query reads its pages: enabled, and a direct read not paused. */
  enabled: () => boolean;
};

/** Every page of `pages` is in `answered`. */
const answeredAll = (answered: ReadonlySet<number>, pages: number) =>
  pages > 0 &&
  Array.from({ length: pages }, (_, index) => index).every((index) =>
    answered.has(index)
  );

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

const NO_EVIDENCE: FoundEvidence = {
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
const carriedEvidence = (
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

const answeredSince = (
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
 * keys), with what it showed before; `direct` is what the read has.
 */
const seenInAnswer = (
  before: Pick<CacheEvidence, 'shown' | 'windowed' | 'left'>,
  answer: { held: HeldRows; matched: readonly string[] } | undefined,
  direct: ReadonlySet<string>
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
  const nextShown = new Set([
    ...[...shown].filter((key) => matched.has(key)),
    ...heldKeys.filter((key) => direct.has(key)),
  ]);
  const nextWindowed = new Set(heldKeys.filter((key) => !direct.has(key)));
  return {
    shown: sameKeys(nextShown, shown) ? shown : nextShown,
    windowed: sameKeys(nextWindowed, windowed) ? windowed : nextWindowed,
    dropped: [...shown].filter((key) => !matched.has(key)),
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
const sortFound = (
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
const sameEvidence = (previous: CacheEvidence, next: CacheEvidence) =>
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

/**
 * Watches whether `query` stops reading, even for a moment: a stop cancels
 * its requests in flight, so what they settle on is not an answer.
 */
const watchStops = (query: RefreshQuery) =>
  createRoot((dispose) => {
    let stopped = false;
    createComputed(() => {
      if (!query.enabled()) stopped = true;
    });
    return { stopped: () => stopped, dispose };
  });

/**
 * Reads the records a landed direct read showed that the cache lacks, through
 * the cache, in a span of the direct read's trace, and resolves with the keys
 * of those the server still returns, or undefined if it did not land or did
 * not read them all. An abort, from a newer round or the read's end, is not a
 * failure; the deadline is.
 */
async function readLacking({
  parent,
  surface,
  input,
  records,
  pages,
  signal,
  read,
}: {
  parent: Span;
  surface: ReadSurface;
  input: FirstPageInput;
  records: number;
  pages: number;
  signal: AbortSignal;
  read: CatchUpView['read'];
}): Promise<readonly GraphqlSoupItem[] | undefined> {
  const span = parent.span('cache_read.catch_up');
  const deadline = new AbortController();
  let cancelDeadline = () => {};
  let outcome: 'landed' | 'failed' | 'dropped' = 'dropped';
  try {
    span.setAttr('cache_read.surface', surface);
    span.setAttr('cache_read.records', records);
    span.setAttr('cache_read.pages', pages);
    recordCacheRead(span, surface, { kind: 'catch-up', event: 'started' });
    cancelDeadline = visibleTimeout(
      () => deadline.abort(new Error('Soup catch-up read timed out')),
      CATCH_UP_DEADLINE_MS
    );
    const returned = await read(
      input,
      pages,
      anyAbortSignal([signal, deadline.signal]),
      span
    );
    // A newer round, or the read's end, retired it, after its last write too.
    if (signal.aborted) return;
    if (returned.isErr()) {
      outcome = 'failed';
      // Only the deadline aborts it now. The server's message can name the
      // records it refused, so only the kind is recorded.
      const failure: CatchUpFailure =
        deadline.signal.aborted || returned.error.kind === 'aborted'
          ? 'timed-out'
          : returned.error.kind;
      span.setAttr('cache_read.catch_up_failure', failure);
      span.error(new Error(`Soup catch-up read failed: ${failure}`));
      return;
    }
    outcome = 'landed';
    if (returned.value)
      span.setAttr('cache_read.returned', returned.value.length);
    return returned.value;
  } finally {
    cancelDeadline();
    // Releases the combined signal's listener on the round's signal.
    deadline.abort();
    span.setAttr('cache_read.catch_up_outcome', outcome);
    if (outcome !== 'dropped')
      recordCacheRead(span, surface, { kind: 'catch-up', event: outcome });
    span.end();
  }
}

/**
 * Which chain of server pages a Soup read follows. A list read always has its
 * first page. A by-ID read waits for the cache to say which records it lacks,
 * and reads the server directly if the cache misses its deadline
 * (`createCacheReadPolicy`); a direct read that answered keeps its chain until
 * the scope or the login changes, and the cache answering first ends one still
 * in flight.
 */
export function createByIdRead({
  scope,
  entities,
  canFetch,
  generation,
}: ByIdReadOptions) {
  const owner = getOwner();
  const byId = () => entities() !== undefined;
  const [entityHydration, setEntityHydration] = createSignal<EntityHydration>();
  // Advanced by each reset: `generation` is a plain read, not a signal.
  const [resets, setResets] = createSignal(0);
  // Advanced by each refresh that read a landed direct read's pages again:
  // what the cache and the catch-up showed of the old pages before its
  // request went out is superseded.
  const [rereads, setRereads] = createSignal<Rereads>({ count: 0, sentAt: 0 });
  // Each explicit refresh of a direct chain still reading: one the reader
  // cancelled or paused part way read only some pages again.
  const rereading = new Set<Reread>();
  // Ticks once per refresh, as it is asked for, so evidence can tell what it
  // learned while a refresh's request was out.
  let refreshTick = 0;
  // Counts a direct chain's first-page answers; `counted` is the last one a
  // refresh counted, so the refreshes that joined one request count it once.
  let firstPageAnswers = 0;
  let counted = 0;
  // A refresh waiting when the read ends returns: nothing shows its answer.
  let ended = false;
  onCleanup(() => {
    ended = true;
  });
  // The round in which one of the cache's values last changed. A reset can
  // reach this read before the cache drops its previous answer, which says
  // nothing of the new generation; generation listeners all run in one
  // dispatch.
  const roundOf = (value: Accessor<unknown>) =>
    createMemo(() => {
      value();
      return untrack(resets);
    });
  const hydrated = () => {
    const hydration = entityHydration();
    return hydration &&
      hydration.scope === scope() &&
      hydration.generation === generation()
      ? hydration
      : undefined;
  };
  const surface = (): ReadSurface => (byId() ? 'soup-by-id' : 'soup-list');
  const readPolicy = createCacheReadPolicy({
    surface,
    scope,
    waiting: () => byId() && canFetch() && !hydrated(),
  });
  const readChain = createMemo(
    (): ReadChain | undefined => {
      const input = scope();
      if (!input) return;
      if (!byId()) return { input, direct: false };
      const direct = readPolicy.direct();
      if (direct?.status === 'landed') return { input, direct: true };
      const hydration = hydrated();
      if (hydration) return hydration.chain;
      return direct?.status === 'reading' ? { input, direct: true } : undefined;
    },
    undefined,
    { equals: sameChain }
  );
  const landedDirect = createMemo(() => {
    const direct = readPolicy.direct();
    return direct?.status === 'landed' ? direct : undefined;
  });
  // One choice per landed read, since it remembers the cache's copies.
  const directChoice = createMemo(() =>
    landedDirect() ? createDirectRecordChoice<GraphqlSoupItem>() : undefined
  );
  // A direct read's span while it is in flight; a request sent after it
  // ended (a refresh, a later page) must not join a finished trace.
  const directTrace: TraceContext = {
    run(work) {
      const direct = untrack(readPolicy.direct);
      return direct?.status === 'reading' ? direct.span.run(work) : work();
    },
  };
  /**
   * How a refresh of `input` ends once the read has left it: `answered` if
   * the read ended, which no caller waits for; `unanswered` if it reads
   * nothing now, as a reader that stopped (it is not enabled then, and one
   * that reads again before a strict pass ends fails it); `replaced` if it
   * reads another scope, which the refresh then reads; undefined while it
   * still reads `input`.
   */
  const leftScope = (input: FirstPageInput): RefreshStep | undefined => {
    if (ended) return 'answered';
    const current = scope();
    if (current === input) return;
    return current === undefined ? 'unanswered' : 'replaced';
  };
  /**
   * Waits for the reader's read of `input` along `through` to settle.
   * `answered` once it has, or the reader ended; `unanswered` if the
   * reader stopped reading first, which cancelled the request, or now reads
   * nothing; `replaced` if a reset replaced the chain or the reader moved to
   * another scope. A reader that stops and resumes reads again, and its
   * answer is the one a caller waiting for the server (a deletion guard)
   * needs.
   */
  const awaitRead = async (
    input: FirstPageInput,
    through: ReadChain | undefined,
    query: RefreshQuery
  ): Promise<RefreshStep> => {
    for (;;) {
      try {
        await runWithOwner(owner, () =>
          until(
            () =>
              scope() !== input ||
              readChain() !== through ||
              query.settled() ||
              !query.enabled()
          )
        );
      } catch (error) {
        // The wait ends with the read's owner.
        if (ended) return 'answered';
        throw error;
      }
      const left = leftScope(input);
      if (left) return left;
      if (readChain() !== through) return 'replaced';
      if (query.settled()) break;
      if (!query.enabled()) return 'unanswered';
    }
    const error = query.error();
    if (error) throw error;
    return 'answered';
  };
  /**
   * A fully cached lookup still participates in explicit refreshes: it reads
   * its records through the cache.
   */
  const refreshCached = async (
    input: FirstPageInput,
    query: RefreshQuery
  ): Promise<RefreshStep> => {
    setEntityHydration({
      scope: input,
      generation: generation(),
      entities: entities() ?? [],
      chain: { input, direct: false, generation: generation() },
      via: hydrated()?.via ?? 'no-cache',
    });
    // Starting the read can end the reader at once (a consumer that drops it
    // while it fetches); nothing would then end the wait.
    if (ended) return 'answered';
    return awaitRead(input, readChain(), query);
  };
  /**
   * A Load More that refreshes wait for answered: their own requests go out
   * next, after what the cache learned until now.
   */
  const sendQueuedRereads = () => {
    for (const reread of rereading) {
      if (!reread.queued || reread.pages.size > 0) continue;
      refreshTick += 1;
      reread.sentAt = refreshTick;
    }
  };
  /** The server answered page `pageIndex` of the read in full. */
  const countAnswer = (pageIndex: number) => {
    if (pageIndex === 0) firstPageAnswers += 1;
    for (const reread of rereading) {
      if (pageIndex !== reread.pages.size) continue;
      reread.pages.add(pageIndex);
      if (pageIndex === 0) reread.answer = firstPageAnswers;
    }
  };
  /**
   * An explicit list refresh rebuilds the cursor chain in order; the
   * notification queue observes isFetching and waits for this to finish.
   * A reset that replaces a by-ID chain or the read's pages while it reads,
   * or a move to another scope, replaces the step, which then reads again.
   */
  const refreshChain = async (
    input: FirstPageInput,
    chain: ReadChain | undefined,
    query: RefreshQuery
  ): Promise<RefreshStep> => {
    refreshTick += 1;
    const reread: Reread = {
      sentAt: refreshTick,
      queued: query.paging(),
      pages: new Set(),
    };
    rereading.add(reread);
    const stops = watchStops(query);
    let pages: number | 'cancelled';
    try {
      pages = await query.refetch();
    } finally {
      rereading.delete(reread);
      stops.dispose();
    }
    const left = leftScope(input);
    if (left) return left;
    if (byId() && readChain() !== chain) return 'replaced';
    // A pagination reset cancelled it, perhaps before it went out: the pages
    // it settled on are the ones the reset kept.
    if (pages === 'cancelled') return 'replaced';
    // Stopping cancelled the refetch, so what it settled on is no answer.
    if (stops.stopped())
      return query.enabled() ? awaitRead(input, chain, query) : 'unanswered';
    // Only pages the server answered again supersede what the cache and the
    // catch-up showed of the old ones, and only all of them together.
    if (
      chain?.direct &&
      answeredAll(reread.pages, pages) &&
      reread.answer !== undefined &&
      reread.answer > counted
    ) {
      counted = reread.answer;
      setRereads(({ count }) => ({ count: count + 1, sentAt: reread.sentAt }));
    }
    return 'answered';
  };

  return {
    surface,
    readChain,
    direct: readPolicy.direct,
    /** The direct read that answered, if one did. */
    landedDirect,
    /** How a landed direct read's records meet the cache's copies. */
    directChoice,
    /** The trace a direct read's requests join, which holds why it went direct. */
    directTrace,
    /** Forgets the cache's answer: a reset or a new host asks again. */
    reset: () =>
      batch(() => {
        setEntityHydration(undefined);
        setResets((count) => count + 1);
      }),
    /**
     * A direct read's first page settles it: an answer keeps its chain, and a
     * failure waits for the cache instead.
     */
    settleFirstPage(
      chain: ReadChain | undefined,
      result: OperationResult,
      pageIndex: number
    ) {
      if (!chain?.direct) return;
      if (pageIndex > 0) sendQueuedRereads();
      // Only a page's whole answer: urql can emit a stale or partial result
      // first, and a refresh cancelled after one read nothing again.
      if (result.data && !result.error && !result.stale && !result.hasNext)
        countAnswer(pageIndex);
      if (pageIndex !== 0) return;
      const direct = untrack(readPolicy.direct);
      if (direct?.status !== 'reading' || direct.scope !== chain.input) return;
      if (result.error) readPolicy.directFailed(direct);
      else if (result.data) readPolicy.directLanded(direct);
    },
    /**
     * An explicit refresh: reads the chain's pages from the server again, or
     * a fully cached lookup's records through the cache. A reset or owner
     * handoff that replaces a by-ID read's chain, a pagination reset, or a
     * move to another scope cancels its request, and the cancelled request
     * settles on the old pages, so the refresh reads again, in the new
     * generation or scope: a caller waiting for the server's answer (a
     * deletion guard) must not be released before it.
     */
    async refresh(query: RefreshQuery): Promise<GraphqlSoupRefreshOutcome> {
      for (let attempt = 1; attempt <= REFRESH_ATTEMPTS; attempt += 1) {
        if (ended) return 'answered';
        const input = scope();
        if (input === undefined) return 'unanswered';
        const chain = readChain();
        const step =
          byId() && !chain
            ? await refreshCached(input, query)
            : await refreshChain(input, chain, query);
        if (step !== 'replaced') return step;
      }
      throw new Error(
        'Soup refresh kept being replaced by resets or scope changes'
      );
    },
    /** Moves the chain to the records the cache says it lacks. */
    followCache(cache: CacheView) {
      const statusRound = roundOf(cache.status);
      createEffect(() => {
        const wanted = entities();
        const input = scope();
        if (!wanted || !input || !cache.enabled()) return;
        // A direct read that answered keeps its chain; local records still
        // merge into what it shows.
        if (landedDirect()) return;
        const current = hydrated();
        // Keep variables and continuation cursors fixed through success or retry.
        if (current && cache.holding()) return;
        // Wait for the cache's answer. Its deadline starts a direct read, and
        // the host bounds an owner read, after which the status is an error.
        const status = cache.status();
        const readable = cache.readable();
        if (readable && (status === 'idle' || status === 'loading')) return;
        // An answer from before a reset: the records on screen came from the
        // chain it replaced, so they say nothing of what the cache holds now.
        if (readable && statusRound() !== resets()) return;
        const next = nextEntityHydration({
          scope: input,
          generation: generation(),
          entities: wanted,
          current,
          known: cache.known(),
          via: hydrationSource(readable, status),
        });
        if (!next) return;
        // Tracked: a direct read in flight outranks anything but the cache's
        // own answer, so its failure hands the decision back to this one.
        readPolicy.direct();
        batch(() => {
          if (!current && !readPolicy.cacheAnswered(input, next.via)) return;
          setEntityHydration(next);
        });
      });
    },
    /**
     * A landed direct read's pages never reached the cache. Once the cache
     * answers in a generation, it reads the records of them it lacks itself,
     * once, so it keeps them current and mutation revalidation reaches them;
     * the direct copies show until then. The direct read keeps its chain, so
     * nothing on screen moves. Returns the keys it lacks: none without a
     * landed read, and undefined until the cache answers in this round; and
     * how the read's records meet the cache's keys.
     */
    catchUp(view: CatchUpView): {
      lacking: Accessor<ReadonlySet<string> | undefined>;
      /**
       * The keys to show for the cache's: a direct read's pages never reached
       * the cache, so a record it lacks is still in the list, and the
       * caller's IDs decide which records a by-ID read has. A key the cache
       * keeps without a row shows the direct copy, unless it is hidden.
       */
      withDirectKeys: (
        keys: readonly string[],
        rows?: readonly { recordKey: string }[]
      ) => readonly string[];
      /**
       * The direct read's records as this read shows them: without those
       * that must not show, and as the server's later copy of one a
       * catch-up asked for and the server returned, unless that copy is
       * older.
       */
      shownRecords: (
        records: GraphqlSoupItem[] | undefined
      ) => GraphqlSoupItem[] | undefined;
      /**
       * The server's copies of the records a catch-up asked for and the
       * server returned, none hidden, for a list that can't wait for the
       * cache to show them.
       */
      returnedRecords: Accessor<readonly GraphqlSoupItem[]>;
    } {
      const pages = (): DirectPages => ({
        landed: landedDirect(),
        reread: rereads().count,
      });
      // A record a catch-up asked for and the server left out was deleted, or
      // is no longer the viewer's: it is neither lacking nor shown, in any
      // later round of these pages, until the cache shows its row or the
      // server returns it. One the server returned is not hidden.
      const [answers, setAnswers] = createSignal<CatchUpAnswers>();
      const recordAnswer = async (
        reading: Promise<readonly GraphqlSoupItem[] | undefined>,
        read: DirectPages,
        asked: readonly string[],
        signal: AbortSignal
      ) => {
        const returned = await reading;
        // A newer round, or the read's end, retired this one after it landed.
        if (!returned || signal.aborted) return;
        const copies = new Map(
          returned.map((record) => [soupItemKey(record), record])
        );
        setAnswers((previous) => {
          const earlier =
            previous && samePages(previous, read) ? previous : undefined;
          const count = (earlier?.count ?? 0) + 1;
          return {
            ...read,
            count,
            keys: {
              ...earlier?.keys,
              ...Object.fromEntries(
                asked.map((key) => [key, { at: count, copy: copies.get(key) }])
              ),
            },
          };
        });
      };
      const answerRound = roundOf(view.answer);
      const answer = () =>
        view.status() === 'ready' && answerRound() === resets()
          ? view.answer()
          : undefined;
      // A key the cache matches without its record (a stub it can't select)
      // shows the direct copy, so only a row counts as held. Rows update in
      // place, and each answer is a new snapshot, so this rereads them all.
      const rows = createMemo((): HeldRows | undefined => {
        const current = landedDirect() ? answer() : undefined;
        if (!current) return;
        return new Map(
          current.records.map((row) => {
            const { recordKey, record } = unwrap(row);
            return [recordKey, record];
          })
        );
      });
      // A record of the read the cache showed and then left out of its keys
      // was removed, not lacking: its direct copy must not return, in this
      // round or after a reset, whose new cache may not have heard of the
      // removal. The cache matches the read's own records one by one, so one
      // leaves its answer only when it no longer matches; a record outside
      // them can leave a bounded window. A record the server left out stays
      // hidden the same way, and either returns once the cache shows its row;
      // one the server left out while the cache still had its row shows
      // that row, and is hidden once the cache drops it, unless a newer row
      // came first. A record that left this round's answer before a next
      // page brought it is hidden too while the cache leaves it out: once
      // the read has it the cache matches it as the read's own, and shows it
      // if it only left the window, its row or, without one, the direct copy.
      // A new round (a reset or owner change) decides each record hidden so
      // far again: it shows while the new cache matches it, as an arrival
      // does, and the catch-up asks the server for it once.
      const evidence = createMemo(
        (previous: CacheEvidence): CacheEvidence => {
          const read = pages();
          const round = resets();
          const sameRead = samePages(previous, read);
          const sameRound = sameRead && previous.round === round;
          const direct = view.directKeys();
          // A refresh supersedes what was known when its request went out;
          // a removal learned while it was out still holds.
          const { carried, thisRound, cacheRound } = carriedEvidence(
            previous,
            read,
            round,
            () => untrack(rereads).sentAt
          );
          const { taken, ...answered } = answeredSince(
            answers(),
            read,
            sameRead ? previous.answersTaken : 0
          );
          const held = rows();
          const current = held ? answer() : undefined;
          const seen = seenInAnswer(
            {
              shown: sameRound ? previous.shown : NO_KEYS,
              windowed: cacheRound ? previous.windowed : NO_KEYS,
              left: thisRound.left,
            },
            held && current ? { held, matched: current.keys } : undefined,
            direct
          );
          const next: CacheEvidence = {
            ...read,
            round,
            shown: seen.shown,
            windowed: seen.windowed,
            ...sortFound(
              carried,
              thisRound,
              { ...seen, ...answered },
              held,
              direct,
              refreshTick
            ),
            answersTaken: taken,
          };
          return sameRound && sameEvidence(previous, next) ? previous : next;
        },
        {
          landed: undefined,
          reread: -1,
          round: -1,
          shown: NO_KEYS,
          windowed: NO_KEYS,
          ...NO_EVIDENCE,
          answersTaken: 0,
        }
      );
      // The direct copies that must not show: removed by the cache, or left
      // out by the server.
      const hidden = createMemo(
        (): ReadonlySet<string> =>
          landedDirect() ? evidence().hidden : NO_KEYS,
        NO_KEYS,
        { equals: sameKeys }
      );
      // The server's copies of the records the last catch-up to ask for them
      // found, for these pages: a refresh that reads them again supersedes
      // them.
      const returnedCopies = createMemo(
        (): ReadonlyMap<string, GraphqlSoupItem> => {
          const current = answers();
          if (!current || !samePages(current, pages())) return NO_COPIES;
          const copies = Object.entries(current.keys).flatMap(
            ([key, { copy }]) => (copy ? [[key, copy] as const] : [])
          );
          return copies.length ? new Map(copies) : NO_COPIES;
        }
      );
      // Hidden keys a new round has yet to decide, which the catch-up asks for.
      const unproven = createMemo(
        (): ReadonlySet<string> =>
          landedDirect() ? evidence().unproven : NO_KEYS,
        NO_KEYS,
        { equals: sameKeys }
      );
      const lacking = createMemo(
        (): ReadonlySet<string> | undefined => {
          if (!landedDirect()) return NO_KEYS;
          const held = rows();
          if (!held) return;
          const excluded = hidden();
          const asked = unproven();
          const keys = [...view.directKeys()].filter(
            (key) => !held.has(key) && (!excluded.has(key) || asked.has(key))
          );
          return keys.length ? new Set(keys) : NO_KEYS;
        },
        NO_KEYS,
        { equals: sameKeys }
      );
      // The direct copies to show beside the cache's records: those it lacks,
      // or until it answers in this round, every one; none hidden.
      const directOnly = (): readonly string[] => {
        const excluded = hidden();
        return [...(lacking() ?? view.directKeys())].filter(
          (key) => !excluded.has(key)
        );
      };
      // One round per landed read's pages, scope and generation: the cache's
      // answer going stale and coming back within it reads nothing again.
      const target = createMemo(
        (): CatchUpRound | undefined => {
          const landed = landedDirect();
          const input = scope();
          // Each reset (a new generation or host) is a new round, and so is
          // each refresh that read the pages again.
          const round = resets();
          const reread = rereads().count;
          if (!landed || !input || !byId() || !canFetch()) return;
          return { landed, reread, input, round };
        },
        undefined,
        { equals: sameCatchUpRound }
      );
      // The records asked for in the latest round. A record whose read failed
      // is not asked for again in its round, even after the reader pauses
      // and resumes: the list stays unmaintained, so a write still rereads
      // it. One whose read the pause cancelled is asked for again.
      let asked: { round: CatchUpRound; keys: Set<string> } | undefined;
      const askedIn = (round: CatchUpRound) => {
        if (!asked || !sameCatchUpRound(asked.round, round))
          asked = { round, keys: new Set() };
        return asked.keys;
      };
      createEffect(
        on(target, (current) => {
          if (!current) return;
          const controller = new AbortController();
          onCleanup(() => controller.abort());
          const surfaceName = untrack(surface);
          const limit = Math.max(1, current.input.initial.limit ?? 1);
          // Later direct pages can show more records the cache lacks.
          const requested = askedIn(current);
          const send = () => {
            const missing = untrack(lacking);
            if (!missing?.size) return;
            const refs = (untrack(entities) ?? []).filter((entity) => {
              const key = soupEntityRefKey(entity);
              return (
                key !== undefined && missing.has(key) && !requested.has(key)
              );
            });
            const lookup = buildGraphqlEntitiesSoupInput(refs);
            if (!lookup?.initial) return;
            const keys = refs.flatMap((entity) => {
              const key = soupEntityRefKey(entity);
              return key ? [key] : [];
            });
            for (const key of keys) requested.add(key);
            let settled = false;
            controller.signal.addEventListener(
              'abort',
              () => {
                if (settled) return;
                for (const key of keys) requested.delete(key);
              },
              { once: true }
            );
            const reading = readLacking({
              parent: current.landed.span,
              surface: surfaceName,
              input: {
                initial: {
                  ...current.input.initial,
                  filters: lookup.initial.filters,
                },
              },
              records: refs.length,
              pages: Math.ceil(refs.length / limit),
              signal: controller.signal,
              read: view.read,
            });
            fireAndForget(
              recordAnswer(
                (async () => {
                  try {
                    return await reading;
                  } finally {
                    settled = true;
                  }
                })(),
                { landed: current.landed, reread: current.reread },
                keys,
                controller.signal
              ),
              'soup-by-id-catch-up'
            );
          };
          // Every open tab shares one cache engine: a hidden tab reads once
          // it shows again, what it lacks then.
          const deferral = createHiddenDeferral(send);
          onCleanup(deferral.dispose);
          createEffect(on(lacking, () => deferral.request()));
        })
      );
      return {
        lacking,
        withDirectKeys(keys, rows = []) {
          if (!landedDirect()) return keys;
          const excluded = hidden();
          if (!excluded.size) return [...keys, ...directOnly()];
          const held = new Set(rows.map((row) => unwrap(row).recordKey));
          return [
            ...keys.filter((key) => held.has(key) || !excluded.has(key)),
            ...directOnly(),
          ];
        },
        returnedRecords: () => {
          if (!landedDirect()) return [];
          const excluded = hidden();
          return [...returnedCopies()].flatMap(([key, copy]) =>
            excluded.has(key) ? [] : [copy]
          );
        },
        shownRecords(records) {
          if (!records || !landedDirect()) return records;
          const excluded = hidden();
          const copies = returnedCopies();
          if (!excluded.size && !copies.size) return records;
          return records.flatMap((record) => {
            const key = soupItemKey(record);
            if (excluded.has(key)) return [];
            const copy = copies.get(key);
            return copy && !(updatedAtMicros(copy) < updatedAtMicros(record))
              ? [copy]
              : [record];
          });
        },
      };
    },
  };
}
