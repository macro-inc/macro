import { fireAndForget } from '@core/util/fireAndForget';
import type { Accessor } from 'solid-js';
import { batch, createEffect, createMemo, createSignal, on } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { EmailRecipient } from '../../email-compose/core/email-recipient';
import type { LocalDraft } from '../../email-compose/core/local-draft';
import type { ReplyType } from '../../email-compose/core/reply-type';
import type { EmailMessage } from '../../email-message/core/email-message';
import type {
  ArchiveThreadOptions,
  EmailThreadContext,
  EmailThreadHost,
} from '../context/email-thread-context';
import type { EmailThread } from '../core/email-thread';
import { selectThreadMessages } from '../core/thread-messages';
import type { HoveredThreadStop } from '../core/thread-stops';
import {
  isUnreadMessage,
  lastOpenedIndex,
  type OpenTargetMessage,
  openedThreadLength,
} from '../core/thread-window';
import { hiddenMessagesControl } from './scroll-to-message';
import { createThreadDrafts } from './thread-drafts';
import { createThreadRecipients } from './thread-recipients';
import { createThreadSnapshot } from './thread-snapshot';

// How each message looked the first time the open thread showed it.
type FirstShown = {
  threadId: string;
  opened: readonly string[];
  seen: readonly string[];
  unread: readonly string[];
  expanded: readonly string[];
};

type NavigationTarget = {
  threadId: string;
  messageId: string | undefined;
  request?: string;
};

export type EmailThreadState = {
  isScrollingToMessage: Accessor<boolean>;
  setIsScrollingToMessage: (value: boolean) => void;
  registerMessagesList: (list: HTMLElement) => void;
  messagesListRef: Accessor<HTMLElement | undefined>;
  registerMessagesContainer: (container: HTMLElement) => void;
  messagesContainerRef: Accessor<HTMLElement | undefined>;

  recipientOptions: Accessor<EmailRecipient[]>;
  onRecipientsChange: (items: EmailRecipient[]) => void;

  drafts: {
    getDraftForMessage: (messageDbId: string) => EmailMessage | undefined;
    /** `draftId` names the draft discarded, when the caller knows it. */
    deleteDraftForMessage: (messageDbId: string, draftId?: string) => void;
    restoreDraftForMessage: (draft: EmailMessage) => void;
    /** The working-copy version a draft is shown at, when this device holds one. */
    localVersion: (
      draftId: string
    ) => Pick<LocalDraft, 'generation' | 'revision'> | undefined;
    initialDraftsSettled: Accessor<boolean>;
  };

  messages: {
    unfiltered: Accessor<EmailMessage[]>;
    list: Accessor<EmailMessage[]>;
    /** The identity a message's card keeps. A reply sent from here can be
     *  replaced by the server's copy under another id: it keeps the first of
     *  its ids the thread showed. */
    cardKey: (message: OpenTargetMessage) => string | undefined;
    /** The shown message an id stands for: itself while it shows, else the
     *  copy of its send shown in its place, such as the server's copy of a
     *  reply sent from here. */
    shownAs: (id: string | null | undefined) => string | undefined;
    /** Whether a reply, request or focus attached to one id belongs on the
     *  shown message `shown`: `shownAs(attached) === shown`. */
    sameMessage: (
      attached: string | null | undefined,
      shown: string | null | undefined
    ) => boolean;
    /** How many messages of `list`, oldest first, the thread opened with;
     *  later ones arrived while it was open. */
    openedLength: Accessor<number>;
    /** Unread now, or when the open thread first showed it: opening the
     *  thread marks it read, and the mail stays what the reader saw. */
    shownUnread: (message: OpenTargetMessage) => boolean;
    /** The thread's newest message, one that was the newest while the
     *  thread was open, and one it first showed unread or arriving after it
     *  opened. A reply the reader sends from here folds the ones they saw
     *  above it, as it always has. */
    shownExpanded: (message: OpenTargetMessage) => boolean;
    /** Seen above a reply the reader sent from here. */
    aboveSentReply: (message: OpenTargetMessage) => boolean;
    targetMessageId: Accessor<string | undefined>;
    clearTargetMessage: () => void;
    focusedId: Accessor<string | undefined>;
    setFocused: (messageId: string | undefined) => void;
    hiddenChipFocused: Accessor<boolean>;
    setHiddenChipFocused: (focused: boolean) => void;
    hovered: Accessor<HoveredThreadStop | undefined>;
    setHovered: (stop: HoveredThreadStop | undefined) => void;
    expandedBodyIds: Record<string, boolean>;
    setExpandedBodyId: (id: string, expanded: boolean) => void;
    isBodyExpanded: (id: string) => boolean;
    replyingToMessageId: Accessor<string | undefined>;
    setReplyingToMessageId: (id: string | undefined) => void;
    bottomReplyOpen: Accessor<boolean>;
    setBottomReplyOpen: (open: boolean) => void;
    /** A reply opened at the bottom of a message stays open on it after
     *  newer mail arrives, until it is sent or closed. */
    bottomReplyOpenOn: (messageId: string) => boolean;
    closeBottomReplyOn: (messageId: string) => void;
    // Sender emails (lowercased) with a CATEGORY_PERSONAL message in the thread
    personalSenders: Accessor<Set<string>>;
  };
  mobileReplyComposer: {
    open: Accessor<boolean>;
    messageId: Accessor<string | undefined>;
    setOpen: (open: boolean) => void;
    openForMessage: (id: string, rewrite?: boolean) => void;
    rewrite: Accessor<boolean>;
    close: () => void;
  };
  replyRequest: {
    messageId: Accessor<string | undefined>;
    replyType: Accessor<ReplyType | undefined>;
    set: (messageId: string, replyType: ReplyType) => void;
    clear: () => void;
  };
  thread: Accessor<EmailThread | undefined>;
  permissions: Accessor<{
    isOwner: boolean;
    /** Owners, and recipients the thread was shared with at edit access,
     *  who reply from their own inbox. */
    canReply: boolean;
  }>;

  query: {
    hasMore: Accessor<boolean>;
    isFetching: Accessor<boolean>;
    fetchNextPage: () => Promise<void>;
    refetch: () => Promise<void>;
  };

  archiveThread: (opts?: ArchiveThreadOptions) => boolean;
  /** Closes an embedded thread back to its list, when the host has one. */
  returnToList?: () => void;
  /** Marks the thread done and opens the next one in the host's list. Once a
   *  reply sent here marked it done, only opens the next one. */
  archiveThreadAndAdvance: (opts?: ArchiveThreadOptions) => boolean;
  /** Marks the thread done for a reply sent here, staying on the thread. */
  archiveThreadAfterSend: (opts?: ArchiveThreadOptions) => boolean;
  /** Mark done has something to do: the thread is not done, or a reply sent
   *  here marked it done and the host has a list to move on in. */
  canMarkDone: Accessor<boolean>;
  /** True when the thread is archived, i.e. currently marked done. */
  isThreadDone: Accessor<boolean>;
  /** True when the done state can actually be reversed — see
   *  `markThreadNotDone`. */
  canMarkThreadNotDone: Accessor<boolean>;
  /** Unarchives a done thread and restores its notifications. */
  markThreadNotDone: () => boolean;
  /** True when the user marked the open thread unread. Resets to false per
   *  thread — viewing marks it read, so the toggle starts at Mark Unread. */
  isThreadMarkedUnread: Accessor<boolean>;
  /** True when the user re-marked the open thread read, as opposed to the
   *  mark-as-read that viewing it queues. Resets to false per thread. */
  isThreadMarkedRead: Accessor<boolean>;
  /** Marks the open thread unread; the toggle then offers Mark Read. */
  markThreadUnread: () => boolean;
  /** Re-marks the thread read after a mark-unread. */
  markThreadRead: () => boolean;
  /** Marks the thread read for mail that arrived while it was open, once
   *  that mail is on screen: as opening it does, under "Mark as read when
   *  opened", unless the reader marked the thread unread here. */
  markArrivalSeen: () => boolean;
  /** True when a sender other than the viewer exists for the sender actions
   *  to target. False on a thread the viewer sent alone. */
  canActOnSender: Accessor<boolean>;
  blockSender: () => boolean;
  markSenderSignal: () => boolean;
  markSenderNoise: () => boolean;
  initialLoadComplete: Accessor<boolean>;
  onInitialDataLoad: (
    callback: () => void,
    onTargetChange: (target: NavigationTarget) => void
  ) => void;
};

export function createEmailThreadState(
  threadContext: EmailThreadContext,
  host: EmailThreadHost = {},
  keptDrafts?: Accessor<readonly string[]>
): EmailThreadState {
  const threadSnapshot = createThreadSnapshot(threadContext.source);
  const selected = createMemo(() => {
    const thread = threadSnapshot();
    return thread ? selectThreadMessages(thread) : undefined;
  });
  // A message's default expansion is decided the first time the open thread
  // shows it: expanded if it was the newest or unread then, or arrived after
  // the thread opened. One that becomes the newest later, when a newer one is
  // deleted, opens then and stays open too. Opening a thread marks its mail
  // read before a cached copy's missing messages load, so arrivals can't be
  // told apart by their read state. Mail that lands later, the read mark, or
  // mail read on another device then never fold a card the reader already
  // sees, and the hidden run keeps the messages the thread opened with.
  const firstShown = createMemo<FirstShown | undefined>((previous) => {
    const thread = selected();
    // The snapshot keeps a thread through its own reloads, so none means
    // another thread is loading: coming back is a new open.
    if (!thread) return undefined;
    const same = previous?.threadId === thread.db_id;
    const seen = same ? previous.seen : [];
    const fresh = thread.filtered.filter(
      (message) => message.db_id && !seen.includes(message.db_id)
    );
    const newestId = thread.filtered.at(-1)?.db_id;
    if (
      same &&
      fresh.length === 0 &&
      (!newestId || previous.expanded.includes(newestId))
    )
      return previous;
    const opened = same
      ? previous.opened
      : fresh.map((message) => message.db_id);
    const openedIndex = lastOpenedIndex(thread.filtered, opened);
    const expandedWhenShown = (message: EmailMessage) =>
      message.db_id === newestId ||
      (opened.length > 0 && thread.filtered.indexOf(message) > openedIndex);
    const expanded = [
      ...(same ? previous.expanded : []),
      ...fresh.filter(expandedWhenShown).map((message) => message.db_id),
    ];
    if (newestId && !expanded.includes(newestId)) expanded.push(newestId);
    return {
      threadId: thread.db_id,
      opened,
      seen: [...seen, ...fresh.map((message) => message.db_id)],
      unread: [
        ...(same ? previous.unread : []),
        ...fresh.filter(isUnreadMessage).map((message) => message.db_id),
      ],
      expanded,
    };
  });
  // A reply the reader sends from here folds the cards they had seen above
  // it, as it always has. Mail shown after the reply, and mail they sent
  // from elsewhere, keep what the thread showed. The server's copy of a reply
  // can replace the one shown while it was sent under another id, so a reply
  // counts from the first of its ids the thread showed.
  const aboveOwnReply = createMemo<readonly string[]>(() => {
    const shown = firstShown();
    const sends = threadContext.source.sends?.() ?? [];
    if (!shown || sends.length === 0) return [];
    const messages = selected()?.filtered ?? [];
    let reply: { index: number; shownAt: number } | undefined;
    for (const ids of sends) {
      if (ids.some((id) => shown.opened.includes(id))) continue;
      const index = messages.findLastIndex((message) =>
        ids.includes(message.db_id)
      );
      const shownAt = Math.min(
        ...ids.map((id) => shown.seen.indexOf(id)).filter((at) => at >= 0)
      );
      if (index < 0 || !Number.isFinite(shownAt)) continue;
      if (!reply || shownAt > reply.shownAt) reply = { index, shownAt };
    }
    if (!reply) return [];
    const { index, shownAt } = reply;
    return messages
      .slice(0, index)
      .filter((message) => {
        const at = shown.seen.indexOf(message.db_id);
        return at >= 0 && at < shownAt;
      })
      .map((message) => message.db_id);
  });
  const keptFromFirstShown = (
    ids: readonly string[] | undefined,
    message: OpenTargetMessage
  ) => !!message.db_id && !!ids?.includes(message.db_id);
  // Every id one message has had across this device's sends: a send undone
  // and sent again shares an id with the first.
  const sendGroups = createMemo(() => {
    const groups = new Map<string, readonly string[]>();
    for (const send of threadContext.source.sends?.() ?? []) {
      const ids = new Set(send);
      for (const id of send)
        for (const other of groups.get(id) ?? []) ids.add(other);
      const group = [...ids];
      for (const id of group) groups.set(id, group);
    }
    return groups;
  });
  const sendIds = (id: string): readonly string[] =>
    sendGroups().get(id) ?? [id];
  const sendKey = (id: string) => {
    const ids = sendIds(id);
    if (ids.length === 1) return id;
    const seen = firstShown()?.seen ?? [];
    const shown = ids.filter((other) => seen.includes(other));
    shown.sort((a, b) => seen.indexOf(a) - seen.indexOf(b));
    return shown[0] ?? id;
  };
  const cardKeys = createMemo(() => {
    const keys = new Map<string, string>();
    const ids = (selected()?.filtered ?? []).flatMap((message) =>
      message.db_id ? [message.db_id] : []
    );
    // Should both copies of one send show, the copy under the shared key
    // keeps it and the other keeps a card of its own.
    for (const id of ids) if (sendKey(id) === id) keys.set(id, id);
    const taken = new Set(keys.values());
    for (const id of ids) {
      if (keys.has(id)) continue;
      const key = sendKey(id);
      const kept = taken.has(key) ? `${key}:${id}` : key;
      taken.add(kept);
      keys.set(id, kept);
    }
    return keys;
  });
  const sameSend = (a: string, b: string) =>
    (threadContext.source.sends?.() ?? []).some(
      (send) => send.includes(a) && send.includes(b)
    );
  // A reply undone and sent again is a new send, and a copy shown beside
  // another keeps a card of its own: neither stands in for the other.
  const shownAs = (id: string | null | undefined) => {
    if (!id) return undefined;
    const shown = selected()?.filtered ?? [];
    if (shown.some((message) => message.db_id === id)) return id;
    const key = sendKey(id);
    return shown.find(
      (message) =>
        !!message.db_id &&
        cardKeys().get(message.db_id) === key &&
        sameSend(id, message.db_id)
    )?.db_id;
  };
  const sameMessage = (
    attached: string | null | undefined,
    shown: string | null | undefined
  ) =>
    !!attached &&
    !!shown &&
    (attached === shown || shownAs(attached) === shown);
  const [isScrollingToMessage, setIsScrollingToMessage] = createSignal(false);
  const [focusedMessageId, setFocusedMessageId] = createSignal<string>();
  // A focused sent reply stays focused when the server's copy takes its place.
  const focusedId = createMemo(() => {
    const id = focusedMessageId();
    return shownAs(id) ?? id;
  });
  const [hiddenChipFocused, setHiddenChipFocused] = createSignal(false);
  const [hoveredStop, setHoveredStop] = createSignal<HoveredThreadStop>();
  const [replyingToMessageId, setReplyingToMessageId] = createSignal<string>();
  const [bottomReplies, setBottomReplies] = createSignal<{
    threadId: string;
    messageIds: readonly string[];
  }>();
  // An open reply belongs to the message it was opened on, even when sending
  // or new mail adds a newer last message to the thread.
  const bottomReplyOpenOn = (messageId: string) => {
    const replies = bottomReplies();
    return (
      !!replies &&
      replies.threadId === selected()?.db_id &&
      replies.messageIds.some((id) => sameMessage(id, messageId))
    );
  };
  const bottomReplyOpen = () => {
    const messageId = selected()?.filtered.at(-1)?.db_id;
    return !!messageId && bottomReplyOpenOn(messageId);
  };
  // Replies are kept for one thread: a write for another thread, or a close
  // while none is shown, drops the rest.
  const setBottomReplyOn = (messageId: string, open: boolean) => {
    const threadId = selected()?.db_id;
    if (!threadId) {
      setBottomReplies(undefined);
      return;
    }
    setBottomReplies((replies) => {
      const kept =
        replies?.threadId === threadId
          ? replies.messageIds.filter((id) => !sameMessage(id, messageId))
          : [];
      return { threadId, messageIds: open ? [...kept, messageId] : kept };
    });
  };
  const setBottomReplyOpen = (open: boolean) => {
    const messageId = selected()?.filtered.at(-1)?.db_id;
    if (messageId) setBottomReplyOn(messageId, open);
    else if (!open) setBottomReplies(undefined);
  };
  const [rewriteMobileDraft, setRewriteMobileDraft] = createSignal(false);
  const [mobileReplyComposerOpen, setMobileReplyComposerOpen] =
    createSignal(false);
  const [mobileReplyComposerMessageId, setMobileReplyComposerMessageId] =
    createSignal<string>();
  const [replyRequest, setReplyRequest] = createSignal<{
    messageId: string;
    replyType: ReplyType;
  }>();
  const [expandedMessageBodyIds, setExpandedMessageBodyIds] = createStore<
    Record<string, boolean>
  >({});
  // Identity distinguishes returning to a previously cleared deep link from
  // continuing to display it after its highlight has expired.
  const navigationTarget = createMemo(
    () => ({
      threadId: threadContext.source.id(),
      messageId: host.targetMessageId?.(),
      request: host.targetRequest?.(),
    }),
    undefined,
    {
      equals: (a, b) =>
        a.threadId === b.threadId &&
        a.messageId === b.messageId &&
        a.request === b.request,
    }
  );
  const [clearedTarget, setClearedTarget] = createSignal<NavigationTarget>();
  const [handledTarget, setHandledTarget] = createSignal<NavigationTarget>();
  const targetMessageId = () =>
    clearedTarget() === navigationTarget()
      ? undefined
      : navigationTarget().messageId;
  const hasHandledTarget = () => handledTarget() === navigationTarget();

  const threadDrafts = createThreadDrafts(
    selected,
    keptDrafts,
    () => threadContext.source.refusedDiscards?.() ?? [],
    () => threadContext.source.liveDrafts?.() ?? []
  );
  // A reply to a sent message answers the server's id, even while the thread
  // still shows that message under the id it was sent under. It belongs to
  // the card that copy stands in for, as an open reply does.
  const drafts = {
    ...threadDrafts,
    getDraftForMessage: (messageId: string) =>
      threadDrafts.getDraftForMessage(messageId) ??
      sendIds(messageId)
        .filter((id) => id !== messageId && sameMessage(id, messageId))
        .map((id) => threadDrafts.getDraftForMessage(id))
        .find((draft) => !!draft),
    deleteDraftForMessage: (messageId: string, draftId?: string) => {
      for (const id of sendIds(messageId))
        if (
          id === messageId ||
          sameMessage(id, messageId) ||
          sameMessage(messageId, id)
        )
          threadDrafts.deleteDraftForMessage(id, draftId);
    },
    localVersion: (draftId: string) =>
      threadContext.source.localDraftVersion?.(draftId),
  };

  const recipients = createThreadRecipients(
    threadContext.recipients,
    () => selected()?.messages
  );

  const [messagesListRef, setMessagesListRef] = createSignal<
    HTMLDivElement | undefined
  >(undefined);
  const [messagesContainerRef, setMessagesContainerRef] = createSignal<
    HTMLDivElement | undefined
  >(undefined);

  /** Selecting a message clears the hidden-chip stop explicitly (no createEffect). */
  const setFocused = (messageId: string | undefined) => {
    if (messageId) {
      setHiddenChipFocused(false);
      const list = messagesListRef();
      const button = list ? hiddenMessagesControl(list) : undefined;
      if (button && document.activeElement === button) {
        button.blur();
        host.focusContainer?.();
      }
    }
    setFocusedMessageId(messageId);
  };

  const onInitialDataLoad: EmailThreadState['onInitialDataLoad'] = (
    callback,
    onTargetChange
  ) => {
    let previousTarget: NavigationTarget | undefined;
    const ready = () =>
      !threadContext.source.isFetching() &&
      (!threadContext.isTouch() || host.isActive?.() !== false) &&
      !!messagesListRef() &&
      ((!!messagesContainerRef() && !!selected()?.db_id) ||
        !threadContext.source.hasMore());
    // One boundary from reactive route/query/DOM readiness into navigation.
    // Cancel the previous target even while fetching or hidden on mobile.
    createEffect(
      on(
        [navigationTarget, hasHandledTarget, ready],
        ([target, handled, ready]) => {
          if (target !== previousTarget) {
            previousTarget = target;
            onTargetChange(target);
          }
          if (handled || !ready) return;
          callback();
          setHandledTarget(target);
        }
      )
    );
  };

  const commands = threadContext.createCommands(threadSnapshot);
  const archiveUnlessCancelled = (opts?: ArchiveThreadOptions) =>
    !opts?.cancelled?.() && commands.archiveThread(opts);
  // A send resolves after a round trip; by then the user may have moved on.
  // The host advances only from this thread; otherwise it is marked done
  // where it is.
  const advanceFrom = async (
    navigation: NonNullable<typeof host.listNavigation>,
    threadId: string,
    opts?: ArchiveThreadOptions
  ) => {
    const archived = await navigation.markDone(
      (step) => archiveUnlessCancelled({ ...opts, ...step }),
      threadId
    );
    if (!archived) archiveUnlessCancelled({ ...opts, navigate: false });
  };
  // A plain send marks the thread done without leaving it, so Mark done would
  // find nothing to do. On the thread a send marked done here, it moves on to
  // the email it would have opened instead. The mark lasts while that thread
  // stays open here and done: opening another thread, or the thread coming
  // back to the inbox (Undo, Mark as not done, a failed send), spends it.
  const [sentDone, setSentDone] = createSignal<{ threadId: string }>();
  let spentMark: { threadId: string } | undefined;
  let doneMark: { threadId: string } | undefined;
  const liveSentDone = createMemo(() => {
    const mark = sentDone();
    if (!mark || mark === spentMark) return undefined;
    const done = commands.isThreadDone();
    if (
      threadContext.source.id() !== mark.threadId ||
      (!done && doneMark === mark)
    ) {
      spentMark = mark;
      return undefined;
    }
    if (!done) return undefined;
    doneMark = mark;
    return mark;
  });
  const archiveThreadAfterSend = (opts?: ArchiveThreadOptions) => {
    const threadId = threadContext.source.id();
    const archived = commands.archiveThread(opts);
    if (archived && threadId) setSentDone({ threadId });
    return archived;
  };
  const movesOnFromSentDone = () => {
    const navigation = host.listNavigation;
    return (
      !!navigation &&
      !!liveSentDone() &&
      (navigation.canNext() || navigation.canPrevious())
    );
  };
  const canMarkDone = () => !commands.isThreadDone() || movesOnFromSentDone();
  const archiveThreadAndAdvance = (opts?: ArchiveThreadOptions) => {
    const navigation = host.listNavigation;
    const threadId = threadContext.source.id();
    if (!navigation || !threadId) return archiveUnlessCancelled(opts);
    if (movesOnFromSentDone()) {
      // The send already archived it: step on as Mark done does.
      fireAndForget(
        navigation.markDone(() => !opts?.cancelled?.(), threadId),
        'email-thread'
      );
      return true;
    }
    fireAndForget(advanceFrom(navigation, threadId, opts), 'email-thread');
    return true;
  };

  return {
    registerMessagesList: setMessagesListRef,
    registerMessagesContainer: setMessagesContainerRef,
    thread: selected,
    recipientOptions: recipients.options,
    onRecipientsChange: recipients.add,
    ...commands,
    returnToList: host.returnToList,
    archiveThreadAndAdvance,
    archiveThreadAfterSend,
    canMarkDone,
    messagesContainerRef,
    messagesListRef,
    query: {
      hasMore: threadContext.source.hasMore,
      fetchNextPage: threadContext.source.fetchOlder,
      isFetching: () =>
        threadContext.source.isLoading() ||
        threadContext.source.isFetchingOlder(),
      refetch: threadContext.source.refresh,
    },
    drafts,
    messages: {
      focusedId,
      setFocused,
      hiddenChipFocused,
      setHiddenChipFocused,
      hovered: hoveredStop,
      setHovered: setHoveredStop,
      targetMessageId,
      clearTargetMessage: () => setClearedTarget(navigationTarget()),
      list: createMemo(() => selected()?.filtered ?? []),
      cardKey: (message) =>
        message.db_id
          ? (cardKeys().get(message.db_id) ?? sendKey(message.db_id))
          : undefined,
      shownAs,
      sameMessage,
      openedLength: createMemo(() =>
        openedThreadLength(selected()?.filtered ?? [], firstShown()?.opened)
      ),
      shownUnread: (message) =>
        isUnreadMessage(message) ||
        keptFromFirstShown(firstShown()?.unread, message),
      shownExpanded: (message) =>
        !!message.db_id &&
        !aboveOwnReply().includes(message.db_id) &&
        (keptFromFirstShown(firstShown()?.expanded, message) ||
          keptFromFirstShown(firstShown()?.unread, message)),
      aboveSentReply: (message) =>
        !!message.db_id && aboveOwnReply().includes(message.db_id),
      unfiltered: createMemo(() => selected()?.messages ?? []),
      // Google's CATEGORY_PERSONAL classification is inconsistent across
      // identical messages, so promote it per-sender across the thread
      personalSenders: createMemo(() => {
        const senders = new Set<string>();
        for (const message of selected()?.messages ?? []) {
          const email = message.from?.email?.toLowerCase();
          if (!email) continue;
          if (message.labels.some((l) => l.name === 'CATEGORY_PERSONAL')) {
            senders.add(email);
          }
        }
        return senders;
      }),
      expandedBodyIds: expandedMessageBodyIds,
      setExpandedBodyId: setExpandedMessageBodyIds,
      isBodyExpanded: (id: string) => expandedMessageBodyIds[id] ?? false,
      replyingToMessageId,
      setReplyingToMessageId,
      bottomReplyOpen,
      setBottomReplyOpen,
      bottomReplyOpenOn,
      closeBottomReplyOn: (messageId) => setBottomReplyOn(messageId, false),
    },
    mobileReplyComposer: {
      open: mobileReplyComposerOpen,
      rewrite: rewriteMobileDraft,
      messageId: mobileReplyComposerMessageId,
      setOpen: setMobileReplyComposerOpen,
      openForMessage: (id: string, rewrite = false) => {
        setRewriteMobileDraft(rewrite);
        setMobileReplyComposerMessageId(id);
        setMobileReplyComposerOpen(true);
      },
      close: () =>
        batch(() => {
          setMobileReplyComposerOpen(false);
          setMobileReplyComposerMessageId(undefined);
        }),
    },
    replyRequest: {
      messageId: () => replyRequest()?.messageId,
      replyType: () => replyRequest()?.replyType,
      set: (messageId: string, replyType: ReplyType) => {
        setReplyRequest({ messageId, replyType });
      },
      clear: () => {
        setReplyRequest(undefined);
      },
    },
    permissions: () => {
      const accessLevel = selected()?.access_level;
      return {
        isOwner: accessLevel === 'owner',
        canReply: accessLevel === 'owner' || accessLevel === 'edit',
      };
    },
    initialLoadComplete: hasHandledTarget,
    onInitialDataLoad,
    isScrollingToMessage,
    setIsScrollingToMessage,
  };
}
