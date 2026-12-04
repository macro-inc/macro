import { arrayEquals } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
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
import { MailReadStateFieldsFragmentDoc } from '../../service-clients/service-storage/graphql/generated/graphql';
import { subscribeToVisibleCacheChanges } from '../subscribe-to-visible-cache-changes';
import { soupEntityKey } from './graphql/entity-input';

/** The read state the normalized cache holds, by email thread id. */
export type SearchReadStates = ReadonlyMap<string, boolean>;

type ReadStateHost = Pick<
  CacheHost,
  'readRecordsByKeys' | 'onCacheChanged' | 'disabled'
>;

export const NO_SEARCH_READ_STATES: SearchReadStates = new Map();

const readStateSelection = selectRecords(MailReadStateFieldsFragmentDoc);
const EMAIL_BUCKETS = ['email'];
const KEYS_PER_READ = 500;

/**
 * A search result shows a thread's read state from when the search ran; the
 * cache's state, where the cache holds the thread, replaces it, as it does
 * for the rows of Mail's own lists.
 */
export function withCachedReadState<T extends EntityData>(
  entity: T,
  states: SearchReadStates
): T {
  const isRead = entity.type === 'email' ? states.get(entity.id) : undefined;
  if (isRead === undefined || !('isRead' in entity)) return entity;
  return entity.isRead === isRead ? entity : { ...entity, isRead };
}

/**
 * Keeps `setStates` on the cache's read state of the email threads among
 * `entities`, so opening a thread or marking it unread reaches a search's
 * rows without searching again. Call it under an owner.
 */
export function followSearchReadStates(
  host: ReadStateHost | undefined,
  entities: Accessor<readonly EntityData[] | undefined>,
  setStates: (states: SearchReadStates) => void
): void {
  if (!host || host.disabled) return;
  const threadIds = createMemo(
    () =>
      (entities() ?? []).flatMap((entity) =>
        entity.type === 'email' ? [entity.id] : []
      ),
    [],
    { equals: arrayEquals }
  );
  const listsThreads = createMemo(() => threadIds().length > 0);

  let shown = NO_SEARCH_READ_STATES;
  let latest = 0;
  const refresh = async () => {
    const run = ++latest;
    const ids = untrack(threadIds);
    const states =
      ids.length === 0
        ? NO_SEARCH_READ_STATES
        : await readThreadStates(host, ids);
    if (run !== latest || sameReadStates(states, shown)) return;
    shown = states;
    setStates(states);
  };

  createEffect(
    on(threadIds, () => fireAndForget(refresh(), 'soup-search-read-state'))
  );
  createEffect(() => {
    if (!listsThreads()) return;
    onCleanup(
      subscribeToVisibleCacheChanges(host, refresh, {
        searchBuckets: () => EMAIL_BUCKETS,
      })
    );
  });
}

async function readThreadStates(
  host: ReadStateHost,
  ids: readonly string[]
): Promise<SearchReadStates> {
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
      keys.slice(offset, offset + KEYS_PER_READ)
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
