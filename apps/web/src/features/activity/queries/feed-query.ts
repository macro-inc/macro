import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { ActivityEventFieldsFragment } from '@service-storage/graphql/generated/graphql';
import {
  type ActivityFeedInput,
  MyActivityDocument,
  type MyActivityQuery,
  type MyActivityQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import { type Accessor, createMemo, createSignal, onCleanup } from 'solid-js';
import {
  type ActivityInvalidation,
  type PushedActivityEvents,
  registerActivityRevalidator,
} from '../../../lib/queries/activity/push-registry';
import type { ActivityContext } from '../context/activity-context';
import type { ActivityEvent, ActivityScope } from '../core/event';
import { decodeActivityEvent } from './decode';

/** Rows fetched per feed page. */
export const ACTIVITY_FEED_PAGE_LIMIT = 50;

/**
 * One page request for a feed. The viewer's own feed leaves `scope` out, so
 * it reads the same against servers that predate the team scope.
 */
function feedInput(
  scope: ActivityScope,
  cursor: string | null
): ActivityFeedInput {
  const page = { limit: ACTIVITY_FEED_PAGE_LIMIT, cursor };
  return scope === 'team' ? { ...page, scope: 'TEAM' } : page;
}

/** Actions the subject feed leaves out (`subject_feed` in `crates/search/feeds/activity`). */
const ACTIONS_OUTSIDE_SUBJECT_FEED = new Set(['appearance_changed']);

/** Whether the viewer's own feed lists a pushed event. */
function inOwnFeed(event: ActivityEventFieldsFragment, viewerId: string) {
  return (
    event.subjectId === viewerId &&
    !(
      event.action.__typename === 'GraphqlActivityUnknownAction' &&
      ACTIONS_OUTSIDE_SUBJECT_FEED.has(event.action.tag)
    )
  );
}

/** Newest first, as the feed orders: by time, then id. */
function newestFirst(a: ActivityEvent, b: ActivityEvent) {
  if (a.occurredAt !== b.occurredAt)
    return a.occurredAt < b.occurredAt ? 1 : -1;
  return a.id < b.id ? 1 : a.id > b.id ? -1 : 0;
}

/**
 * Infinite query over one activity feed, newest first: the authenticated
 * user's own, or their teammates' on items shared with the user. Pages chase
 * the server's opaque keyset cursor until it comes back null.
 *
 * Pushes: the viewer's own feed shows each pushed event of theirs on top
 * without a read; the team feed, whose membership only the server knows,
 * reads again for pushes about someone else. Both read again in full for a
 * reconnect or an invalidation that names no events (a write, an access
 * change).
 */
export function createMyActivityQuery(
  context: Pick<ActivityContext, 'graphql' | 'currentUserId'>,
  options: { scope: ActivityScope; enabled: Accessor<boolean> }
) {
  const client = createMemo(context.graphql);
  const [pushed, setPushed] = createSignal<readonly ActivityEvent[]>([]);
  // Pushed rows retain response content outside the query observer, including
  // merge names. Retire them with the same session as the loaded pages.
  onCleanup(cacheSessionGeneration.onChanged(() => setPushed([])));
  const result = createUrqlInfiniteQuery<
    MyActivityQuery,
    MyActivityQueryVariables,
    string | null,
    ActivityEvent[]
  >(() => ({
    query: MyActivityDocument,
    client: client(),
    initialPageParam: null,
    variables: (cursor) => ({ input: feedInput(options.scope, cursor) }),
    getNextPageParam: (lastPage) =>
      lastPage.user.activity.nextCursor ?? undefined,
    enabled: options.enabled(),
    requestPolicy: 'cache-and-network',
    keepPreviousData: true,
    select: ({ pages }) =>
      pages
        .flatMap((page) => page.user.activity.items)
        .map(decodeActivityEvent),
  }));
  const readOnce = async () => {
    if (!options.enabled()) return;
    const before = new Set(pushed().map(({ id }) => id));
    // A failed read keeps what is on top: it rejects before the filter.
    await result.refetch({ requestPolicy: 'network-only', throwOnError: true });
    // The read has every event shown on top before it, or the server
    // dropped it; an event pushed during the read stays on top.
    setPushed((current) => current.filter(({ id }) => !before.has(id)));
  };
  // A read asked for during another starts after it, so it never joins a read
  // from before an event it would then drop. Asks during one wait share it.
  let reading: Promise<void> | undefined;
  let queued: Promise<void> | undefined;
  const readAgain = (): Promise<void> => {
    if (queued) return queued;
    if (!reading) {
      reading = readOnce().finally(() => {
        reading = undefined;
      });
      return reading;
    }
    queued = reading
      .catch(() => undefined)
      .then(() => {
        queued = undefined;
        return readAgain();
      });
    return queued;
  };
  // A feed that is not reading takes no events: it reads the server once it
  // is enabled. One holding a page's worth reads again, which takes them in.
  const show = (events: readonly ActivityEventFieldsFragment[]) => {
    if (events.length === 0 || !options.enabled()) return;
    const known = new Set(pushed().map(({ id }) => id));
    const fresh = events
      .filter(({ id }) => !known.has(id))
      .map(decodeActivityEvent);
    if (fresh.length === 0) return;
    setPushed((current) => [...current, ...fresh].sort(newestFirst));
    if (pushed().length >= ACTIVITY_FEED_PAGE_LIMIT) return readAgain();
  };
  const refresh = (
    entities: ActivityInvalidation,
    events: PushedActivityEvents | undefined
  ) => {
    // A reconnect, or a change that names entities but no events (an access
    // change can hide rows already shown), reads the server again.
    if (entities === null || !events) return readAgain();
    const viewerId = context.currentUserId();
    if (options.scope === 'mine') {
      // Nothing but the viewer's own events enters their feed.
      return show(events.filter((event) => inOwnFeed(event, viewerId)));
    }
    if (events.some((event) => event.subjectId !== viewerId))
      return readAgain();
  };
  onCleanup(registerActivityRevalidator({ client, refresh }));
  const withPushed = (server: ActivityEvent[] | undefined) => {
    const top = pushed();
    if (server === undefined || top.length === 0) return server;
    const shown = new Set(server.map(({ id }) => id));
    const fresh = top.filter(({ id }) => !shown.has(id));
    return fresh.length === 0 ? server : [...fresh, ...server];
  };
  return new Proxy(result, {
    get: (target, key, receiver) =>
      key === 'data'
        ? withPushed(target.data)
        : Reflect.get(target, key, receiver),
  });
}
