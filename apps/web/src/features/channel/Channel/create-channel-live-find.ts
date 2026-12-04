import { beginInteraction } from '@app/observability/flow';
import {
  createLiveFindBarController,
  type LiveFindBarController,
} from '@core/component/createFindBarController';
import {
  createFindHighlights,
  type FindHighlightTarget,
  findTextPattern,
} from '@core/component/find-highlights';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { isChannelMessageEntity } from '@entity';
import { markdownToPlainText } from '@macro-inc/lexical-core';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { useNamedPeople } from '@queries/contacts/named-people';
import { messageKeys } from '@queries/messages/keys';
import { threadRepliesQueryOptions } from '@queries/messages/thread-replies';
import { messageTimelineQueryOptions } from '@queries/messages/timeline';
import { useSearchChannelQuery } from '@queries/soup/search';
import { ChannelSortTimestamp } from '@service-search/generated/models/channelSortTimestamp';
import type { Message, MessageThread } from '@service-storage/messages';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import {
  type ChannelFindCandidate,
  type ChannelFindHit,
  type ChannelFindServerHits,
  channelFindHit,
  matchLoadedChannelMessages,
  mergeChannelFindHits,
} from './channel-find-matches';
import {
  type ChannelFindPeople,
  type ChannelFindQuery,
  channelFindPersonNames,
  readChannelFindQuery,
} from './channel-find-query';

const SEARCH_PAGE_SIZE = 50;
/** How long typing rests before the channel search is asked. */
const SEARCH_DEBOUNCE_MS = 250;
const PREFETCH_THRESHOLD = 10;
const REPLY_PREFETCH_LOOKAHEAD = 2;
const MESSAGES_PREFETCH_LOOKAHEAD = 2;

/** What find reads of a message. */
export type FindableMessage = Pick<
  Message,
  'id' | 'content' | 'sender_id' | 'deleted_at'
>;

/** What find reads of a loaded timeline message: it and its latest replies. */
export type FindableTimelineMessage = FindableMessage & {
  thread?: { preview: readonly FindableMessage[] };
};

/** What the channel search is asked for. */
export type ChannelFindSearchRequest = { words: string; senderIds: string[] };

/** The channel search, for find: its answer to the request it was given. */
export type ChannelFindSearch = {
  /** Its hits for the request, undefined until it answers that request. */
  answer: Accessor<ChannelFindServerHits | undefined>;
  isFetching: Accessor<boolean>;
  /** Reads its next page. */
  fetchMore: () => void;
};

/** What channel find reads and does outside the channel's own state. */
export type ChannelLiveFindCapabilities = {
  search: (
    request: Accessor<ChannelFindSearchRequest | undefined>
  ) => ChannelFindSearch;
  /** Who a name typed after `from:` names, as the Search view resolves it. */
  namedPeople: (
    names: Accessor<readonly string[]>
  ) => ChannelFindPeople['named'] & {
    /** Asks again for the names whose last read failed. */
    retryFailed?: () => void;
  };
  /** A loaded thread's replies, when its whole thread is cached. */
  cachedReplies: (threadId: string) => readonly FindableMessage[] | undefined;
  /** Changes when a thread's cached replies change. */
  repliesVersion: Accessor<number>;
  /** Warms a thread's replies before a step opens it. */
  prefetchThread: (threadId: string) => void;
  /** Warms the messages around one before a step loads them. */
  prefetchAround: (messageId: string) => void;
};

export type ChannelLiveFindOptions = {
  channelId: Accessor<string>;
  /** Who `from:me` names. */
  viewerId: Accessor<string | undefined>;
  /** The channel's members, empty while they load. */
  members: Accessor<readonly { id: string; name: string }[]>;
  /** The loaded timeline's messages. Find only reads them. */
  loadedMessages: Accessor<readonly FindableTimelineMessage[]>;
  /** Shows a message, opening its thread for a reply. */
  goToMessage: (messageId: string, replyId?: string) => void;
  isMessageLoaded: (messageId: string) => boolean;
  /** Where the channel's messages render, for highlights. */
  root: Accessor<HTMLElement | undefined>;
  /** Takes the focus as the bar closes. */
  focusMessageList: () => void;
};

export type ChannelLiveFind = LiveFindBarController<ChannelFindHit>;

const requestKey = (request: ChannelFindSearchRequest | undefined) =>
  request ? `${request.words}\u0000${request.senderIds.join(',')}` : '';

/** Each rendered message body under `root`, by its message's id. */
function* messageContentTargets(
  root: HTMLElement
): Iterable<FindHighlightTarget> {
  for (const element of root.querySelectorAll('[data-message-content]')) {
    const key = element
      .closest('[data-message-id]')
      ?.getAttribute('data-message-id');
    if (key) yield { key, element };
  }
}

/**
 * Find in a channel as the person types: the loaded messages and cached
 * thread replies match at once, the channel search adds the full count and
 * older matches, and every match on screen is highlighted. Typing never
 * moves, reloads or changes the channel; only a step (Enter) does, through
 * `goToMessage`.
 */
export function createChannelLiveFindWith(
  capabilities: ChannelLiveFindCapabilities,
  options: ChannelLiveFindOptions
): ChannelLiveFind {
  // A message's text is read once per content.
  const plainText = new Map<string, { content: string; text: string }>();
  const textOf = (message: FindableMessage) => {
    const cached = plainText.get(message.id);
    if (cached?.content === message.content) return cached.text;
    const text = markdownToPlainText(message.content);
    plainText.set(message.id, { content: message.content, text });
    return text;
  };

  // Read by the highlights, which draw what the controller's source found.
  let pattern: Accessor<RegExp | undefined> = () => undefined;
  let senderFiltered: Accessor<boolean> = () => false;
  let hitIds: Accessor<string[]> = () => [];
  let retryFailedNames = () => {};

  const controller = createLiveFindBarController<ChannelFindHit>(
    ({ isOpen, query, activeIndex }) => {
      const named = capabilities.namedPeople(() =>
        isOpen() ? channelFindPersonNames(query()) : []
      );
      retryFailedNames = () => named.retryFailed?.();
      const findQuery = createMemo<ChannelFindQuery>(() => {
        if (!isOpen()) return { kind: 'nothing' };
        return readChannelFindQuery(query(), options.viewerId(), {
          named,
          members: options.members,
        });
      });
      const typedRequest = createMemo<ChannelFindSearchRequest | undefined>(
        () => {
          const read = findQuery();
          if (read.kind !== 'search') return undefined;
          return { words: read.words, senderIds: read.senderIds };
        },
        undefined,
        { equals: (a, b) => requestKey(a) === requestKey(b) }
      );
      const askedRequest = debouncedDependent(typedRequest, SEARCH_DEBOUNCE_MS);
      // The search's answer is for the typed text only once typing rests.
      const askedIsTyped = () =>
        requestKey(askedRequest()) === requestKey(typedRequest());
      const search = capabilities.search(() =>
        isOpen() ? askedRequest() : undefined
      );
      const serverHits = () =>
        typedRequest() && askedIsTyped() ? search.answer() : undefined;

      const typedPattern = createMemo(() => {
        const request = typedRequest();
        return request ? findTextPattern(request.words) : undefined;
      });
      pattern = typedPattern;
      senderFiltered = () => (typedRequest()?.senderIds.length ?? 0) > 0;

      const candidates = createMemo<ChannelFindCandidate[]>(() => {
        if (!typedRequest()) return [];
        capabilities.repliesVersion();
        const list: ChannelFindCandidate[] = [];
        for (const message of options.loadedMessages()) {
          if (message.deleted_at) continue;
          list.push({
            messageId: message.id,
            senderId: message.sender_id,
            text: textOf(message),
          });
          const replies =
            capabilities.cachedReplies(message.id) ??
            message.thread?.preview ??
            [];
          for (const reply of replies) {
            if (reply.deleted_at) continue;
            list.push({
              messageId: reply.id,
              threadId: message.id,
              senderId: reply.sender_id,
              text: textOf(reply),
            });
          }
        }
        return list;
      });

      const localHits = createMemo<ChannelFindHit[]>(() => {
        const request = typedRequest();
        if (!request) return [];
        const started = performance.now();
        const hits = matchLoadedChannelMessages(candidates(), {
          pattern: typedPattern(),
          senderIds: request.senderIds,
        });
        const span = Telemetry.span('find.query');
        span.setAttr('view.kind', 'channel');
        span.setAttr('channel.id', options.channelId());
        span.setAttr('match.source', 'local');
        span.setAttr('match.count', hits.length);
        span.setAttr('duration_ms', performance.now() - started);
        span.end();
        return hits;
      });

      // One span per search the channel search runs, from asking to its
      // answer; a search it never runs (text it can't search) opens none.
      let serverSpan: ReturnType<typeof Telemetry.span> | undefined;
      let serverStarted = 0;
      const endServerSpan = () => {
        serverSpan?.end();
        serverSpan = undefined;
      };
      createEffect(
        on(askedRequest, () => {
          serverSpan?.setAttr('match.abandoned', true);
          endServerSpan();
        })
      );
      createEffect(() => {
        if (!search.isFetching() || serverSpan || search.answer()) return;
        serverStarted = performance.now();
        serverSpan = Telemetry.span('find.query');
        serverSpan.setAttr('view.kind', 'channel');
        serverSpan.setAttr('channel.id', options.channelId());
        serverSpan.setAttr('match.source', 'server');
      });
      createEffect(() => {
        const answer = search.answer();
        if (!answer || !serverSpan) return;
        serverSpan.setAttr('match.count', answer.total);
        serverSpan.setAttr('duration_ms', performance.now() - serverStarted);
        endServerSpan();
      });
      onCleanup(endServerSpan);

      const matches = createMemo(() =>
        mergeChannelFindHits(localHits(), serverHits())
      );
      const results = () => matches().hits;
      hitIds = createMemo(() => results().map((hit) => hit.messageId));
      // Still to hear from the search for the typed text.
      const serverPending = () =>
        findQuery().kind === 'waiting' ||
        (!!typedRequest() && (!askedIsTyped() || search.isFetching()));

      // Read the search's next page as steps near the last hit it listed,
      // so a step to the boundary doesn't wait on the network.
      createEffect(() => {
        const answer = serverHits();
        const index = activeIndex();
        if (!answer || answer.complete || index === 0) return;
        if (search.isFetching()) return;
        if (results().length - index <= PREFETCH_THRESHOLD) search.fetchMore();
      });

      // Warm the threads and message windows of the next few hits a step
      // will open, so stepping through older matches doesn't wait on them.
      createEffect(() => {
        const rs = results();
        const index = activeIndex();
        if (index === 0 || rs.length === 0) return;
        for (
          let i = index;
          i < Math.min(index + REPLY_PREFETCH_LOOKAHEAD, rs.length);
          i++
        ) {
          const threadId = rs[i].threadId;
          if (threadId) capabilities.prefetchThread(threadId);
        }
        const seen = new Set<string>();
        for (
          let i = index;
          i < Math.min(index + MESSAGES_PREFETCH_LOOKAHEAD, rs.length);
          i++
        ) {
          const aroundId = rs[i].threadId ?? rs[i].messageId;
          if (seen.has(aroundId)) continue;
          seen.add(aroundId);
          if (!options.isMessageLoaded(aroundId))
            capabilities.prefetchAround(aroundId);
        }
      });

      return {
        results,
        keyOf: (hit) => hit.messageId,
        totalCount: () => matches().count,
        isFetching: serverPending,
        // Wrapping past the oldest match waits until it is truly the oldest:
        // until then the step waits for the search's next page.
        wrapPrevious: () => {
          if (serverPending()) return false;
          return serverHits()?.complete ?? true;
        },
        wrapNext: () => {
          if (serverPending()) return false;
          return serverHits()?.complete ?? true;
        },
        navigate: (hit) => {
          const interaction = beginInteraction('find.reveal', {
            attributes: {
              'view.kind': 'channel',
              'channel.id': options.channelId(),
              'match.kind': hit.threadId ? 'reply' : 'message',
              'match.loaded': options.isMessageLoaded(
                hit.threadId ?? hit.messageId
              ),
            },
          });
          try {
            if (hit.threadId) options.goToMessage(hit.threadId, hit.messageId);
            else options.goToMessage(hit.messageId);
          } finally {
            interaction.end();
          }
        },
      };
    },
    { focusOnClose: options.focusMessageList }
  );

  createFindHighlights({
    root: options.root,
    pattern: () => (controller.isOpen() ? pattern() : undefined),
    targets: messageContentTargets,
    // A sender filter keeps text matches by others unhighlighted.
    includes: (key) => !senderFiltered() || hitIds().includes(key),
    activeKey: () => controller.activeResult()?.messageId,
  });

  // A name whose read failed is asked again when a step starts from it, as
  // Enter on the same text did.
  const stepFromStart = (step: () => void) => () => {
    if (controller.activeIndex() === 0) retryFailedNames();
    step();
  };
  const open = () => {
    const span = Telemetry.span('find.open');
    span.setAttr('view.kind', 'channel');
    span.setAttr('channel.id', options.channelId());
    controller.open();
    span.end();
  };
  return {
    ...controller,
    open,
    next: stepFromStart(controller.next),
    previous: stepFromStart(controller.previous),
    submit: stepFromStart(controller.submit),
  };
}

/** The channel search over `/search/channel`, in thread order. */
function useChannelFindSearch(
  channelId: Accessor<string>,
  request: Accessor<ChannelFindSearchRequest | undefined>
): ChannelFindSearch {
  const query = useSearchChannelQuery(
    () => {
      const words = request()?.words ?? '';
      const senderIds = request()?.senderIds ?? [];
      // A phrase once more than one word is typed; a word's prefix alone,
      // as the loaded matches read it.
      const isMultiWord = words.trim().split(/\s+/).length > 1;
      return {
        params: { page_size: SEARCH_PAGE_SIZE },
        body: {
          match_type: isMultiWord ? 'exact' : 'partial',
          query: words,
          search_on: 'content',
          channel_ids: [channelId()],
          ...(senderIds.length > 0 ? { sender_ids: senderIds } : {}),
          sort: ChannelSortTimestamp.thread,
        },
      };
    },
    () => ({ enabled: !!request() })
  );
  const answer = createMemo<ChannelFindServerHits | undefined>(() => {
    if (!request() || query.isPlaceholderData || !query.isSuccess)
      return undefined;
    const data = query.data;
    const hits = data.items
      .filter(
        (entity) =>
          isChannelMessageEntity(entity) && entity.channelId === channelId()
      )
      .map((entity) => channelFindHit(entity.messageId, entity.threadId));
    return {
      hits,
      total: data.totalCount ?? hits.length,
      complete: !query.hasNextPage,
    };
  });
  return {
    answer,
    isFetching: () => !!request() && query.isFetching,
    fetchMore: () => {
      if (!query.hasNextPage || query.isFetchingNextPage) return;
      fireAndForget(query.fetchNextPage(), 'channel-find');
    },
  };
}

/** Changes whenever a thread of `channelId` changes in the query cache. */
function useThreadRepliesVersion(
  channelId: Accessor<string>,
  active: Accessor<boolean>
): Accessor<number> {
  const [version, setVersion] = createSignal(0);
  const prefix = messageKeys.threadReplies._def;
  createEffect(() => {
    if (!active()) return;
    const id = channelId();
    const unsubscribe = queryClient.getQueryCache().subscribe((event) => {
      // Only a thread's replies arriving, changing or leaving: observers
      // mounting and fetch states don't change what find matches.
      const changed =
        event.type === 'added' ||
        event.type === 'removed' ||
        (event.type === 'updated' && event.action.type === 'success');
      if (!changed) return;
      const key = event.query.queryKey;
      if (key[0] !== prefix[0] || key[1] !== prefix[1]) return;
      const parent = key[2];
      if (
        typeof parent !== 'object' ||
        parent === null ||
        !('id' in parent) ||
        parent.id !== id
      )
        return;
      setVersion((n) => n + 1);
    });
    onCleanup(unsubscribe);
  });
  return version;
}

/** Find as you type in a channel, over the channel's real queries. */
export function createChannelLiveFind(
  options: ChannelLiveFindOptions
): ChannelLiveFind {
  const parent = () => ({ type: 'channel' as const, id: options.channelId() });
  let isOpen: Accessor<boolean> = () => false;
  const repliesVersion = useThreadRepliesVersion(options.channelId, () =>
    isOpen()
  );
  const find = createChannelLiveFindWith(
    {
      search: (request) => useChannelFindSearch(options.channelId, request),
      namedPeople: (names) => useNamedPeople(options.viewerId, names),
      cachedReplies: (threadId) =>
        queryClient.getQueryData<MessageThread>(
          threadRepliesQueryOptions(parent(), threadId).queryKey
        )?.replies,
      repliesVersion,
      prefetchThread: (threadId) =>
        queryClient.prefetchQuery(
          threadRepliesQueryOptions(parent(), threadId)
        ),
      prefetchAround: (messageId) =>
        queryClient.prefetchInfiniteQuery(
          messageTimelineQueryOptions(parent(), messageId)
        ),
    },
    options
  );
  isOpen = find.isOpen;
  return find;
}
