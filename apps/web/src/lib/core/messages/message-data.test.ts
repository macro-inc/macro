import { queryReadyGate } from '@queries/gate';
import {
  resolveTimelineMessageLink,
  resolveUnanchoredDiscussionTarget,
  timelineMessages,
} from '@queries/messages/timeline-entries';
import type {
  Message,
  MessageListItem,
  MessageParent,
  MessageTimelinePage,
} from '@service-storage/messages';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createConversationTimelineWindow } from './comment-link';
import { messageToMessageData } from './message-data';

const message: Message = {
  id: 'reply',
  parent: { type: 'document', id: 'doc' },
  thread_id: 'root',
  sender_id: 'bot|00000000-0000-0000-0000-000000000001',
  triggered_by: 'macro|user@example.com',
  bot_profile: { name: 'Researcher', avatar_url: null },
  imported_author: null,
  content: 'Answer',
  mentions: [],
  attachments: [],
  reactions: [],
  created_at: '2026-09-07T00:00:00Z',
  updated_at: '2026-09-07T00:02:00Z',
  edited_at: null,
  deleted_at: null,
};
it('does not treat reaction activity as a content edit in either message surface', () => {
  expect(messageToMessageData(message).edited_at).toBeNull();
});
it('preserves the actual edit time, thread, and bot attribution', () => {
  const edited = { ...message, edited_at: '2026-09-07T00:01:00Z' };
  expect(messageToMessageData(edited)).toMatchObject({
    edited_at: edited.edited_at,
    thread_id: 'root',
    parent: edited.parent,
    sender: { name: 'Researcher', triggered_by: message.triggered_by },
  });
});

it('keeps historical imported attribution in linked conversation rendering', () => {
  const imported = { ...message, imported_author: { name: 'Original author' } };
  expect(messageToMessageData(imported)).toMatchObject({
    parent: imported.parent,
    imported_author: imported.imported_author,
  });
});

describe('createConversationTimelineWindow', () => {
  const docParent: MessageParent = { type: 'document', id: 'doc-1' };

  function rootItem(
    id: string,
    options: {
      anchor?: MessageListItem['state']['anchor'];
      replies?: Message[];
    } = {}
  ): MessageListItem {
    return {
      id,
      parent: docParent,
      sender_id: 'user-1',
      content: `Comment ${id}`,
      mentions: [],
      attachments: [],
      reactions: [],
      created_at: '2026-09-10T00:00:00Z',
      updated_at: '2026-09-10T00:00:00Z',
      state: {
        root_id: id,
        user_id: 'user-1',
        resolved: false,
        anchor: options.anchor ?? null,
        created_at: '2026-09-10T00:00:00Z',
        updated_at: '2026-09-10T00:00:00Z',
      },
      thread: {
        preview: options.replies ?? [],
        reply_count: options.replies?.length ?? 0,
        latest_reply_at: options.replies?.at(-1)?.created_at ?? null,
      },
    };
  }

  function timelinePage(items: MessageListItem[]): MessageTimelinePage {
    return {
      entries: items.map((item) => ({ type: 'message', message: item })),
      next_cursor: null,
      previous_cursor: null,
    };
  }

  function mountSimulatedDiscussion(initialUrlCommentId: string | null) {
    const [urlCommentId, setUrlCommentId] = createSignal<string | null>(
      initialUrlCommentId
    );
    const [latestPages, setLatestPages] = createSignal<
      MessageTimelinePage[] | undefined
    >(undefined);
    const [aroundPagesByRoot, setAroundPagesByRoot] = createSignal<
      Record<string, MessageTimelinePage[]>
    >({});
    const [resolvedItems, setResolvedItems] = createSignal<
      Record<string, { rootId: string; messageId: string }>
    >({});
    const aroundRequests: (string | null)[] = [];
    const loadingTransitions: boolean[] = [];

    let dispose!: () => void;
    let state!: {
      discussionTarget: () => string | null;
      loading: () => boolean;
      loadAround: () => string | null;
      visibleRootIds: () => string[];
      highlightedRootId: () => string | null;
      highlightedMessageId: () => string | null | undefined;
    };

    createRoot((cleanup) => {
      dispose = cleanup;
      const useSimulatedLink = (
        _parent: () => MessageParent,
        target: () => string | null | undefined
      ) => {
        const cached = () =>
          resolveTimelineMessageLink(latestPages(), target());
        const remote = () => {
          const id = target();
          return id ? resolvedItems()[id] : undefined;
        };
        return {
          error: () => null,
          refetch: async () => undefined,
          latestPages,
          messageId: () => {
            const id = target();
            if (!id) return null;
            return remote()?.messageId ?? cached()?.messageId ?? id;
          },
          rootId: () => remote()?.rootId ?? cached()?.rootId ?? null,
          resolved: () => !target() || Boolean(remote()) || Boolean(cached()),
        };
      };

      const docLink = useSimulatedLink(() => docParent, urlCommentId);
      const discussionTarget = () => {
        const threads = latestPages()?.flatMap(timelineMessages);
        return resolveUnanchoredDiscussionTarget(
          threads,
          docLink.rootId(),
          docLink.messageId()
        );
      };

      const timelineWindow = createConversationTimelineWindow({
        parent: () => docParent,
        targetId: discussionTarget,
        useLink: useSimulatedLink,
        useTimeline: (_parent, loadAround, enabled) => {
          createEffect(() => {
            if (!enabled()) return;
            const around = loadAround() ?? null;
            if (aroundRequests.at(-1) !== around) {
              aroundRequests.push(around);
            }
          });
          return {
            get isPending() {
              if (!enabled()) return true;
              const around = loadAround() ?? null;
              if (around === null) return latestPages() === undefined;
              return aroundPagesByRoot()[around] === undefined;
            },
            get data() {
              const around = loadAround() ?? null;
              const pages =
                around === null ? latestPages() : aroundPagesByRoot()[around];
              return pages ? { pages } : undefined;
            },
          };
        },
      });

      const loading = () =>
        !timelineWindow.target.resolved() ||
        Boolean(timelineWindow.query.isPending);
      const visibleRootIds = () =>
        !loading() && queryReadyGate(timelineWindow.query)
          ? timelineWindow.query.data.pages
              .flatMap(timelineMessages)
              .filter(
                (item) => !item.state.deleted_at && item.state.anchor === null
              )
              .toReversed()
              .map((item) => item.id)
          : [];

      createEffect(() => {
        const next = loading();
        if (loadingTransitions.at(-1) !== next) {
          loadingTransitions.push(next);
        }
      });

      state = {
        discussionTarget,
        loading,
        loadAround: timelineWindow.loadAround,
        visibleRootIds,
        highlightedRootId: timelineWindow.target.rootId,
        highlightedMessageId: timelineWindow.target.messageId,
      };
    });

    return {
      ...state,
      setUrlCommentId,
      setLatestPages,
      setAroundPagesByRoot,
      setResolvedItems,
      aroundRequests,
      loadingTransitions,
      dispose,
    };
  }

  it('reuses the loaded latest timeline without flashing Loading conversation or requesting around when timeline resolves before item lookup', () => {
    const harness = mountSimulatedDiscussion('comment-2');
    try {
      expect(harness.loading()).toBe(true);
      expect(harness.discussionTarget()).toBeNull();
      expect(harness.aroundRequests).toEqual([null]);

      // Latest timeline settles first containing comment-2.
      harness.setLatestPages([
        timelinePage([rootItem('comment-2'), rootItem('comment-1')]),
      ]);

      expect(harness.discussionTarget()).toBe('comment-2');
      expect(harness.loadAround()).toBeNull();
      expect(harness.loading()).toBe(false);
      expect(harness.visibleRootIds()).toEqual(['comment-1', 'comment-2']);
      expect(harness.highlightedRootId()).toBe('comment-2');
      expect(harness.highlightedMessageId()).toBe('comment-2');
      expect(harness.aroundRequests).toEqual([null]);

      // Late completion of the item lookup never re-triggers loading or around fetch.
      harness.setResolvedItems({
        'comment-2': { rootId: 'comment-2', messageId: 'comment-2' },
      });
      expect(harness.loading()).toBe(false);
      expect(harness.loadingTransitions).toEqual([true, false]);
      expect(harness.aroundRequests).toEqual([null]);
    } finally {
      harness.dispose();
    }
  });

  it('keeps the loaded latest timeline mounted when an older reply outside thread preview resolves after timeline load', () => {
    const harness = mountSimulatedDiscussion('older-reply');
    try {
      harness.setLatestPages([timelinePage([rootItem('root-1')])]);
      expect(harness.loading()).toBe(false);
      expect(harness.discussionTarget()).toBeNull();
      expect(harness.visibleRootIds()).toEqual(['root-1']);

      // Item lookup resolves older-reply -> root-1 (already in latestPages).
      harness.setResolvedItems({
        'older-reply': { rootId: 'root-1', messageId: 'older-reply' },
      });

      expect(harness.discussionTarget()).toBe('older-reply');
      expect(harness.loadAround()).toBeNull();
      expect(harness.loading()).toBe(false);
      expect(harness.loadingTransitions).toEqual([true, false]);
      expect(harness.highlightedRootId()).toBe('root-1');
      expect(harness.highlightedMessageId()).toBe('older-reply');
      expect(harness.aroundRequests).toEqual([null]);
    } finally {
      harness.dispose();
    }
  });

  it('switches between stacked comment notifications without flashing Loading conversation or switching query keys', () => {
    const harness = mountSimulatedDiscussion('comment-1');
    try {
      harness.setLatestPages([
        timelinePage([rootItem('comment-2'), rootItem('comment-1')]),
      ]);
      expect(harness.loading()).toBe(false);
      expect(harness.highlightedMessageId()).toBe('comment-1');

      harness.setUrlCommentId('comment-2');

      expect(harness.loading()).toBe(false);
      expect(harness.loadingTransitions).toEqual([true, false]);
      expect(harness.highlightedRootId()).toBe('comment-2');
      expect(harness.highlightedMessageId()).toBe('comment-2');
      expect(harness.aroundRequests).toEqual([null]);
    } finally {
      harness.dispose();
    }
  });

  it('requests an around window when the linked root is not present in the cached latest pages', () => {
    const [latestPages] = createSignal<MessageTimelinePage[] | undefined>([
      timelinePage([rootItem('newest-root')]),
    ]);
    const [resolved, setResolved] = createSignal(false);
    const aroundRequests: (string | null)[] = [];
    let dispose!: () => void;
    let timelineWindow!: ReturnType<typeof createConversationTimelineWindow>;

    createRoot((cleanup) => {
      dispose = cleanup;
      timelineWindow = createConversationTimelineWindow({
        parent: () => ({ type: 'initiative', id: 'project-1' }),
        targetId: () => 'very-old-reply',
        useLink: () => ({
          error: () => null,
          refetch: async () => undefined,
          latestPages,
          messageId: () => 'very-old-reply',
          rootId: () => (resolved() ? 'very-old-root' : null),
          resolved,
        }),
        useTimeline: (_parent, loadAround, enabled) => {
          createEffect(() => {
            if (enabled()) {
              aroundRequests.push(loadAround() ?? null);
            }
          });
          return {
            get isPending() {
              return !enabled();
            },
            data: undefined,
          };
        },
      });
    });

    try {
      // While the link outside cached pages is still resolving, nothing fetches yet.
      expect(timelineWindow.target.resolved()).toBe(false);
      expect(aroundRequests).toEqual([]);

      setResolved(true);
      expect(timelineWindow.target.resolved()).toBe(true);
      expect(timelineWindow.loadAround()).toBe('very-old-root');
      expect(aroundRequests).toEqual(['very-old-root']);
    } finally {
      dispose();
    }
  });
});
