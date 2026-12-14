import { useUserId } from '@core/context/user';
import { throwOnErr } from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import { emailClient } from '@service-email/client';
import type {
  MessageReadReceipt,
  ReadReceiptCursor,
  ReadReceiptEventPage,
  RecentReadReceiptPage,
  ThreadReadReceipts,
} from '@service-email/generated/schemas';
import {
  infiniteQueryOptions,
  useInfiniteQuery,
  useMutation,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { emailKeys } from './keys';

/** The viewer's tracked sent messages in one thread, keyed by message id. */
export type ReadReceiptsByMessage = Record<string, MessageReadReceipt>;

const REFRESH_INTERVAL = 60_000;

export function useRecordReadReceipt() {
  return useMutation(() => ({
    mutationFn: (input: {
      threadId: string;
      messageId: string;
      parentSpan: Span;
    }) =>
      throwOnErr(() =>
        emailClient.recordMessageReadReceipt(
          input.threadId,
          input.messageId,
          input.parentSpan
        )
      ),
    retry: 0,
  }));
}

function byMessage({ receipts }: ThreadReadReceipts): ReadReceiptsByMessage {
  return Object.fromEntries(receipts.map((r) => [r.message_id, r]));
}

function threadReadReceiptsQueryOptions(
  userId: string | undefined,
  threadId: string,
  enabled: boolean
) {
  return {
    queryKey: emailKeys.threadReadReceipts(userId, threadId).queryKey,
    queryFn: () =>
      throwOnErr(() => emailClient.getThreadReadReceipts(threadId)),
    select: byMessage,
    reconcile: 'id',
    enabled: enabled && !!userId,
    staleTime: REFRESH_INTERVAL,
    refetchInterval: REFRESH_INTERVAL,
    refetchOnWindowFocus: true,
  };
}

/** Polls while the thread is open; recipients' opens arrive asynchronously. */
export function useThreadReadReceiptsQuery(
  threadId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  const userId = useUserId();
  return useQuery(() =>
    threadReadReceiptsQueryOptions(userId(), threadId(), enabled())
  );
}

function messageEventsOptions(
  userId: string | undefined,
  threadId: string,
  messageId: string,
  enabled: boolean
) {
  return infiniteQueryOptions({
    queryKey: emailKeys.messageReadReceiptEvents(userId, threadId, messageId)
      .queryKey,
    enabled: enabled && !!userId,
    reconcile: 'id',
    initialPageParam: undefined as ReadReceiptCursor | undefined,
    queryFn: ({ pageParam }) =>
      throwOnErr(() =>
        emailClient.getMessageReadReceiptEvents(threadId, messageId, pageParam)
      ),
    getNextPageParam: (page: ReadReceiptEventPage) =>
      page.next_cursor ?? undefined,
    staleTime: REFRESH_INTERVAL,
    refetchInterval: REFRESH_INTERVAL,
  });
}

export function useMessageReadReceiptEvents(
  threadId: Accessor<string>,
  messageId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  const userId = useUserId();
  return useInfiniteQuery(() =>
    messageEventsOptions(userId(), threadId(), messageId(), enabled())
  );
}

function recentEventsOptions(
  userId: string | undefined,
  linkIds: string[],
  enabled: boolean
) {
  const selected = [...linkIds].sort();
  return infiniteQueryOptions({
    queryKey: emailKeys.recentReadReceipts(userId, selected).queryKey,
    enabled: enabled && !!userId && selected.length > 0,
    reconcile: 'id',
    initialPageParam: undefined as ReadReceiptCursor | undefined,
    queryFn: ({ pageParam }) =>
      throwOnErr(() => emailClient.getRecentReadReceipts(selected, pageParam)),
    getNextPageParam: (page: RecentReadReceiptPage) =>
      page.next_cursor ?? undefined,
    staleTime: REFRESH_INTERVAL,
    refetchInterval: REFRESH_INTERVAL,
    refetchOnWindowFocus: true,
  });
}

export function useRecentReadReceipts(
  userId: Accessor<string | undefined>,
  linkIds: Accessor<string[]>,
  enabled: Accessor<boolean>
) {
  return useInfiniteQuery(() =>
    recentEventsOptions(userId(), linkIds(), enabled())
  );
}
