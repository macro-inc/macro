import { isAiUsageLimitError } from '@app/lib/service-clients/ai-usage-limit';
import { useUserId } from '@core/context/user';
import { isTransientRequestError } from '@core/util/request-error';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { emailClient } from '@service-email/client';
import type {
  DraftReplyResponse,
  DraftReplySettings,
} from '@service-email/generated/schemas';
import {
  type QueryClient,
  type QueryKey,
  queryOptions,
  type SolidMutationOptions,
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

const SAVE_SETTINGS_KEY = ['email', 'draftReplySettings', 'save'] as const;

/** What the server last confirmed, kept across one view's queued saves. */
type SettingsSaves = { confirmed: DraftReplySettings | undefined };

/**
 * Replaces the settings optimistically. Saves run one at a time in the order
 * made, since each sends the whole settings, and only the last one pending
 * rolls back or reads the settings again: an earlier one doing so would show,
 * and let the next save send, a choice the person already changed. A failed
 * save goes back to what the server last confirmed, never to an earlier
 * save's choice it may not have stored.
 */
export function saveDraftReplySettingsOptions(
  client: QueryClient,
  userId: string | undefined,
  saves: SettingsSaves
): SolidMutationOptions<
  DraftReplySettings,
  Error,
  DraftReplySettings,
  { key: QueryKey }
> {
  const key = emailKeys.draftReplySettings(userId).queryKey;
  // Whether another settings save than the one at hand is pending.
  const otherSavePending = () =>
    client.isMutating({ mutationKey: [...SAVE_SETTINGS_KEY] }) > 1;

  return {
    mutationKey: [...SAVE_SETTINGS_KEY],
    scope: { id: 'email-draft-reply-settings' },
    mutationFn: async (settings) =>
      throwOnErr(async () => await emailClient.putDraftReplySettings(settings)),
    onMutate: async (settings) => {
      await client.cancelQueries({ queryKey: key });
      if (!otherSavePending())
        saves.confirmed = client.getQueryData<DraftReplySettings>(key);
      client.setQueryData<DraftReplySettings>(key, settings);
      return { key };
    },
    onSuccess: (_data, settings) => {
      saves.confirmed = settings;
    },
    onError: (_error, _settings, context) => {
      if (!context || saves.confirmed === undefined || otherSavePending())
        return;
      client.setQueryData(context.key, saves.confirmed);
    },
    onSettled: (_data, _error, _settings, context) => {
      if (!context || otherSavePending()) return;
      client.invalidateQueries({ queryKey: context.key });
    },
  };
}

/** Save the person's Draft reply settings; see `saveDraftReplySettingsOptions`. */
export function useSaveDraftReplySettingsMutation() {
  const userId = useUserId();
  const saves: SettingsSaves = { confirmed: undefined };
  return useMutation(() =>
    saveDraftReplySettingsOptions(queryClient, userId(), saves)
  );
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

const DRAFT_REPLY_MUTATION_KEY = ['email', 'draftReply'] as const;

/** Mutation-cache key for one thread's Draft reply, read for its writing state. */
function draftReplyMutationKey(threadId: string) {
  return [...DRAFT_REPLY_MUTATION_KEY, threadId] as const;
}

/**
 * Write a reply draft to the thread's latest message. One trace runs from
 * the click to the saved draft; the thread and its origins read again after,
 * so the reply box opens with it. The thread is the one given at the click,
 * even if the view has moved on by the time it settles.
 */
export function useDraftReplyMutation(threadId: Accessor<string>) {
  return useMutation(() => ({
    mutationKey: draftReplyMutationKey(threadId()),
    mutationFn: async (args: {
      threadId: string;
      refetchThread: () => Promise<unknown>;
    }) =>
      Telemetry.span('email.draft_reply', async (span) => {
        span.setAttr('email.thread_id', args.threadId);
        const result: DraftReplyResponse = await throwOnErr(
          async () => await emailClient.draftReply(args.threadId, span)
        );
        span.setAttr('email.draft_reply.outcome', result.outcome);
        await Promise.all([
          args.refetchThread(),
          queryClient.invalidateQueries({
            queryKey: emailKeys.draftReplyOrigins(args.threadId).queryKey,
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

const PENDING_DRAFT_REPLIES = {
  filters: {
    mutationKey: [...DRAFT_REPLY_MUTATION_KEY],
    status: 'pending' as const,
  },
  select: (mutation: { options: { mutationKey?: readonly unknown[] } }) =>
    mutation.options.mutationKey?.[DRAFT_REPLY_MUTATION_KEY.length],
};

/**
 * Whether a Draft reply is being written for the thread, from any view. It
 * reads every pending Draft reply and picks the current thread's, so a view
 * that changes thread follows it at once.
 */
export function useDraftReplyWriting(threadId: Accessor<string | undefined>) {
  const pending = useMutationState(() => PENDING_DRAFT_REPLIES);
  return () => {
    const thread = threadId();
    return !!thread && pending().includes(thread);
  };
}

/**
 * Record that the person opened a draft Macro wrote ahead of time. A dropped
 * request is tried again, so the draft doesn't wait behind Draft ready on the
 * next visit; a refusal is not.
 */
export function useMarkDraftReplyOpenedMutation() {
  return useMutation(() => ({
    mutationFn: async (args: { threadId: string; draftId: string }) =>
      throwOnErr(
        async () => await emailClient.markDraftReplyOpened(args.draftId)
      ),
    retry: (failures: number, error: Error) =>
      failures < 3 && isTransientRequestError(error),
    onSettled: (_data, _error, args) =>
      queryClient.invalidateQueries({
        queryKey: emailKeys.draftReplyOrigins(args.threadId).queryKey,
      }),
  }));
}
