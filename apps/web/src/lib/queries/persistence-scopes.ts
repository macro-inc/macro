import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { hasLoginCookie } from '@core/util/cookies';
import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import { getOrCreateCacheScope } from '@graphql-cache/scope';
import { partialMatchKey, type QueryKey } from '@tanstack/query-core';
import { match, P } from 'ts-pattern';
import { authKeys } from './auth/keys';
import { hasCachedUserIdentity } from './auth/user-info-cache';
import { calendarKeys } from './calendar/keys';
import { channelKeys } from './channel/keys';
import type { PersistScope } from './persistence';
import {
  type AccountScopedStore,
  accountScopedStoreName,
} from './persistence/account-scoped-stores';
import {
  createPerQueryIDBStore,
  type StringKeyPrefix,
} from './persistence/per-query-idb';

/**
 * The REST channel list and channel activity reads earlier versions saved in
 * the channel store, under the account and before keys named one. No query
 * asks for them now, so nothing would ever expire them.
 */
const RETIRED_CHANNEL_QUERY_PREFIXES: readonly StringKeyPrefix[] = [
  ['channel', 'activity'],
  ['channel', 'listChannels'],
];

export function shouldPersistChannelQuery(queryKey: QueryKey): boolean {
  if (partialMatchKey(queryKey, channelKeys.mentions._def)) return true;
  // Legacy unscoped payloads and disabled (unknown-account) queries cannot
  // establish ownership, so neither is eligible for persistence.
  const prefix = channelKeys.directory._def;
  return (
    partialMatchKey(queryKey, prefix) &&
    queryKey.length === prefix.length + 1 &&
    typeof queryKey[prefix.length] === 'string' &&
    queryKey[prefix.length] !== ''
  );
}

/** Whether a calendar range (`CalendarOccurrenceQueryRange`) holds `now`. */
function rangeHolds(range: unknown, now: number): boolean {
  return match(range)
    .with(
      { start: P.string, end: P.string },
      ({ start, end }) => Date.parse(start) <= now && now < Date.parse(end)
    )
    .otherwise(() => false);
}

export function shouldPersistCalendarQuery(
  queryKey: QueryKey,
  now = Date.now()
): boolean {
  // Both keys name their account next; a read without one has no owner to
  // restore it for.
  const owned = (prefix: readonly unknown[]) =>
    partialMatchKey(queryKey, prefix) &&
    typeof queryKey[prefix.length] === 'string' &&
    queryKey[prefix.length] !== '';
  if (owned(calendarKeys.visibleCalendars._def)) return true;
  const occurrences = calendarKeys.occurrences._def;
  // Only the range around now, which a cold start opens on: every range the
  // pager had read, restored stale, would all be read again as it opens.
  return (
    owned(occurrences) && rangeHolds(queryKey[occurrences.length + 1], now)
  );
}

export function shouldPersistOwnUserNameQuery(queryKey: QueryKey): boolean {
  // Only a key naming its viewer has an owner to restore it for; the legacy
  // unscoped key and a disabled (unknown-account) query have none.
  const prefix = authKeys.userNameSelf._def;
  return (
    partialMatchKey(queryKey, prefix) &&
    typeof queryKey[prefix.length] === 'string' &&
    queryKey[prefix.length] !== ''
  );
}

export function createQueryPersistenceScopes(
  buster: string,
  // A failed durable logout wipe can rotate this shared scope before relaunch.
  accountScope: string = getOrCreateCacheScope()
): readonly PersistScope[] {
  const scopedKey = (store: AccountScopedStore) =>
    accountScopedStoreName(store, accountScope);
  const channels = createPerQueryIDBStore({ dbName: scopedKey('channels') });
  // By key range, so a launch with nothing left to delete reads no entry and
  // the restores queued behind it barely wait.
  fireAndForget(
    channels.removeKeyPrefixes(RETIRED_CHANNEL_QUERY_PREFIXES),
    'query-persistence'
  );

  return [
    {
      store: channels,
      maxAge: { value: 7, unit: 'd' },
      buster,
      shouldPersist: shouldPersistChannelQuery,
      shouldRestore: hasLoginCookie,
    },
    {
      // Email thread messages are no longer persisted. The scope stays listed
      // so logout still wipes what earlier versions saved here.
      store: createPerQueryIDBStore({ dbName: scopedKey('email-threads') }),
      maxAge: { value: 7, unit: 'd' },
      buster,
      shouldPersist: () => false,
      shouldRestore: () => false,
    },
    ...(isNativeMobilePlatform()
      ? [
          {
            // REST Soup list pages are no longer read or persisted. The scope
            // stays listed so logout still wipes what earlier versions saved
            // here.
            store: createPerQueryIDBStore({
              dbName: scopedKey('soup-list-queries'),
            }),
            maxAge: { value: 7, unit: 'd' },
            buster,
            shouldPersist: () => false,
            shouldRestore: () => false,
          } satisfies PersistScope,
          {
            // A cold start draws today's period, in its calendar colors,
            // before the cache engine can answer its first read.
            store: createPerQueryIDBStore({
              dbName: scopedKey('calendar'),
            }),
            maxAge: { value: 7, unit: 'd' },
            buster,
            shouldPersist: shouldPersistCalendarQuery,
            shouldRestore: hasLoginCookie,
            // Range keys move with the date: no later session asks again.
            outlivesQuery: true,
          } satisfies PersistScope,
        ]
      : []),
    // Native apps relaunch offline: without a restored identity every
    // account-gated view waits on a fetch that cannot succeed.
    ...(isTauri()
      ? [
          {
            store: createPerQueryIDBStore({
              dbName: scopedKey('user-info'),
            }),
            buster,
            shouldPersist: (queryKey: QueryKey) =>
              partialMatchKey(queryKey, authKeys.userInfo.queryKey),
            shouldRestore: hasLoginCookie,
            // Keep persisting logout to supersede the old identity, but never
            // hydrate that marker into a new login (which would clear its cookie).
            shouldRestoreData: hasCachedUserIdentity,
          } satisfies PersistScope,
          {
            // The viewer's own editable name: without it an offline relaunch
            // shows Account settings' name fields empty, as if unset.
            store: createPerQueryIDBStore({
              dbName: scopedKey('user-name-self'),
            }),
            maxAge: { value: 7, unit: 'd' },
            buster,
            shouldPersist: shouldPersistOwnUserNameQuery,
            shouldRestore: hasLoginCookie,
          } satisfies PersistScope,
        ]
      : []),
  ];
}
