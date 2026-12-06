import { beginInteraction } from '@app/observability/flow';
import {
  createLiveFindBarController,
  type FindBarStep,
  type LiveFindBarController,
} from '@core/component/createFindBarController';
import {
  createFindHighlights,
  findTextPattern,
  textMatches,
} from '@core/component/find-highlights';
import type { Bucket } from '@core/context/quickAccess';
import { useOptionalQuickAccess } from '@core/context/quickAccess/context';
import { createRenderedTextIndex } from '@core/find/rendered-text-index';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { isChannelMessageEntity } from '@entity';
import { markdownToPlainText } from '@macro-inc/lexical-core';
import { messageReference } from '@macro-inc/lexical-core/utils/message-references';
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
  batch,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { messageSenderName } from '../Message/SenderName';
import {
  type ChannelFindCandidate,
  type ChannelFindHit,
  type ChannelFindServerHits,
  channelFindHit,
  compareChannelFindHits,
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
/** The index counts hits exactly up to this many (OpenSearch's default). */
const INDEX_EXACT_COUNT = 10_000;
/** How long typing rests before the channel search is asked. */
const SEARCH_DEBOUNCE_MS = 250;
/**
 * A step within this many matches of the last one known reads the next page
 * of matches. Pages are read only on a step: typing reads the first.
 */
const STEP_PAGE_THRESHOLD = 5;
const REPLY_PREFETCH_LOOKAHEAD = 2;
/**
 * A match this many messages or fewer past the loaded ones is reached by
 * reading the timeline's next pages (100 messages each), so the list grows
 * toward it and scrolls there; one further away loads a window around it.
 */
const CONTIGUOUS_MESSAGES = 300;
const CONTIGUOUS_PAGES = 4;
/**
 * The timeline grows toward matches up to about this many messages; past
 * it, the next match loads a window of its own, which starts small again,
 * so a long hold keeps what is loaded, and each step's work, bounded.
 */
const CONTIGUOUS_LOADED_LIMIT = 3000;
/** How many matches ahead of the active one a step keeps ready. */
const MATCH_LOOKAHEAD = 6;

/** The time in a UUIDv7, in milliseconds; undefined for other ids. */
function uuidTime(id: string): number | undefined {
  if (!/^[0-9a-f]{8}-[0-9a-f]{4}-7/i.test(id)) return undefined;
  return Number.parseInt(id.slice(0, 8) + id.slice(9, 13), 16);
}
/** How long found pages are kept fresh, so reopening find reuses them. */
const SEARCH_STALE_MS = 5 * 60 * 1000;
/** How long a step waits for its match to render before it stops showing it. */
const REVEAL_TIMEOUT_MS = 10_000;

/** What find reads of a message: what its row shows. */
export type FindableMessage = Pick<
  Message,
  'id' | 'content' | 'sender_id' | 'deleted_at'
> &
  Partial<
    Pick<
      Message,
      | 'mentions'
      | 'attachments'
      | 'guest_name'
      | 'imported_author'
      | 'sender'
      | 'updated_at'
    >
  >;

/** An item whose name matches what is typed, which messages mention or attach. */
export type ChannelFindEntity = {
  id: string;
  name: string;
  /**
   * How the channel search's index names a mention of it
   * (`<type>:<id>`), when it can be mentioned.
   */
  mentionKey?: string;
};

/** What find reads of a loaded timeline message: it and its latest replies. */
export type FindableTimelineMessage = FindableMessage & {
  thread?: { preview: readonly FindableMessage[] };
};

/** What the channel search is asked for. */
export type ChannelFindSearchRequest = {
  words: string;
  senderIds: string[];
  /** Mentions to list the messages of (`<type>:<id>`), with no words. */
  mentions?: string[];
};

/** The channel search, for find: its answer to the request it was given. */
export type ChannelFindSearch = {
  /** Its hits for the request, undefined until it answers that request. */
  answer: Accessor<ChannelFindServerHits | undefined>;
  isFetching: Accessor<boolean>;
  /** It refused or failed the request, as a server without it would. */
  failed: Accessor<boolean>;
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
  /** The sender's name, as the message row's header shows it. */
  senderName: (message: FindableMessage) => string;
  /** Items whose names match the typed words, from the on-device cache. */
  matchingEntities: (
    words: Accessor<string>
  ) => Accessor<readonly ChannelFindEntity[]>;
  /** A loaded thread's replies, when its whole thread is cached. */
  cachedReplies: (threadId: string) => readonly FindableMessage[] | undefined;
  /** Changes when a thread's cached replies change. */
  repliesVersion: Accessor<number>;
  /** Warms a thread's replies before a step opens it. */
  prefetchThread: (threadId: string) => void;
  /** Loads the messages around one before a step moves to them. */
  prefetchAround: (messageId: string) => Promise<void>;
  /** Stops loading the messages around one. */
  cancelAround: (messageId: string) => void;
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
  /** Stops loading the window a step was moving to, as the bar closes. */
  cancelReveal?: () => void;
  /**
   * Whether to read the text rows render as they mount, which find matches
   * as rows show it; on when omitted.
   */
  readsRenderedText?: Accessor<boolean>;
  /**
   * Reads the next page of the timeline on screen toward older or newer
   * messages, which the list adds above or below what it shows; false when
   * there is none or it failed. Without it, every match outside the loaded
   * messages loads a window of its own.
   */
  extendTimeline?: (direction: TimelineDirection) => Promise<boolean>;
  /**
   * Scrolls straight to a loaded message, centred (a reply under its
   * thread's root, `rootId`); false when it can't, and `goToMessage` shows
   * it instead.
   */
  showMessage?: (messageId: string, rootId?: string) => boolean;
};

export type TimelineDirection = 'older' | 'newer';

export type ChannelLiveFind = LiveFindBarController<ChannelFindHit> & {
  /** How many of the matches only the loaded messages show. */
  loadedOnly: Accessor<number>;
  /** Whether a held key is stepping through the matches. */
  isHolding: Accessor<boolean>;
};

/** How long after a held key's last repeat it still counts as held. */
const HOLD_REST_MS = 250;

/** At most this many people and items are asked for by mention. */
const MAX_MENTIONS_ASKED = 50;
/** At most this many items whose names match are read from the cache. */
const MAX_ENTITIES_MATCHED = 30;

/** The ids of the documents a message's Markdown mentions or embeds. */
const DOCUMENT_ID = /"documentId"\s*:\s*"([^"]+)"/g;

const requestKey = (request: ChannelFindSearchRequest | undefined) =>
  request
    ? `${request.words}\u0000${request.senderIds.join(',')}\u0000${(request.mentions ?? []).join(',')}`
    : '';

const sameRequest = (
  a: ChannelFindSearchRequest | undefined,
  b: ChannelFindSearchRequest | undefined
) => requestKey(a) === requestKey(b);

/** The people and items a message mentions, by id. */
function mentionIdsOf(message: FindableMessage): string[] {
  const ids = (message.mentions ?? []).map((mention) => mention.entity_id);
  for (const match of message.content.matchAll(DOCUMENT_ID)) ids.push(match[1]);
  return ids;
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
  // What each row rendered, read from the DOM as rows mount: find matches
  // everything a row shows, whatever the row renders.
  const rendered = createRenderedTextIndex({
    root: options.root,
    enabled: () => options.readsRenderedText?.() ?? true,
  });
  // Rows read while a key steps through matches refine what only the
  // rendered rows show once it rests, not on every row that mounts.
  const renderedVersion = debouncedDependent(rendered.version, 300);
  // A message's text is read once per content.
  const plainText = new Map<string, { content: string; text: string }>();
  // A message's candidate is built once per content and rendered text: the
  // loaded messages are walked again whenever rows render or pages load.
  const candidateCache = new WeakMap<
    FindableMessage,
    {
      key: string;
      rendered: string | undefined;
      candidate: ChannelFindCandidate;
    }
  >();
  const candidateOf = (
    message: FindableMessage,
    threadId?: string
  ): ChannelFindCandidate => {
    const renderedText = rendered.textOf(message.id, message.updated_at);
    const key = `${threadId ?? ''}\u0000${message.updated_at ?? ''}\u0000${message.content}`;
    const cached = candidateCache.get(message);
    if (cached && cached.key === key && cached.rendered === renderedText)
      return cached.candidate;
    const candidate: ChannelFindCandidate = {
      messageId: message.id,
      ...(threadId ? { threadId } : {}),
      senderId: message.sender_id,
      senderName: capabilities.senderName(message),
      text: textOf(message),
      mentionIds: mentionIdsOf(message),
      attachmentIds: (message.attachments ?? []).map(
        (attachment) => attachment.entity_id
      ),
      rendered: renderedText,
    };
    candidateCache.set(message, { key, rendered: renderedText, candidate });
    return candidate;
  };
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
  let loadedOnly: Accessor<number> = () => 0;
  let afterStep = () => {};
  /** Moves to a match whose window is loaded, waiting for it to render. */
  /** Whether a reply is one its thread shows under the root. */
  const shownUnderRoot = (hit: ChannelFindHit) =>
    !!hit.threadId &&
    !!untrack(options.loadedMessages)
      .find((message) => message.id === hit.threadId)
      ?.thread?.preview.some((reply) => reply.id === hit.messageId);
  const goTo = (hit: ChannelFindHit) => {
    if (
      (!hit.threadId || shownUnderRoot(hit)) &&
      options.showMessage?.(hit.messageId, hit.threadId)
    ) {
      waitForRender(hit.messageId);
      return;
    }
    if (hit.threadId) options.goToMessage(hit.threadId, hit.messageId);
    else options.goToMessage(hit.messageId);
    waitForRender(hit.messageId);
  };
  /**
   * Which way the loaded timeline grows to reach `id`, when it is near
   * enough to read page by page: its distance in messages is estimated
   * from the time in the ids and how densely the loaded messages sit.
   */
  const contiguousDirection = (id: string): TimelineDirection | undefined => {
    if (!options.extendTimeline) return undefined;
    const loaded = untrack(options.loadedMessages);
    const oldest = loaded[0]?.id;
    const newest = loaded.at(-1)?.id;
    if (!oldest || !newest || loaded.length >= CONTIGUOUS_LOADED_LIMIT)
      return undefined;
    let direction: TimelineDirection | undefined;
    if (id < oldest) direction = 'older';
    else if (id > newest) direction = 'newer';
    if (!direction) return undefined;
    const at = uuidTime(id);
    const from = uuidTime(oldest);
    const to = uuidTime(newest);
    // Without times to go by, try the pages; they are bounded.
    if (
      at === undefined ||
      from === undefined ||
      to === undefined ||
      to <= from
    )
      return direction;
    const perMs = loaded.length / (to - from);
    const gap = direction === 'older' ? from - at : at - to;
    return gap * perMs <= CONTIGUOUS_MESSAGES ? direction : undefined;
  };
  /** Reads the timeline's next pages until `id` is loaded, if it is near. */
  const extendToward = async (id: string): Promise<boolean> => {
    for (let page = 0; page < CONTIGUOUS_PAGES; page++) {
      if (options.isMessageLoaded(id)) return true;
      const direction = contiguousDirection(id);
      if (!direction || !options.extendTimeline) return false;
      if (!(await options.extendTimeline(direction))) return false;
    }
    return options.isMessageLoaded(id);
  };

  let revealToken = 0;
  /** The window a step is loading before it moves, while it is. */
  let loadingAround: string | undefined;
  let atKnownEnd = () => false;
  /** Readies the matches after the active one: threads, pages or a window. */
  let warmNext = () => {};
  let pendingStep = false;
  /** Whether a page of matches is being read. */
  let pageInFlight = () => false;

  // A step to a match that isn't rendered yet loads its window or thread;
  // the bar shows it until the match renders, and closing it stops it.
  const [revealing, setRevealing] = createSignal(false);
  let stopWaiting: (() => void) | undefined;
  const waitForRender = (messageId: string) => {
    const selector = `[data-message-id="${messageId}"]`;
    // Rendered and scrolled into the list's view. The list can be replaced
    // while a window loads, so each check reads the list on screen now.
    const shown = () => {
      const root = options.root();
      const element = root?.querySelector(selector);
      if (!root || !element) return false;
      const rect = element.getBoundingClientRect();
      // Without layout (no size to measure), rendered is all there is.
      if (rect.width === 0 && rect.height === 0) return true;
      // The root is the box the messages scroll in.
      const view = root.getBoundingClientRect();
      return rect.bottom > view.top && rect.top < view.bottom;
    };
    if (!options.root() || shown()) {
      setRevealing(false);
      return;
    }
    setRevealing(true);
    // Rows render into the list, and the list scrolls to the match.
    const check = () => {
      if (shown()) done();
    };
    const observer = new MutationObserver(check);
    const timer = setTimeout(done, REVEAL_TIMEOUT_MS);
    function done() {
      observer.disconnect();
      document.removeEventListener('scroll', check, true);
      clearTimeout(timer);
      stopWaiting = undefined;
      setRevealing(false);
    }
    observer.observe(document.body, { childList: true, subtree: true });
    document.addEventListener('scroll', check, true);
    stopWaiting = done;
  };
  onCleanup(() => stopWaiting?.());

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
      const typedPattern = createMemo(() => {
        const request = typedRequest();
        return request ? findTextPattern(request.words) : undefined;
      });
      pattern = typedPattern;
      senderFiltered = () => (typedRequest()?.senderIds.length ?? 0) > 0;
      // Names are matched only for words without `from:`, which already
      // says whose messages to keep.
      const namesWords = () => {
        const request = typedRequest();
        return request && request.senderIds.length === 0 ? request.words : '';
      };
      // The members whose names match: their messages and their mentions.
      const people = createMemo<string[]>(
        () => {
          const pattern = namesWords() ? typedPattern() : undefined;
          if (!pattern) return [];
          return options
            .members()
            .filter(
              (member) => member.name && textMatches(member.name, pattern)
            )
            .map((member) => member.id)
            .sort();
        },
        [],
        { equals: (a, b) => a.join(',') === b.join(',') }
      );
      // The items whose names match: the messages mentioning or attaching
      // them. The cache is asked once typing rests, and its items are held
      // for that text, so the searches they ask for stay the same.
      const askedNamesWords = () => {
        const request = askedRequest();
        return request && request.senderIds.length === 0 ? request.words : '';
      };
      const cachedEntities = capabilities.matchingEntities(() =>
        isOpen() ? askedNamesWords() : ''
      );
      const entities = createMemo<ChannelFindEntity[]>(
        () => {
          const pattern = namesWords() ? typedPattern() : undefined;
          if (!pattern) return [];
          return cachedEntities()
            .filter((entity) => textMatches(entity.name, pattern))
            .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
            .slice(0, MAX_ENTITIES_MATCHED);
        },
        [],
        {
          equals: (a, b) =>
            a.map((e) => e.id).join(',') === b.map((e) => e.id).join(','),
        }
      );

      // The channel search, asked once typing rests: for the words, for the
      // messages of the members named, and for those mentioning the people
      // and items named. Their answers are for the typed text only once
      // typing rests.
      const asked =
        <T>(read: () => T | undefined) =>
        () =>
          isOpen() && askedIsTyped() ? read() : undefined;
      const contentSearch = capabilities.search(() =>
        isOpen() ? askedRequest() : undefined
      );
      const sendersRequest = createMemo<ChannelFindSearchRequest | undefined>(
        asked(() => {
          if (!namesWords() || people().length === 0) return undefined;
          return { words: '', senderIds: people() };
        }),
        undefined,
        { equals: sameRequest }
      );
      const sendersSearch = capabilities.search(sendersRequest);
      const mentionsRequest = createMemo<ChannelFindSearchRequest | undefined>(
        asked(() => {
          if (!namesWords()) return undefined;
          const mentions = [
            ...people().map((id) => `user:${id}`),
            ...entities().flatMap((entity) =>
              entity.mentionKey ? [entity.mentionKey] : []
            ),
          ]
            .sort()
            .slice(0, MAX_MENTIONS_ASKED);
          if (mentions.length === 0) return undefined;
          return { words: '', senderIds: [], mentions };
        }),
        undefined,
        { equals: sameRequest }
      );
      const mentionsSearch = capabilities.search(mentionsRequest);
      const legs = [contentSearch, sendersSearch, mentionsSearch];
      const serverHits = (): ChannelFindServerHits[] => {
        if (!typedRequest() || !askedIsTyped()) return [];
        return legs.flatMap((leg) => {
          const answer = leg.answer();
          return answer ? [answer] : [];
        });
      };

      const candidates = createMemo<ChannelFindCandidate[]>(() => {
        if (!typedRequest()) return [];
        capabilities.repliesVersion();
        renderedVersion();
        const list: ChannelFindCandidate[] = [];
        for (const message of options.loadedMessages()) {
          if (message.deleted_at) continue;
          list.push(candidateOf(message));
          // Only a thread has replies to look up.
          const replies = message.thread
            ? (capabilities.cachedReplies(message.id) ??
              message.thread.preview ??
              [])
            : [];
          for (const reply of replies) {
            if (reply.deleted_at) continue;
            list.push(candidateOf(reply, message.id));
          }
        }
        return list;
      });

      let spannedRequest: unknown;
      const localHits = createMemo<ChannelFindHit[]>(() => {
        const request = typedRequest();
        if (!request) return [];
        const started = performance.now();
        const hits = matchLoadedChannelMessages(candidates(), {
          pattern: typedPattern(),
          senderIds: request.senderIds,
          people: people(),
          entityIds: entities().map((entity) => entity.id),
          // Until a server answers a mention-only search, its matches are
          // the loaded messages'.
          mentionsSearchable: !mentionsSearch.failed(),
        });
        // One span per text typed; rows read meanwhile refine it silently.
        if (request === spannedRequest) return hits;
        spannedRequest = request;
        const span = Telemetry.span('find.query');
        span.setAttr('view.kind', 'channel');
        span.setAttr('channel.id', options.channelId());
        span.setAttr('match.source', 'local');
        span.setAttr('match.count', hits.length);
        span.setAttr('match.candidates', candidates().length);
        // Rows find knows by what they rendered, not only by their data.
        span.setAttr('match.rendered_rows', rendered.stats().rows);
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
        if (!contentSearch.isFetching() || serverSpan || contentSearch.answer())
          return;
        serverStarted = performance.now();
        serverSpan = Telemetry.span('find.query');
        serverSpan.setAttr('view.kind', 'channel');
        serverSpan.setAttr('channel.id', options.channelId());
        serverSpan.setAttr('match.source', 'server');
      });
      createEffect(() => {
        const answer = contentSearch.answer();
        if (!answer || !serverSpan) return;
        serverSpan.setAttr('match.count', answer.total);
        serverSpan.setAttr('duration_ms', performance.now() - serverStarted);
        endServerSpan();
      });
      onCleanup(endServerSpan);

      // A match once listed stays listed for the text, so a search that
      // answers later never takes away the match a step moved to.
      let listed = new Set<string>();
      let listedFor = '';
      const matches = createMemo(() => {
        const key = requestKey(typedRequest());
        if (key !== listedFor) {
          listed = new Set();
          listedFor = key;
        }
        const merged = mergeChannelFindHits(localHits(), serverHits(), (id) =>
          listed.has(id)
        );
        for (const hit of merged.hits) listed.add(hit.messageId);
        return merged;
      });
      const results = () => matches().hits;
      loadedOnly = () => matches().loadedOnly;
      hitIds = createMemo(() => results().map((hit) => hit.messageId));
      const legsFetching = () => legs.some((leg) => leg.isFetching());
      pageInFlight = legsFetching;
      // Still to hear from the search for the typed text.
      const serverPending = () =>
        findQuery().kind === 'waiting' ||
        (!!typedRequest() && (!askedIsTyped() || legsFetching()));
      const serverComplete = () =>
        serverHits().every((answer) => answer.complete);

      // A step near the last match known reads the next page, one at a
      // time, from the search whose last hit is the newest unread frontier:
      // its next page is what can list the matches after it.
      // A step past the last match known waits for the page being read,
      // and takes place as it lands, rather than being lost.
      atKnownEnd = () =>
        activeIndex() > 0 &&
        activeIndex() >= results().length &&
        !serverComplete();
      createEffect(() => {
        const length = results().length;
        const fetching = legsFetching();
        const failed = legs.some((leg) => leg.failed());
        const complete = serverComplete();
        if (!pendingStep) return;
        untrack(() => {
          if (activeIndex() < length) {
            pendingStep = false;
            stepOlder();
          } else if (failed || complete) {
            // Nothing more is coming: the step ends where it is.
            pendingStep = false;
          } else if (!fetching) {
            // The page read listed nothing new here: read the next one.
            afterStep();
          }
        });
      });
      afterStep = () => {
        const index = activeIndex();
        if (index === 0 || results().length - index > STEP_PAGE_THRESHOLD)
          return;
        if (legsFetching()) return;
        let frontier: ChannelFindHit | undefined;
        let binding: ChannelFindSearch | undefined;
        for (const leg of legs) {
          const answer = leg.answer();
          const last = answer?.hits.at(-1);
          if (!answer || answer.complete || !last) continue;
          if (!frontier || compareChannelFindHits(last, frontier) < 0) {
            frontier = last;
            binding = leg;
          }
        }
        binding?.fetchMore();
      };

      // Keep the next matches ready before the steps reach them, one load
      // at a time: their threads, the timeline's next pages while a match a
      // few steps ahead is near but not loaded (each page read checks again,
      // so the list stays a page or two ahead of a held key), or the window
      // of the next match when it is far.
      let aroundInFlight = false;
      const warmAhead = () => {
        const index = untrack(activeIndex);
        const rs = untrack(results);
        if (index === 0 || aroundInFlight || !untrack(isOpen)) return;
        const ahead = rs
          .slice(index, index + MATCH_LOOKAHEAD)
          .map((hit) => hit.threadId ?? hit.messageId);
        const missing = ahead.find((id) => !options.isMessageLoaded(id));
        if (!missing) return;
        const direction = contiguousDirection(missing);
        const extend = options.extendTimeline;
        let load: (() => Promise<unknown>) | undefined;
        if (direction && extend) load = () => extend(direction);
        else if (missing === ahead[0])
          load = () => capabilities.prefetchAround(missing);
        if (!load) return;
        const read = load;
        aroundInFlight = true;
        fireAndForget(
          (async () => {
            let grew = false;
            try {
              await read();
              grew = !!direction;
            } finally {
              aroundInFlight = false;
            }
            if (grew) warmAhead();
          })(),
          'channel-find'
        );
      };
      warmNext = () => {
        const index = untrack(activeIndex);
        const rs = untrack(results);
        for (
          let i = index;
          i < Math.min(index + REPLY_PREFETCH_LOOKAHEAD, rs.length);
          i++
        ) {
          const threadId = rs[i].threadId;
          if (threadId) capabilities.prefetchThread(threadId);
        }
        warmAhead();
      };

      // Exact once every search has listed all it has, or when the words
      // alone are searched, whose total the search gives; until then, the
      // matches found so far ("50+").
      const totalIsExact = () => {
        if (serverPending()) return false;
        // A failed search leaves only what the others and the loaded
        // messages found. A refused mention search is the server without
        // it: its matches are counted as found in loaded messages.
        if (contentSearch.failed() || sendersSearch.failed()) return false;
        const answers = serverHits();
        if (answers.every((answer) => answer.complete)) return true;
        return (
          answers.length === 1 &&
          contentSearch.answer()?.exact !== false &&
          !!contentSearch.answer() &&
          !sendersRequest() &&
          !mentionsRequest()
        );
      };

      return {
        results,
        keyOf: (hit) => hit.messageId,
        totalCount: () =>
          totalIsExact() ? matches().count : matches().hits.length,
        totalIsExact,
        isFetching: serverPending,
        // Wrapping past the oldest match waits until it is truly the oldest:
        // until then the step waits for the search's next page.
        wrapPrevious: () => !serverPending() && serverComplete(),
        wrapNext: () => !serverPending() && serverComplete(),
        navigate: (hit) => {
          const aroundId = hit.threadId ?? hit.messageId;
          const loaded = options.isMessageLoaded(aroundId);
          const interaction = beginInteraction('find.reveal', {
            attributes: {
              'view.kind': 'channel',
              'channel.id': options.channelId(),
              'match.kind': hit.threadId ? 'reply' : 'message',
              'match.loaded': loaded,
            },
          });
          const reveal = ++revealToken;
          stopWaiting?.();
          // A press while a match loads moves on: the window it moved past
          // stops loading.
          if (loadingAround && loadingAround !== aroundId)
            capabilities.cancelAround(loadingAround);
          if (loaded) {
            loadingAround = undefined;
            try {
              goTo(hit);
            } finally {
              interaction.end();
            }
            return;
          }
          // A match outside the loaded messages. Near ones are reached by
          // reading the timeline's next pages, so the list grows toward the
          // match and scrolls to it; a far one loads a window around it
          // first. Either way the bar shows it until the match is on screen,
          // the channel moves once, and Escape can stop it before it does.
          setRevealing(true);
          fireAndForget(
            (async () => {
              try {
                const extended =
                  !!contiguousDirection(aroundId) &&
                  (await extendToward(aroundId));
                interaction.span.setAttr(
                  'reveal.kind',
                  extended ? 'contiguous' : 'window'
                );
                if (reveal !== revealToken || !controller.isOpen()) return;
                if (!extended) {
                  loadingAround = aroundId;
                  await capabilities.prefetchAround(aroundId);
                }
              } finally {
                interaction.end();
              }
              if (reveal !== revealToken || !controller.isOpen()) return;
              loadingAround = undefined;
              goTo(hit);
            })(),
            'channel-find'
          );
        },
      };
    },
    {
      focusOnClose: options.focusMessageList,
      onClose: () => stopFinding(),
    }
  );

  // Each move to another match readies the ones after it.
  createEffect(
    on(
      () => controller.activeResult()?.messageId,
      (messageId) => {
        // The active match, for the large-channel suite and browser checks.
        const root = options.root();
        if (import.meta.env.DEV && root) {
          const hit = controller.activeResult();
          root.dataset.findActive = hit
            ? `${hit.threadId ? 'reply' : 'message'}:${hit.messageId}:${options.isMessageLoaded(hit.threadId ?? hit.messageId) ? 'loaded' : 'far'}`
            : '';
        }
        if (messageId) warmNext();
      },
      { defer: true }
    )
  );

  createFindHighlights({
    root: options.root,
    pattern: () => (controller.isOpen() ? pattern() : undefined),
    targets: rendered.targets,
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
  // The active match never gets ahead of what's on screen. A step moves to
  // the next match and reveals it; a held key's repeat that arrives while a
  // match is still being revealed (its window loading, its row rendering or
  // scrolling into view) or while a page is being read is dropped, never
  // queued. So a held key moves as fast as the channel can show matches,
  // and nothing moves once it is let go.
  const busy = () => revealing() || pageInFlight();
  // The count names the match on screen: while the next is revealed it
  // stays on the one shown before the step.
  const [shownBefore, setShownBefore] = createSignal(0);
  const shownIndex = () =>
    revealing() ? shownBefore() : controller.activeIndex();
  /** Takes a step at once, so the count never shows its index early. */
  const takeStep = (move: () => void) =>
    batch(() => {
      if (!revealing()) setShownBefore(controller.activeIndex());
      move();
    });
  // Older matches page in on the steps toward them (the bar's next). At the
  // end of the known matches a repeat only asks for the next page; a press
  // there waits for it, once, and moves one match when it lands.
  // A held key's steps, which a view may answer by rendering less around
  // each match while they last.
  const [holding, setHolding] = createSignal(false);
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  const noteHold = (step?: FindBarStep) => {
    if (!step?.repeat) return;
    setHolding(true);
    clearTimeout(holdTimer);
    holdTimer = setTimeout(() => setHolding(false), HOLD_REST_MS);
  };
  onCleanup(() => clearTimeout(holdTimer));
  function stepOlder(step?: FindBarStep) {
    noteHold(step);
    if (step?.repeat && busy()) return;
    if (atKnownEnd()) {
      if (!step?.repeat) pendingStep = true;
      afterStep();
      return;
    }
    takeStep(stepFromStart(controller.next));
    afterStep();
  }
  /** Stops what a step started: its page, its window load, its spinner. */
  function stopFinding() {
    pendingStep = false;
    revealToken += 1;
    if (loadingAround) capabilities.cancelAround(loadingAround);
    else if (revealing()) options.cancelReveal?.();
    loadingAround = undefined;
    stopWaiting?.();
    setRevealing(false);
  }
  const open = () => {
    const span = Telemetry.span('find.open');
    span.setAttr('view.kind', 'channel');
    span.setAttr('channel.id', options.channelId());
    controller.open();
    span.end();
  };
  return {
    ...controller,
    loadedOnly: () => loadedOnly(),
    isRevealing: revealing,
    shownIndex,
    isHolding: holding,
    setQuery: (value) => {
      // New text is a new find: a step on the old text goes nowhere.
      pendingStep = false;
      revealToken += 1;
      if (loadingAround) capabilities.cancelAround(loadingAround);
      loadingAround = undefined;
      stopWaiting?.();
      setRevealing(false);
      controller.setQuery(value);
    },
    open,
    next: stepOlder,
    previous: (step?: FindBarStep) => {
      noteHold(step);
      if (step?.repeat && busy()) return;
      pendingStep = false;
      takeStep(stepFromStart(controller.previous));
    },
    submit: stepOlder,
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
      const mentions = request()?.mentions ?? [];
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
          ...(mentions.length > 0 ? { mentions } : {}),
          sort: ChannelSortTimestamp.thread,
        },
      };
    },
    // A refused or failed page isn't asked again on its own: a server that
    // can't list mentions yet refuses that search every time.
    () => ({ enabled: !!request(), staleTime: SEARCH_STALE_MS, retry: false })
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
    const total = data.totalCount ?? hits.length;
    return {
      hits,
      total,
      complete: !query.hasNextPage,
      exact: total < INDEX_EXACT_COUNT,
    };
  });
  return {
    answer,
    isFetching: () => !!request() && query.isFetching,
    failed: () => !!request() && query.isError,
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

/** The Quick Access buckets of items a message can mention or attach. */
const ENTITY_BUCKETS = [
  'document',
  'note',
  'task',
  'snippet',
  'skill',
  'chat',
  'project',
  'database',
  'form',
  'channel',
  'email',
  'agent_session',
  'crm_company',
  'crm_contact',
  'routine',
] as const satisfies readonly Bucket[];

/** How the index names a mention of an item of `type`. */
function mentionKeyOf(type: string, id: string): string | undefined {
  const kind = ['task', 'snippet', 'skill', 'note'].includes(type)
    ? 'document'
    : type;
  const reference = messageReference(kind, id);
  return reference
    ? `${reference.entityType}:${reference.entityId}`
    : undefined;
}

/**
 * The items in the on-device cache whose names match `words`, read only while
 * there are words. Pages without Quick Access (a meeting's call chat) find no
 * items by name.
 */
function useMatchingEntities(
  words: Accessor<string>
): Accessor<readonly ChannelFindEntity[]> {
  const quickAccess = useOptionalQuickAccess();
  if (!quickAccess) return () => [];
  const list = quickAccess.useList({
    buckets: ENTITY_BUCKETS,
    searchTerm: words,
    enabled: () => !!words(),
    readsCache: () => !!words(),
  });
  return () =>
    list.items().flatMap((item) => {
      if (item.kind !== 'entity') return [];
      const name = item.data.name;
      if (!name) return [];
      const mentionKey = mentionKeyOf(item.data.type, item.id);
      return [{ id: item.id, name, ...(mentionKey ? { mentionKey } : {}) }];
    });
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
      senderName: messageSenderName,
      matchingEntities: (words) => useMatchingEntities(words),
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
      cancelAround: (messageId) =>
        queryClient.cancelQueries({
          queryKey: messageTimelineQueryOptions(parent(), messageId).queryKey,
        }),
    },
    options
  );
  isOpen = find.isOpen;
  return find;
}
