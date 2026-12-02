import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { teammateWorkLogClient } from '@service-agent-harness/teammate-work-log';
import {
  infiniteQueryOptions,
  useInfiniteQuery,
  useMutation,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { teamAgentKeys } from './keys';

/** New rows are read again this often while the Activity pane shows. */
const WORK_LOG_POLL_MS = 60_000;

// Cached callbacks outlive the hooks; keep hook scope out of these closures.
function workLogQueryOptions(agentUserId: string) {
  return infiniteQueryOptions({
    queryKey: teamAgentKeys.workLog(agentUserId).queryKey,
    queryFn: async ({ pageParam }) => {
      const page = await teammateWorkLogClient.page(agentUserId, pageParam);
      // A harness without the work log yet answers 404: nothing to show.
      if (
        page.isErr() &&
        page.error.some((error) => error.code === 'NOT_FOUND')
      )
        return { entries: [], nextCursor: null };
      return throwOnErr(() => Promise.resolve(page));
    },
    initialPageParam: undefined as
      | { occurredAt: string; id: string }
      | undefined,
    getNextPageParam: (page) => page.nextCursor ?? undefined,
    refetchInterval: (query) =>
      thrownResultErrorHasCode(query.state.error, 'UNAUTHORIZED')
        ? false
        : WORK_LOG_POLL_MS,
  });
}

/** A teammate's work log, newest first, for people on its team. */
export function useTeammateWorkLogQuery(agentUserId: Accessor<string>) {
  return useInfiniteQuery(() => workLogQueryOptions(agentUserId()));
}

type RevertArgs = { agentUserId: string; selfChangeId: string };

async function requestRevert(args: RevertArgs) {
  await throwOnErr(() =>
    teammateWorkLogClient.requestRevert(args.agentUserId, args.selfChangeId)
  );
}

function rereadWorkLog(_result: unknown, args: RevertArgs) {
  // The request is a row of its own; the log shows it once read again.
  return queryClient.invalidateQueries({
    queryKey: teamAgentKeys.workLog(args.agentUserId).queryKey,
  });
}

/** Asks the teammate to undo one of its own changes; asking twice is one ask. */
export function useRequestRevertMutation() {
  return useMutation(() => ({
    mutationFn: requestRevert,
    onSuccess: rereadWorkLog,
  }));
}
