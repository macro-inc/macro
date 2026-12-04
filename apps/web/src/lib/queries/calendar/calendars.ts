import { useUserId } from '@core/context/user';
import { throwOnErr } from '@core/util/result';
import type { CacheHost } from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import { subscribeToVisibleCacheChanges } from '@queries/subscribe-to-visible-cache-changes';
import type { VisibleCalendar } from '@service-calendar/generated/schemas/visibleCalendar';
import { emailClient } from '@service-email/client';
import { CalendarsDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import {
  keepPreviousData,
  type QueryClient,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import { type Accessor, createEffect, onCleanup } from 'solid-js';
import { withinReadDeadline } from '../cache-read';
import { useGraphqlCalendarHost } from './graphql/flag';
import { mapVisibleCalendar } from './graphql/map';
import { CALENDAR_CACHE_CHANGES } from './graphql/range';
import { calendarCacheAnswered } from './graphql/readiness';
import { calendarKeys } from './keys';

export type { VisibleCalendar };

const CALENDAR_LIST_STALE_TIME = 5 * 60_000;

type VisibleCalendarsQueryKey =
  | ReturnType<typeof calendarKeys.visibleCalendars>['queryKey']
  | ReturnType<
      typeof calendarKeys.visibleCalendars
    >['_ctx']['graphql']['queryKey'];

type CalendarListReadContext = {
  client: QueryClient;
  queryKey: VisibleCalendarsQueryKey;
};

/**
 * Calendars visible to the viewer across connected and delegated inboxes,
 * primaries and writable calendars first — the order pickers present them in.
 */
export function useVisibleCalendarsQuery(
  options?: Accessor<{ enabled?: boolean }>
) {
  const cacheHost = useGraphqlCalendarHost();
  const activeQueryClient = useQueryClient();
  const userId = useUserId();

  createEffect(() => {
    const host = cacheHost();
    if (!host) return;
    const queryKey = calendarKeys.visibleCalendars(userId())._ctx.graphql
      .queryKey;
    onCleanup(
      subscribeToVisibleCacheChanges(
        host,
        () =>
          activeQueryClient.invalidateQueries(
            { queryKey },
            { cancelRefetch: false }
          ),
        CALENDAR_CACHE_CHANGES
      )
    );
  });

  return useQuery<
    VisibleCalendar[],
    Error,
    VisibleCalendar[],
    VisibleCalendarsQueryKey
  >(() => {
    const host = cacheHost();
    const account = userId();
    const enabled = account !== undefined && options?.().enabled !== false;
    return host
      ? cachedVisibleCalendarsQueryOptions(host, account, enabled)
      : visibleCalendarsQueryOptions(account, enabled);
  });
}

// Cached options outlive the hook. The host is the app-level cache service,
// not component state, so the factory may close over it.
function cachedVisibleCalendarsQueryOptions(
  host: CacheHost,
  userId: string | undefined,
  enabled: boolean
) {
  return {
    queryKey: calendarKeys.visibleCalendars(userId)._ctx.graphql.queryKey,
    queryFn: ({ client, queryKey }: CalendarListReadContext) =>
      readCalendarList(host, client.getQueryData(queryKey) !== undefined),
    // A list restored from the device is stamped 0 and must be read once.
    staleTime: (query: { state: { dataUpdatedAt: number } }) =>
      query.state.dataUpdatedAt === 0 ? 0 : Infinity,
    networkMode: 'offlineFirst' as const,
    enabled,
    placeholderData: keepPreviousData,
    reconcile: 'id' as const,
  };
}

function visibleCalendarsQueryOptions(
  userId: string | undefined,
  enabled: boolean
) {
  return {
    queryKey: calendarKeys.visibleCalendars(userId).queryKey,
    queryFn: listCalendars,
    staleTime: CALENDAR_LIST_STALE_TIME,
    refetchInterval: outlookCalendarRefetchInterval,
    enabled,
    placeholderData: keepPreviousData,
    // Polls return new objects for unchanged calendars. Without reconciling,
    // an open calendar picker rebuilds its rows and loses keyboard focus.
    reconcile: 'id' as const,
  };
}

function outlookCalendarRefetchInterval(query: {
  state: { data: VisibleCalendar[] | undefined };
}): number | false {
  return query.state.data?.some((calendar) => calendar.provider === 'outlook')
    ? 30_000
    : false;
}

async function listCalendars() {
  return (await throwOnErr(() => emailClient.listCalendars())).calendars;
}

/**
 * Reads the list from the cache. A read the page has no list for yet, or one
 * from a cache that has not answered a calendar read, gets the read deadline;
 * past it, or if its read fails, the list comes from REST. Until a list
 * arrives the week draws no events, so a stalled cache must not hold it.
 */
async function readCalendarList(host: CacheHost, shown: boolean) {
  if (shown && calendarCacheAnswered(host)) return readCachedCalendars();
  return Telemetry.span('calendar.read_list', async (span) => {
    span.setAttr('calendar.list.shown', shown);
    const cached = await withinReadDeadline(
      (async () => {
        try {
          return await readCachedCalendars();
        } catch {
          return 'not-ready' as const;
        }
      })()
    );
    if (cached !== 'not-ready' && cached !== 'deadline') {
      span.setAttr('calendar.list.source', 'cache');
      return cached;
    }
    span.setAttr('calendar.list.source', 'rest');
    span.setAttr(
      'calendar.list.reason',
      cached === 'deadline' ? 'deadline' : 'cache-error'
    );
    return listCalendars();
  });
}

/** Reads the calendar list from the cache, fetching it once when absent. */
async function readCachedCalendars() {
  const result = await getGraphqlSoupClient()
    .query(CalendarsDocument, {}, { requestPolicy: 'cache-first' })
    .toPromise();
  if (result.error) throw result.error;
  if (!result.data) throw new Error('Calendars returned no data');
  return result.data.user.calendars.map(mapVisibleCalendar);
}
