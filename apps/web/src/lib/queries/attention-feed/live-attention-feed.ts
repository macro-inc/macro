import { fireAndForget } from '@core/util/fireAndForget';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { Client, OperationResult } from '@urql/core';
import { type Accessor, createEffect, on, onCleanup } from 'solid-js';
import {
  type AttentionFeedCachedQuery,
  writeAttentionFeedPatches,
} from './attention-feed-cache';
import type { AttentionFeedShape } from './attention-feed-types';
import {
  type AttentionFeedUpdates,
  subscribeToAttentionFeedUpdates,
} from './attention-feed-updates';

/** First delay before following a feed again after its live stream ended. */
export const ATTENTION_FEED_RESUBSCRIBE_DELAY_MS = 3_000;
/** Longest delay between attempts while the live stream keeps failing. */
export const ATTENTION_FEED_MAX_RESUBSCRIBE_DELAY_MS = 60_000;

/**
 * Longest a live change waits for the feed's page reads to be stored, or a
 * read waits for a change being written. A change that waited this long is
 * placed after the feed is read again; a read goes ahead, and is repeated once
 * the change is written.
 */
export const ATTENTION_FEED_PAGE_WRITE_WAIT_MS = 10_000;

type PageWritesState = {
  writing: Set<Promise<unknown>>;
  /**
   * Pages whose latest read was shown but not stored, by operation key, with
   * the number of that read.
   */
  unstored: Map<number, number>;
  /** How many page reads have been seen. */
  reads: number;
};

/** Records how a page read's cache write ended, once it has. */
async function settlePageWrite(
  state: PageWritesState,
  page: number,
  read: number,
  write: Promise<unknown>
) {
  try {
    // A write that failed, was refused, or was superseded ends without a
    // revision; the cache then still holds what the read replaced.
    const failed = (await write) === undefined;
    const marked = state.unstored.get(page);
    if (failed && (marked === undefined || marked < read))
      state.unstored.set(page, read);
    if (!failed && marked !== undefined && marked <= read)
      state.unstored.delete(page);
  } finally {
    state.writing.delete(write);
  }
}

async function settled(work: Promise<unknown>) {
  await work;
  return true;
}

/** Whether `work` settles within `ms`. */
async function settlesWithin(work: Promise<unknown>, ms: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      settled(work),
      new Promise<false>((resolve) => {
        timer = setTimeout(() => resolve(false), ms);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

/** Waits for every page write, also those that start meanwhile. */
async function drainPageWrites(state: PageWritesState) {
  const deadline = Date.now() + ATTENTION_FEED_PAGE_WRITE_WAIT_MS;
  while (state.writing.size > 0) {
    const all = Promise.all([...state.writing]);
    if (!(await settlesWithin(all, deadline - Date.now()))) return false;
  }
  return state.unstored.size === 0;
}

/** What a live feed needs of its page reads' cache writes. */
export type PageWrites = {
  /**
   * Whether every page read seen so far, and while waiting, is stored;
   * false when one is not, or they take longer than
   * `ATTENTION_FEED_PAGE_WRITE_WAIT_MS`.
   */
  stored(): Promise<boolean>;
  /** Numbers the page reads seen so far, for `forgetBefore`. */
  mark(): number;
  /** Forgets unstored pages read up to `mark`: the feed was read since. */
  forgetBefore(mark: number): void;
};

/**
 * The cache writes of a feed's page reads. The cache shows a read before it
 * has stored it, so a change placed in that gap, or after the write failed,
 * would read the page the read replaced and write it back over the read.
 * Give `observe` to the paged query's `onResult` and the rest to the live
 * feed's `pageWrites`.
 */
export function createPageWrites(): PageWrites & {
  observe(
    result: Pick<OperationResult, 'extensions' | 'operation' | 'data' | 'error'>
  ): void;
} {
  const state: PageWritesState = {
    writing: new Set(),
    unstored: new Map(),
    reads: 0,
  };
  return {
    observe(result) {
      // A failed read shows nothing new, so the cache still matches it.
      if (result.data == null) return;
      const page = result.operation.key;
      const read = ++state.reads;
      // A partial read is shown, but the cache never stores one.
      if (result.error) {
        state.unstored.set(page, read);
        return;
      }
      const metadata = normalizedCacheResultMetadata(result);
      if (metadata?.source !== 'live-network' || !metadata.persistence) return;
      // It never rejects.
      const write = metadata.persistence;
      state.writing.add(write);
      fireAndForget(
        settlePageWrite(state, page, read, write),
        'attention-feed'
      );
    },
    stored: () => drainPageWrites(state),
    mark: () => state.reads,
    forgetBefore(mark) {
      for (const [page, read] of state.unstored) {
        if (read <= mark) state.unstored.delete(page);
      }
    },
  };
}

/** Changes waiting to be placed, from one cache session. */
type PendingBatch<Patch> = {
  patches: Patch[];
  generation: string;
  /** Already put back once after page reads were not stored. */
  retried?: boolean;
};

/** The paged feed query a live feed writes changes into. */
export type LiveAttentionFeedQuery = {
  /** The cursor each loaded page was read from. */
  readonly data: { readonly cursors: readonly (string | null)[] } | undefined;
  readonly isFetching: boolean;
  /** Why the last read failed, if it did. */
  readonly error?: unknown;
  refetch(options: { requestPolicy: 'network-only' }): Promise<unknown>;
};

export type LiveAttentionFeedOptions<
  Page,
  Entry,
  Patch,
  Variables extends Record<string, unknown>,
  UpdateData,
  UpdateVariables extends Record<string, unknown>,
> = {
  client: Accessor<Client>;
  /** The normalized cache holding the feed's pages, when it is available. */
  cacheHost: Accessor<Pick<CacheHost, 'readQuery' | 'writeQuery'> | undefined>;
  enabled: Accessor<boolean>;
  shape: AttentionFeedShape<Page, Entry, Patch>;
  query: LiveAttentionFeedQuery;
  /** The cache writes of the query's page reads (`createPageWrites`). */
  pageWrites?: PageWrites;
  /** The cached page query and the variables of the page read at `cursor`. */
  pages: {
    cachedQuery: AttentionFeedCachedQuery;
    variables: (cursor: string | null) => Variables;
  };
  /** The live stream for the same feed; restarted when its variables change. */
  updates: AttentionFeedUpdates<UpdateData, Patch, UpdateVariables> & {
    variables: Accessor<UpdateVariables>;
  };
  /** Subscribes to transport reconnects, after which changes may be missed. */
  onReconnected?: (listener: () => void) => () => void;
  /** Sees each batch before it is placed, in arrival order. */
  onPatches?: (patches: readonly Patch[]) => void;
  /** Runs after each fresh read of the feed lands. */
  onRefetched?: () => void;
  /** Telemetry surface for detached work. */
  surface: string;
};

/**
 * Keeps a paged attention feed live. The server sends each change already
 * placed in the feed, and the change is written into the cached pages, so the
 * paged query shows it without a network read. The feed reads again only
 * when changes may have been missed.
 */
export function createLiveAttentionFeed<
  Page,
  Entry,
  Patch,
  Variables extends Record<string, unknown>,
  UpdateData,
  UpdateVariables extends Record<string, unknown>,
>(
  options: LiveAttentionFeedOptions<
    Page,
    Entry,
    Patch,
    Variables,
    UpdateData,
    UpdateVariables
  >
) {
  const { query, surface } = options;

  // A read requested while one runs is followed by one more, and resolves
  // only once that one has landed.
  let reading: Promise<void> | undefined;
  let readAgain = false;
  // The batch being written. It read the pages before writing them back, so
  // a read that lands meanwhile would be overwritten with what it replaced.
  let writing: Promise<void> | undefined;
  // Whether the last read landed, rather than failed.
  let landed = false;
  // Whether a read went ahead of a batch still being written, which can then
  // write back pages from before that read.
  let overtaken = false;
  const readUntilCurrent = async () => {
    landed = false;
    const mark = options.pageWrites?.mark();
    try {
      do {
        readAgain = false;
        // A cache that stopped answering must not hold the read for good.
        if (
          writing &&
          !(await settlesWithin(writing, ATTENTION_FEED_PAGE_WRITE_WAIT_MS))
        ) {
          overtaken = true;
        }
        await query.refetch({ requestPolicy: 'network-only' });
        options.onRefetched?.();
      } while (readAgain);
      // A read cut short by a change of filter left the old pages up.
      landed = query.error == null && !query.isFetching;
      if (landed && mark !== undefined) options.pageWrites?.forgetBefore(mark);
    } catch (error) {
      console.warn('Attention feed refresh failed', error);
    } finally {
      reading = undefined;
      fireAndForget(writePending(), surface);
    }
  };
  const refetch = (): Promise<void> => {
    if (reading) {
      readAgain = true;
      return reading;
    }
    reading = readUntilCurrent();
    return reading;
  };
  /** Reads the feed again; true when the read landed rather than failed. */
  const refetchLanded = async (): Promise<boolean> => {
    await refetch();
    return landed;
  };

  // Batches are written in arrival order, and only between page reads, so a
  // read that started before a batch cannot land over it, and a read waits
  // for a batch being written, which cannot land over the read.
  let pending: PendingBatch<Patch>[] = [];
  // Counts each time the pending batches were dropped (a new cache session, or
  // the stream restarting for other variables): a batch written meanwhile
  // belongs to what was dropped.
  let resets = 0;
  const dropPending = () => {
    pending = [];
    resets++;
  };
  createEffect(on(() => cacheSessionGeneration.state().epoch, dropPending));
  const loadedPages = () => [...(query.data?.cursors ?? [])];
  const samePages = (
    a: readonly (string | null)[],
    b: readonly (string | null)[]
  ) => a.length === b.length && a.every((cursor, index) => cursor === b[index]);
  const writeBatch = async (
    host: Pick<CacheHost, 'readQuery' | 'writeQuery'>,
    batch: PendingBatch<Patch>
  ) => {
    const started = resets;
    try {
      // A page read that just landed is registered by the query's `onResult`,
      // which runs right after the read is shown, and so after this started.
      await Promise.resolve();
      const stored = (await options.pageWrites?.stored()) ?? true;
      if (resets !== started) return;
      // Placing it now could write a page over a read the cache has not
      // stored. Read again, then place it once on what that read brought,
      // which can come from a replica that lacks it.
      if (!stored) {
        if (!batch.retried) pending.unshift({ ...batch, retried: true });
        fireAndForget(refetch(), surface);
        return;
      }
      const pages = loadedPages();
      const placed = await writeAttentionFeedPatches(
        options.shape,
        host,
        options.pages.cachedQuery,
        pages.map((cursor) => options.pages.variables(cursor)),
        batch.patches,
        batch.generation
      );
      if (!placed) {
        fireAndForget(refetch(), surface);
        return;
      }
      // A page loading meanwhile was read without the batch and may still
      // hold what it removes: place it again once that page has landed.
      const loading = query.isFetching || !samePages(pages, loadedPages());
      if (loading && resets === started) {
        pending.unshift(batch);
      }
    } catch (error) {
      console.warn('Attention feed update failed', error);
      fireAndForget(refetch(), surface);
    }
  };
  async function writePending(): Promise<void> {
    if (writing || reading || pending.length === 0 || query.isFetching) return;
    const host = options.cacheHost();
    const batch = pending.shift();
    if (!batch) return;
    // Without the cache there are no pages to place changes in.
    if (!host) {
      fireAndForget(refetch(), surface);
      return;
    }
    writing = writeBatch(host, batch);
    try {
      await writing;
    } finally {
      writing = undefined;
    }
    // Read again over what the late batch wrote back; the read places the
    // rest once it lands.
    if (overtaken) {
      overtaken = false;
      fireAndForget(refetch(), surface);
      return;
    }
    await writePending();
  }
  createEffect(
    on(
      () => query.isFetching,
      (fetching) => {
        if (!fetching) fireAndForget(writePending(), surface);
      }
    )
  );

  const applyPatches = (patches: readonly Patch[], generation: string) => {
    if (!cacheSessionGeneration.isCurrent(generation)) {
      fireAndForget(refetch(), surface);
      return;
    }
    options.onPatches?.(patches);
    const previous = pending.at(-1);
    if (previous?.generation === generation && !previous.retried)
      previous.patches.push(...patches);
    else pending.push({ patches: [...patches], generation });
    fireAndForget(writePending(), surface);
  };

  // The live stream is an external system: follow it while the feed is
  // enabled, and again with each new client or set of variables.
  createEffect(() => {
    if (!options.enabled()) return;
    const client = options.client();
    const variables = options.updates.variables();
    let disposed = false;
    let retry: ReturnType<typeof setTimeout> | undefined;
    let delay = ATTENTION_FEED_RESUBSCRIBE_DELAY_MS;
    let unsubscribe = () => {};
    const follow = () => {
      unsubscribe = subscribeToAttentionFeedUpdates(
        client,
        options.updates,
        variables,
        {
          patches: (patches, generation) => {
            delay = ATTENTION_FEED_RESUBSCRIBE_DELAY_MS;
            applyPatches(patches, generation);
          },
          interrupted: () => {
            if (disposed) return;
            retry = setTimeout(() => {
              if (disposed) return;
              follow();
              // Changes made while the stream was down are only in a read.
              fireAndForget(refetch(), surface);
            }, delay);
            delay = Math.min(
              delay * 2,
              ATTENTION_FEED_MAX_RESUBSCRIBE_DELAY_MS
            );
          },
        }
      );
    };
    follow();
    const stopReconnects = options.onReconnected?.(() =>
      fireAndForget(refetch(), surface)
    );
    onCleanup(() => {
      disposed = true;
      dropPending();
      if (retry !== undefined) clearTimeout(retry);
      unsubscribe();
      stopReconnects?.();
    });
  });

  return { refetch, refetchLanded, applyPatches };
}
