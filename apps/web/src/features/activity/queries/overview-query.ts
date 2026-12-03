import { createUrqlQuery } from '@app/lib/urql-solid/create-urql-query';
import { throttle } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  MyActivityOverviewDocument,
  type MyActivityOverviewQuery,
  type MyActivityOverviewQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import { type Accessor, createMemo, onCleanup } from 'solid-js';
import { registerActivityRevalidator } from '../../../lib/queries/activity/push-registry';
import type { ActivityContext } from '../context/activity-context';
import type { ActivityOverview } from '../core/event';
import { decodeActivityOverview } from './decode';

function browserTimeZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
}

/** How long a run of the viewer's own pushes waits before one overview read. */
export const OVERVIEW_PUSH_THROTTLE_MS = 10_000;

/**
 * The viewer's activity overview: day counts and top entities of their own
 * activity. Of pushes, only the viewer's own events change it, and a run of
 * them reads it again once; a reconnect or an invalidation naming no events
 * (a write, an access change) reads it again at once.
 */
export function createMyActivityOverviewQuery(
  context: Pick<ActivityContext, 'graphql' | 'currentUserId'>,
  options: { enabled: Accessor<boolean> }
) {
  const client = createMemo(context.graphql);
  const result = createUrqlQuery<
    MyActivityOverviewQuery,
    MyActivityOverviewQueryVariables,
    ActivityOverview
  >(() => ({
    query: MyActivityOverviewDocument,
    client: client(),
    variables: {
      input: { timeZone: browserTimeZone() },
    },
    enabled: options.enabled(),
    requestPolicy: 'cache-and-network',
    keepPreviousData: true,
    select: (data) => decodeActivityOverview(data.user.activityOverview),
  }));
  const readAgain = async () => {
    if (options.enabled())
      await result.refetch({ requestPolicy: 'network-only' });
  };
  const readAgainSoon = throttle(
    () => fireAndForget(readAgain(), 'activity-overview'),
    OVERVIEW_PUSH_THROTTLE_MS
  );
  onCleanup(
    registerActivityRevalidator({
      client,
      refresh: (entities, events) => {
        if (entities === null || !events) return readAgain();
        const viewerId = context.currentUserId();
        if (events.some((event) => event.subjectId === viewerId))
          readAgainSoon();
      },
    })
  );
  return result;
}
