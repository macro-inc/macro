import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  entityMessagesClient,
  type MessageCursor,
  type MessageListItem,
  type MessageParent,
  type MessageThread,
  type PostMessage,
} from '@service-storage/messages';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import { type Accessor, createEffect } from 'solid-js';
import { queryClient } from '../client';
import { queryReadyGate } from '../gate';
import {
  newMessageId,
  useDeleteMessageMutation,
  useDeleteThreadMutation,
  usePatchThreadMutation,
  useSendMessageMutation,
} from './mutations';
import { fetchMessageThread } from './thread-replies';
import {
  getMessageTimelineQueryKey,
  type MessageTimelineData,
  useMessageTimelineQuery,
} from './timeline';
import {
  resolveMessageLinkInThreads,
  resolveTimelineMessageLink,
  timelineMessages,
} from './timeline-entries';

/** Positioning annotations needs every root, but never fetches every root's replies. */
export function useMessageRootsQuery(parent: Accessor<MessageParent>) {
  const query = useMessageTimelineQuery(parent, () => null);
  createEffect(() => {
    if (
      query.isSuccess &&
      query.hasNextPage &&
      !query.isFetching &&
      !query.isFetchNextPageError
    )
      fireAndForget(query.fetchNextPage(), 'document-messages');
  });
  return {
    get data() {
      // Loaded roots stay through a failed background refetch; only a query
      // that has never answered has none.
      return queryReadyGate(query)
        ? query.data.pages.flatMap(timelineMessages)
        : [];
    },
    /**
     * Whether the roots have ever loaded, even to none. Stays true through a
     * failed background refetch, unlike `isSuccess`.
     */
    get hasData() {
      return queryReadyGate(query);
    },
    get isSuccess() {
      return query.isSuccess;
    },
    get isPending() {
      return query.isPending;
    },
    get isError() {
      return query.isError;
    },
    refetch: query.refetch,
  };
}

/** Every full thread for a document — copy/export needs whole discussions, not the timeline's bounded reply previews. */
export async function fetchDocumentThreads(
  parent: MessageParent
): Promise<MessageThread[]> {
  const threads: MessageThread[] = [];
  let cursor: MessageCursor | null | undefined;
  do {
    const page = await entityMessagesClient.list(parent, {
      anchored: false,
      limit: 100,
      cursor: cursor ?? undefined,
    });
    for (const root of page.items) {
      threads.push(await fetchMessageThread(parent, root.id));
    }
    cursor = page.next_cursor;
  } while (cursor);
  return threads;
}

/** Bind the shared mutations to an annotation editor's parent. */
export function useMessageActions(parent: Accessor<MessageParent>) {
  const userId = useUserId();
  const send = useSendMessageMutation();
  const remove = useDeleteMessageMutation();
  const patchThread = usePatchThreadMutation();
  const removeThread = useDeleteThreadMutation();
  return {
    post: (message: PostMessage) => {
      const senderId = userId();
      if (!senderId) throw new Error('Sign in to comment');
      return send.mutateAsync({
        parent: parent(),
        message,
        senderId,
        optimisticId: newMessageId(),
      });
    },
    delete: (id: string) =>
      remove.mutateAsync({ parent: parent(), messageID: id }),
    resolve: (rootId: string, resolved: boolean) =>
      patchThread.mutateAsync({
        parent: parent(),
        rootId,
        patch: { resolved },
      }),
    deleteThread: (rootId: string) =>
      removeThread.mutateAsync({ parent: parent(), rootId }),
  };
}

// Cached callbacks outlive the hook; only plain request values enter here.
function messageLinkQueryOptions(
  parent: MessageParent,
  target: string | null | undefined
) {
  return queryOptions({
    queryKey: ['historical-comment-link', parent.type, parent.id, target],
    enabled: !!target,
    queryFn: () =>
      /^\d+$/.test(target!)
        ? entityMessagesClient.legacyLink(parent, target!)
        : entityMessagesClient.get(parent, target!),
  });
}

function readLatestTimelinePages(parent: MessageParent) {
  return queryClient.getQueryData<MessageTimelineData>(
    getMessageTimelineQueryKey(parent, null)
  )?.pages;
}

/** Resolve copied links, falling back to the root when the linked reply was deleted. */
export function useMessageLink(
  parent: Accessor<MessageParent>,
  target: Accessor<string | null | undefined>,
  loadedThreads?: Accessor<readonly MessageListItem[] | undefined>
) {
  const legacy = useQuery(() => messageLinkQueryOptions(parent(), target()));
  const cached = () => {
    const id = target();
    return (
      resolveMessageLinkInThreads(loadedThreads?.(), id) ??
      resolveTimelineMessageLink(readLatestTimelinePages(parent()), id)
    );
  };
  const loadedMessage = () =>
    queryReadyGate(legacy) ? legacy.data : undefined;
  return {
    error: () => legacy.error,
    refetch: legacy.refetch,
    latestPages: () => readLatestTimelinePages(parent()),
    messageId: () => {
      const id = target();
      if (!id) return null;
      const message = loadedMessage();
      if (message) {
        return message.deleted_at
          ? (message.thread_id ?? message.id)
          : message.id;
      }
      const fromTimeline = cached();
      if (fromTimeline) return fromTimeline.messageId;
      return /^\d+$/.test(id) ? null : id;
    },
    rootId: () => {
      const message = loadedMessage();
      if (message) {
        return message.thread_id ?? message.id;
      }
      return cached()?.rootId ?? null;
    },
    /** True once the link is known to be a root, a reply, or nothing loadable. */
    resolved: () =>
      !target() ||
      Boolean(loadedMessage()) ||
      legacy.isError ||
      Boolean(cached()),
  };
}
