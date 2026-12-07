import { usePaneLive } from '@components/app/split-layout/pane-activity';
import { fireAndForget } from '@core/util/fireAndForget';
import type { QueryKey } from '@tanstack/solid-query';
import { type Accessor, createEffect, on, untrack } from 'solid-js';
import { queryClient } from './client';

/**
 * Whether a view's poll may run: false in a background desktop tab
 * (`usePaneLive`). Turn the query's `refetchInterval` off while false; when
 * the tab shows again, the query (if enabled) refetches at once instead of
 * a full interval later.
 */
export function usePanePoll(queryKey: Accessor<QueryKey>): Accessor<boolean> {
  const live = usePaneLive();
  createEffect(
    on(live, (isLive, wasLive) => {
      if (!isLive || wasLive !== false) return;
      fireAndForget(
        queryClient.invalidateQueries({
          queryKey: untrack(queryKey),
          exact: true,
          refetchType: 'active',
        }),
        'pane-poll'
      );
    })
  );
  return live;
}
