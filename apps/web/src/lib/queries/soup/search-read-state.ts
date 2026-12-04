import { arrayEquals } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { Telemetry } from '@macro-inc/observability';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import {
  readRecordsByKeys,
  selectRecords,
} from '../../graphql-cache/exchange/record-selection';
import type { CacheHost } from '../../graphql-cache/host/types';
import { CacheUnavailableError } from '../../graphql-cache/host/worker-host';
import type { RecordReadPriority } from '../../graphql-cache/protocol';
import { MailReadStateFieldsFragmentDoc } from '../../service-clients/service-storage/graphql/generated/graphql';
import { subscribeToVisibleCacheChanges } from '../subscribe-to-visible-cache-changes';
import { soupEntityKey } from './graphql/entity-input';

/** The read state the normalized cache holds, by email thread id. */
export type SearchReadStates = ReadonlyMap<string, boolean>;

/**
 * The read state the cache held for a search page's threads when the page
 * arrived, by thread id; absent when the cache could not say.
 */
export type ReadStatesAtFetch = Readonly<Record<string, boolean>>;

type ReadStateHost = Pick<
  CacheHost,
  'readRecordsByKeys' | 'onCacheChanged' | 'disabled' | 'isReady'
>;

export const NO_SEARCH_READ_STATES: SearchReadStates = new Map();

const readStateSelection = selectRecords(MailReadStateFieldsFragmentDoc);
const EMAIL_BUCKETS = ['email'];
const KEYS_PER_READ = 500;

/**
 * Records the cache's read state of a search page's threads as the page
 * arrives. The search service writes nothing to the cache, so a thread the
 * cache holds an older state of keeps the page's state until the cache's
 * changes.
 */
export async function readStatesAtFetch(
  host: ReadStateHost | undefined,
  results: readonly UnifiedSearchResponseItem[]
): Promise<ReadStatesAtFetch | undefined> {
  if (!host || host.disabled || host.isReady?.() === false) return undefined;
  const ids = results.flatMap((result) =>
    result.type === 'email' ? [result.thread_id] : []
  );
  if (ids.length === 0) return {};
  try {
    return Object.fromEntries(
      await readThreadStates(host, ids, 'typed-search')
    );
  } catch (error) {
    // The search shows its own states without them.
    if (!(error instanceof CacheUnavailableError))
      Telemetry.error(error, { surface: 'soup-search-read-state' });
    return undefined;
  }
}

/**
 * A search page shows a thread's read state from when the search ran. Where
 * the cache's state of a thread has changed since, as opening it or marking
 * it unread changes it, the cache's state replaces the page's.
 */
export function withCachedReadStates<T extends EntityData>(
  rows: T[],
  atFetch: ReadStatesAtFetch | undefined,
  states: SearchReadStates
): T[] {
  if (states.size === 0) return rows;
  return rows.map((row) => {
    const isRead = row.type === 'email' ? states.get(row.id) : undefined;
    if (isRead === undefined || !('isRead' in row)) return row;
    if (atFetch && Object.hasOwn(atFetch, row.id) && atFetch[row.id] === isRead)
      return row;
    return row.isRead === isRead ? row : { ...row, isRead };
  });
}

/**
 * Keeps `setStates` on the cache's read state of the email threads among
 * `entities`, read again on each change to the cache's mail. Call it under an
 * owner.
 */
export function followSearchReadStates(
  host: Accessor<ReadStateHost | undefined>,
  entities: Accessor<readonly EntityData[] | undefined>,
  setStates: (states: SearchReadStates) => void
): void {
  const threadIds = createMemo(
    () =>
      (entities() ?? []).flatMap((entity) =>
        entity.type === 'email' ? [entity.id] : []
      ),
    [],
    { equals: arrayEquals }
  );
  const source = createMemo(() =>
    threadIds().length > 0 ? host() : undefined
  );

  createEffect(() => {
    const current = source();
    if (!current) return;
    let shown = NO_SEARCH_READ_STATES;
    let latest = 0;
    const show = (states: SearchReadStates) => {
      if (sameReadStates(states, shown)) return;
      shown = states;
      setStates(states);
    };
    const refresh = async () => {
      const run = ++latest;
      const ids = untrack(threadIds);
      let states = NO_SEARCH_READ_STATES;
      try {
        if (!current.disabled) states = await readThreadStates(current, ids);
      } catch (error) {
        if (run === latest) show(NO_SEARCH_READ_STATES);
        if (error instanceof CacheUnavailableError) return;
        throw error;
      }
      if (run === latest) show(states);
    };

    createEffect(
      on(threadIds, () => fireAndForget(refresh(), 'soup-search-read-state'))
    );
    onCleanup(
      subscribeToVisibleCacheChanges(current, refresh, {
        searchBuckets: () => EMAIL_BUCKETS,
      })
    );
    onCleanup(() => {
      latest += 1;
      show(NO_SEARCH_READ_STATES);
    });
  });
}

async function readThreadStates(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  ids: readonly string[],
  priority?: RecordReadPriority
): Promise<Map<string, boolean>> {
  const idsByKey = new Map(
    ids.flatMap((id) => {
      const key = soupEntityKey({ type: 'email', id });
      return key ? [[key, id] as const] : [];
    })
  );
  const keys = [...idsByKey.keys()];
  const states = new Map<string, boolean>();
  for (let offset = 0; offset < keys.length; offset += KEYS_PER_READ) {
    const { records } = await readRecordsByKeys<{ isRead?: boolean }>(
      host,
      readStateSelection,
      keys.slice(offset, offset + KEYS_PER_READ),
      priority ? { priority } : {}
    );
    for (const { recordKey, record } of records) {
      const id = idsByKey.get(recordKey);
      if (id !== undefined && typeof record.isRead === 'boolean')
        states.set(id, record.isRead);
    }
  }
  return states;
}

function sameReadStates(a: SearchReadStates, b: SearchReadStates): boolean {
  if (a.size !== b.size) return false;
  for (const [id, isRead] of a) if (b.get(id) !== isRead) return false;
  return true;
}
