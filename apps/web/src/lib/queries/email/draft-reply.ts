import { isAiUsageLimitError } from '@app/lib/service-clients/ai-usage-limit';
import { useUserId } from '@core/context/user';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { emailClient } from '@service-email/client';
import type {
  DraftReplyResponse,
  DraftReplySettings,
} from '@service-email/generated/schemas';
import {
  queryOptions,
  useMutation,
  useMutationState,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { emailKeys } from './keys';

const draftReplySettingsOptions = (userId: string | undefined) =>
  queryOptions({
    queryKey: emailKeys.draftReplySettings(userId).queryKey,
    queryFn: async () =>
      throwOnErr(async () => await emailClient.getDraftReplySettings()),
    enabled: userId !== undefined,
  });

/** The person's Draft reply settings. */
export function useDraftReplySettingsQuery(enabled: Accessor<boolean>) {
  const userId = useUserId();
  return useQuery(() => ({
    ...draftReplySettingsOptions(userId()),
    enabled: enabled() && userId() !== undefined,
  }));
}

/** Replaces the settings optimistically and rolls back if the save fails. */
export function useSaveDraftReplySettingsMutation() {
  const userId = useUserId();
  return useMutation(() => ({
    mutationFn: async (settings: DraftReplySettings) =>
      throwOnErr(async () => await emailClient.putDraftReplySettings(settings)),
    onMutate: async (settings: DraftReplySettings) => {
      const key = emailKeys.draftReplySettings(userId()).queryKey;
      await queryClient.cancelQueries({ queryKey: key });
      const previous = queryClient.getQueryData<DraftReplySettings>(key);
      queryClient.setQueryData<DraftReplySettings>(key, settings);
      return { previous, key };
    },
    onError: (_error, _settings, context) => {
      if (context?.previous === undefined) return;
      queryClient.setQueryData(context.key, context.previous);
    },
    onSettled: (_data, _error, _settings, context) => {
      if (context) queryClient.invalidateQueries({ queryKey: context.key });
    },
  }));
}

const draftReplyOriginsOptions = (threadId: string, enabled: boolean) =>
  queryOptions({
    queryKey: emailKeys.draftReplyOrigins(threadId).queryKey,
    queryFn: async () =>
      throwOnErr(async () => await emailClient.draftReplyOrigins(threadId)),
    select: (data) => data.origins,
    enabled,
  });

/**
 * The reply drafts Macro wrote in a thread. Read once per open thread and
 * after a draft is written; it never polls.
 */
export function useDraftReplyOriginsQuery(
  threadId: Accessor<string | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(() =>
    draftReplyOriginsOptions(threadId() ?? '', enabled() && !!threadId())
  );
}

/** Mutation-cache key for one thread's Draft reply, read for its writing state. */
export function draftReplyMutationKey(threadId: string) {
  return ['email', 'draftReply', threadId] as const;
}

/**
 * Write a reply draft to the thread's latest message. One trace runs from
 * the click to the saved draft; the thread and its origins read again after,
 * so the reply box opens with it.
 */
export function useDraftReplyMutation(threadId: Accessor<string>) {
  return useMutation(() => ({
    mutationKey: draftReplyMutationKey(threadId()),
    mutationFn: async (args: { refetchThread: () => Promise<unknown> }) =>
      Telemetry.span('email.draft_reply', async (span) => {
        span.setAttr('email.thread_id', threadId());
        const result: DraftReplyResponse = await throwOnErr(
          async () => await emailClient.draftReply(threadId(), span)
        );
        span.setAttr('email.draft_reply.outcome', result.outcome);
        await Promise.all([
          args.refetchThread(),
          queryClient.invalidateQueries({
            queryKey: emailKeys.draftReplyOrigins(threadId()).queryKey,
          }),
        ]);
        return result;
      }),
  }));
}

/**
 * Whether a draft failed on the AI usage limit, which the app's usage-limit
 * dialog shows for every failed mutation.
 */
export function draftReplyHitUsageLimit(error: unknown): boolean {
  return (
    error instanceof ThrownResultError && error.errors.some(isAiUsageLimitError)
  );
}

/** Whether a Draft reply is being written for the thread, from any view. */
export function useDraftReplyWriting(threadId: Accessor<string | undefined>) {
  const pending = useMutationState(() => ({
    filters: {
      mutationKey: draftReplyMutationKey(threadId() ?? ''),
      status: 'pending' as const,
    },
  }));
  return () => !!threadId() && pending().length > 0;
}

/** Record that the person opened a draft Macro wrote ahead of time. */
export function useMarkDraftReplyOpenedMutation(threadId: Accessor<string>) {
  return useMutation(() => ({
    mutationFn: async (draftId: string) =>
      throwOnErr(async () => await emailClient.markDraftReplyOpened(draftId)),
    onSettled: () =>
      queryClient.invalidateQueries({
        queryKey: emailKeys.draftReplyOrigins(threadId()).queryKey,
      }),
  }));
}
