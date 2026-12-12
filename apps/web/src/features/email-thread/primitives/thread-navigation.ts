import type { ReplyType } from '@app/features/email-compose/core/reply-type';
import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { createCallback } from '@solid-primitives/rootless';
import { debounce } from '@solid-primitives/scheduled';
import {
  type Accessor,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import type {
  EmailThreadContext,
  EmailThreadHost,
} from '../context/email-thread-context';
import {
  adjacentStop,
  bottomCardIndex,
  nextThreadStop,
  shownStops,
  stepOverComposer,
  type ThreadStop,
  threadStopFromHover,
} from '../core/thread-stops';
import { isUnreadMessage, type NavDirection } from '../core/thread-window';
import { openEmailReplyComposerForMessage } from '../primitives/reply-actions';
import {
  hiddenMessagesControl,
  isTruncatedMiddleMessage,
  keyboardRevealDelta,
  leadingThrottle,
  listScrollBehavior,
  messageElement,
  nearestDelta,
  pageDelta,
  pageThenAdvanceDelta,
  revealMessageAfterLayout,
  type ScrollAlign,
  scrollToListEndDelta,
  scrollToListStartDelta,
  scrollToMessage,
  threadMessageIsExpanded,
} from '../primitives/scroll-to-message';
import type { EmailThreadState } from './email-thread-state';
import { createTargetMessageNavigation } from './target-message-navigation';

const TARGET_MESSAGE_HIGHLIGHT_MS = 800;
/** List navigation — keep within the 300ms UI motion budget (improve-animations). */
const SCROLL_ANIMATION_MS = 250;
const KEYBOARD_SCROLL_MS = 250;
/**
 * Focused controls whose own Space (activate, toggle, pick) wins over paging.
 * A focused link is left out: Space on a link scrolls in a browser too.
 */
const SPACE_CONTROL_SELECTOR =
  'button, summary, select, input, textarea, [contenteditable]:not([contenteditable="false"]), [role="button"], [role="checkbox"], [role="radio"], [role="switch"], [role="tab"], [role="option"], [role="combobox"], [role="listbox"], [role="slider"], [role^="menuitem"]';

/** Focused controls whose own Enter wins over replying, in an email body too. */
const ENTER_CONTROL_SELECTOR = 'button, [role="button"]';

/** The focused element, looking into an email body's shadow root. */
function focusedControl(): HTMLElement | undefined {
  let active = document.activeElement;
  while (active?.shadowRoot?.activeElement)
    active = active.shadowRoot.activeElement;
  return active instanceof HTMLElement && active.matches(ENTER_CONTROL_SELECTOR)
    ? active
    : undefined;
}

export function createThreadNavigation(
  props: { threadId: Accessor<string> },
  context: EmailThreadState,
  threadContext: EmailThreadContext,
  host: EmailThreadHost = {}
) {
  const isTouchDevice = threadContext.isTouch;
  const threadOrder = () => threadContext.order?.() ?? 'oldest';
  const setIsScrollingToMessage = context.setIsScrollingToMessage;
  const finishScrolling = debounce(
    () => setIsScrollingToMessage(false),
    SCROLL_ANIMATION_MS
  );
  const markScrolling = () => {
    setIsScrollingToMessage(true);
    finishScrolling();
  };
  onCleanup(() => {
    finishScrolling.clear();
    setIsScrollingToMessage(false);
  });

  const waitForQueryLoad = (signal: AbortSignal): Promise<void> => {
    if (signal.aborted || !context.query.isFetching()) return Promise.resolve();
    return new Promise((resolve) => {
      const finish = () => {
        clearInterval(checkInterval);
        signal.removeEventListener('abort', finish);
        resolve();
      };
      const checkInterval = setInterval(() => {
        if (!context.query.isFetching()) finish();
      }, 50);
      signal.addEventListener('abort', finish, { once: true });
    });
  };

  /**
   * Loads messages until the target message is found or no more messages available
   */
  const loadMessagesUntilFound = async (
    targetMessageId: string,
    signal: AbortSignal
  ): Promise<boolean> => {
    const ownerThreadId = props.threadId();
    while (!signal.aborted && props.threadId() === ownerThreadId) {
      const messages = context.messages.unfiltered();

      // Check if message exists in current batch
      const messageExists = messages.some(
        (m: EmailMessage) => m.db_id === targetMessageId
      );

      if (messageExists) return true;

      // No more messages to load
      if (!context.query.hasMore()) return false;

      // Load next batch and wait
      await context.query.fetchNextPage();
      await waitForQueryLoad(signal);
      if (context.messages.unfiltered().length <= messages.length) return false;
    }
    return false;
  };

  const fetchNextPage = async (signal: AbortSignal) => {
    if (
      !signal.aborted &&
      context.query.hasMore() &&
      !context.query.isFetching()
    ) {
      await context.query.fetchNextPage();
      await waitForQueryLoad(signal);
    }
  };

  const [keyboardSelecting, setKeyboardSelecting] = createSignal(false);
  const [listAnchor, setListAnchor] = createSignal<'title' | 'composer'>();
  let lastPointer = { x: Number.NaN, y: Number.NaN };
  let armedPointer: { x: number; y: number } | undefined;

  // Hand list navigation back to the pointer: arrow keys resume from whatever
  // the mouse is over. The selection itself survives, so a message reached with
  // the keyboard stays selected once the mouse moves.
  const releaseKeyboardPointer = () => {
    armedPointer = undefined;
    setKeyboardSelecting(false);
    setListAnchor(undefined);
    leaveHiddenChip();
  };

  /** Escape drops the selection too, not just the keyboard's claim on it. */
  const clearSelection = () => {
    releaseKeyboardPointer();
    context.messages.setFocused(undefined);
    releaseCardFocus();
  };

  // A clicked card keeps the browser's focus outline after the selection
  // leaves it. Hand the keyboard back to the thread, as arrows already do
  // from a button, so the selection is the only mark and its keys still work.
  const releaseCardFocus = () => {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement)) return;
    if (!active.hasAttribute('data-message-body-id')) return;
    if (!untrack(context.messagesListRef)?.contains(active)) return;
    host.focusContainer?.();
  };

  const armKeyboardPointer = () => {
    if (isTouchDevice()) return;
    setKeyboardSelecting(true);
    armedPointer = { x: lastPointer.x, y: lastPointer.y };
  };

  const leaveHiddenChip = () => {
    context.messages.setHiddenChipFocused(false);
    const list = untrack(context.messagesListRef);
    const button = list ? hiddenMessagesControl(list) : undefined;
    if (button && document.activeElement === button) {
      button.blur();
      host.focusContainer?.();
    }
  };

  /**
   * Performs scrolling to a message and updates focus.
   */
  const performScrollToMessage = (
    messageId: string,
    opts: {
      behavior?: ScrollBehavior;
      focus?: boolean;
      align?: ScrollAlign;
    } = {
      behavior: 'smooth',
      focus: true,
    }
  ) => {
    opts = { focus: true, behavior: 'smooth', align: 'nearest', ...opts };
    const messages = untrack(context.messages.list);
    const container = untrack(context.messagesListRef);

    if (!messages || !container) return false;

    const success = scrollToMessage(messageId, messages, container, {
      behavior: opts.behavior,
      align: opts.align,
    });

    if (!success) {
      finishScrolling.clear();
      setIsScrollingToMessage(false);
      return false;
    }

    if (opts.focus) {
      leaveHiddenChip();
      context.messages.setFocused(messageId);
    }

    markScrolling();
    if (context.messages.targetMessageId() === messageId) {
      targetNavigation.highlight({ threadId: props.threadId(), messageId });
    }

    return true;
  };

  const targetNavigation = createTargetMessageNavigation({
    highlightMs: TARGET_MESSAGE_HIGHLIGHT_MS,
    load: async ({ messageId, threadId }, signal) => {
      context.messages.setExpandedBodyId(messageId, true);
      const messages = untrack(context.messages.list);
      const initialIndex = messages.findIndex(
        (message) => message.db_id === messageId
      );
      if (initialIndex < 0) {
        if (!(await loadMessagesUntilFound(messageId, signal))) return false;
        await fetchNextPage(signal);
      } else if (initialIndex === 0) {
        await fetchNextPage(signal);
      }
      return !signal.aborted && props.threadId() === threadId;
    },
    position: ({ messageId }) =>
      performScrollToMessage(messageId, {
        behavior: 'instant',
        focus: true,
        align: 'start',
      }),
    release: ({ messageId }) => {
      if (context.messages.targetMessageId() === messageId)
        context.messages.clearTargetMessage();
    },
    onError: (error) => console.error('Error loading target message:', error),
  });
  onCleanup(targetNavigation.dispose);
  const [userOpenedMiddle, setUserOpenedMiddle] = createSignal(false);
  let previousThreadId: string | undefined;
  context.onInitialDataLoad(
    () => {
      const messageId = context.messages.targetMessageId();
      if (messageId)
        targetNavigation.navigate({ threadId: props.threadId(), messageId });
    },
    ({ threadId, messageId }) => {
      targetNavigation.syncTarget(
        messageId ? { threadId, messageId } : undefined
      );
      if (threadId !== previousThreadId) {
        previousThreadId = threadId;
        setUserOpenedMiddle(false);
        leaveHiddenChip();
      }
    }
  );

  const showMiddleMessages = createMemo(() => {
    if (userOpenedMiddle()) return true;
    const messages = context.messages.list();
    const openedLength = context.messages.openedLength();
    const focus = context.messages.focusedId();
    const target = context.messages.targetMessageId();
    for (let i = 0; i < messages.length; i++) {
      if (!isTruncatedMiddleMessage(i, openedLength)) continue;
      const id = messages[i]?.db_id;
      if (id && (id === focus || id === target)) return true;
      if (context.messages.shownUnread(messages[i])) return true;
      if (!isTouchDevice() && id && context.drafts.getDraftForMessage(id))
        return true;
    }
    return false;
  });

  let markdownDomRef: HTMLDivElement | undefined;
  // The newest open bottom reply: an older card keeps its reply after new mail
  // arrives. Without one, the last card's composer.
  const composerIndex = (messages: EmailMessage[]) => {
    for (let index = messages.length - 1; index >= 0; index--) {
      const id = messages[index]?.db_id;
      if (id && context.messages.bottomReplyOpenOn(id)) return index;
    }
    // The ref outlives a reply box that closed; only a mounted one counts.
    return markdownDomRef?.isConnected ? messages.length - 1 : undefined;
  };
  const composerEditor = () => {
    const messages = context.messages.list();
    const list = context.messagesListRef();
    const index = composerIndex(messages);
    const id = index === undefined ? undefined : messages[index]?.db_id;
    const card = id && list ? messageElement(list, messages, id) : undefined;
    return (
      card?.querySelector<HTMLElement>('[contenteditable="true"]') ??
      (markdownDomRef?.isConnected ? markdownDomRef : undefined)
    );
  };
  const tryKeyboardListScroll = leadingThrottle(KEYBOARD_SCROLL_MS);

  const scrollListBy = (list: HTMLElement, top: number) => {
    if (top === 0) return false;
    markScrolling();
    list.scrollBy({ top, behavior: listScrollBehavior() });
    return true;
  };

  const keyboardScrollListBy = (list: HTMLElement, top: number) => {
    if (top === 0) return false;
    if (!tryKeyboardListScroll()) return true;
    markScrolling();
    list.scrollBy({ top, behavior: listScrollBehavior() });
    return true;
  };

  const focusHiddenMessages = () => {
    const list = untrack(context.messagesListRef);
    if (!list) return false;
    const button = hiddenMessagesControl(list);
    if (!button) return false;
    context.messages.setFocused(undefined);
    context.messages.setHiddenChipFocused(true);
    scrollListBy(list, nearestDelta(list, button));
    return true;
  };

  const applyStop = (
    stop: ThreadStop | undefined,
    messages: EmailMessage[],
    list: HTMLElement
  ) => {
    if (!stop) return true;
    return match(stop)
      .with({ kind: 'title' }, () => {
        armKeyboardPointer();
        setListAnchor('title');
        context.messages.setFocused(undefined);
        const startDelta = scrollToListStartDelta(list);
        if (startDelta !== 0) return scrollListBy(list, startDelta);
        return true;
      })
      .with({ kind: 'hidden-chip' }, () => {
        armKeyboardPointer();
        setListAnchor(undefined);
        return focusHiddenMessages();
      })
      .with({ kind: 'message' }, ({ index }) => {
        const id = messages[index]?.db_id;
        if (!id) return false;
        armKeyboardPointer();
        setListAnchor(undefined);
        return performScrollToMessage(id, {
          behavior: 'smooth',
          focus: true,
        });
      })
      .with({ kind: 'composer' }, () => {
        armKeyboardPointer();
        setListAnchor('composer');
        leaveHiddenChip();
        context.messages.setFocused(undefined);
        composerEditor()?.focus();
        return true;
      })
      .exhaustive();
  };

  const navigateMessage = createCallback((dir: NavDirection, key?: string) => {
    const messages = context.messages.list();
    const list = context.messagesListRef();
    if (!messages?.length || !list) return false;

    // Arrow navigation owns focus, including when it only scrolls the current
    // card. Enter should act on that selection rather than the previous button.
    const control = focusedControl();
    if (control) {
      control.blur();
      host.focusContainer?.();
    }
    releaseCardFocus();

    const stops = shownStops({
      length: messages.length,
      openedLength: context.messages.openedLength(),
      showMiddle: showMiddleMessages(),
      composerAfter: composerIndex(messages),
      order: threadOrder(),
    });

    const keyboard = (() => {
      if (!keyboardSelecting()) return undefined;
      if (context.messages.hiddenChipFocused())
        return { kind: 'hidden-chip' } as const;
      const anchor = listAnchor();
      // A reply that handed the keyboard back selects its message.
      if (
        anchor === 'title' ||
        (anchor === 'composer' && !context.messages.focusedId())
      ) {
        return { kind: anchor } as const;
      }
      const focusedId = context.messages.focusedId();
      if (!focusedId) return undefined;
      const index = messages.findIndex(
        (message) => message.db_id === focusedId
      );
      return index >= 0 ? ({ kind: 'message', index } as const) : undefined;
    })();

    if (keyboard?.kind === 'message') {
      const focusedId = messages[keyboard.index]?.db_id;
      const focusedEl = focusedId
        ? messageElement(list, messages, focusedId)
        : undefined;
      if (focusedEl) {
        const revealDelta = keyboardRevealDelta(list, focusedEl, dir);
        if (revealDelta !== 0) return keyboardScrollListBy(list, revealDelta);

        const pageDelta = pageThenAdvanceDelta(list, focusedEl, dir);
        if (pageDelta !== 0) return keyboardScrollListBy(list, pageDelta);
      }

      if (
        dir === 'next' &&
        keyboard.index === bottomCardIndex(stops) &&
        keyboardSelecting()
      ) {
        const nextStop = adjacentStop(stops, keyboard, 'next');
        if (!nextStop || nextStop.kind === 'composer') {
          const endDelta = scrollToListEndDelta(list);
          if (endDelta !== 0) return keyboardScrollListBy(list, endDelta);
          return true;
        }
      }
    }

    const messageIds = messages.map((message) => message.db_id);
    const hover = threadStopFromHover(context.messages.hovered(), messageIds);
    // The pointer leads while it is over the list. With the pointer elsewhere,
    // arrows step off the selected card rather than re-entering at the end.
    const selectedId = context.messages.focusedId();
    const selectedIndex = selectedId ? messageIds.indexOf(selectedId) : -1;
    const cursor =
      hover ??
      (selectedIndex >= 0
        ? ({ kind: 'message', index: selectedIndex } as const)
        : undefined);

    return applyStop(
      stepOverComposer(
        stops,
        nextThreadStop({ stops, keyboard, hover: cursor, dir }),
        dir,
        key
      ),
      messages,
      list
    );
  });

  const navigateToPreviousMessage = (event?: KeyboardEvent) =>
    navigateMessage('prev', event?.key);
  const navigateToNextMessage = (event?: KeyboardEvent) =>
    navigateMessage('next', event?.key);

  // Space pages the list from wherever the keyboard is in the thread. Focus
  // usually sits on the host's frame around the list, outside its scroller, so
  // the browser's own Space has nothing to scroll. Paging is the user's scroll,
  // not a jump to a message, so older messages still load at the top.
  const pageList = (dir: 'prev' | 'next', event?: KeyboardEvent) => {
    // The key's own target, inside an email body's shadow root too. The
    // command menu runs the command with no event, while its field has focus.
    const target = event?.composedPath()[0];
    if (target instanceof Element && target.matches(SPACE_CONTROL_SELECTOR))
      return false;

    const list = untrack(context.messagesListRef);
    if (!list) return false;

    const top = pageDelta(list, dir);
    if (top === 0) return false;
    // A held key repeats faster than the smooth scroll settles; a tap always
    // pages, as the browser's Space does.
    if (!tryKeyboardListScroll() && event?.repeat) return true;
    list.scrollBy({ top, behavior: listScrollBehavior() });
    return true;
  };

  const getHotkeyTarget = () => {
    const messages = context.messages.list();
    if (messages.length === 0) return;

    const focusedId = context.messages.focusedId();
    const focusedMessage = focusedId
      ? messages.find((message) => message.db_id === focusedId)
      : undefined;
    const message = focusedMessage ?? messages.at(-1);
    if (!message?.db_id) return;

    return {
      message,
      isLastMessage: messages.at(-1)?.db_id === message.db_id,
    };
  };

  const isMessageRenderedExpanded = (
    target: NonNullable<ReturnType<typeof getHotkeyTarget>>
  ) => {
    const messageId = target.message.db_id;
    if (!messageId) return false;

    if (!context.messages.list().some((message) => message.db_id === messageId))
      return false;

    return threadMessageIsExpanded({
      shownExpanded: context.messages.shownExpanded(target.message),
      expansionOverride: context.messages.expandedBodyIds[messageId],
      isUnread: isUnreadMessage(target.message),
      hasDraft:
        !isTouchDevice() && !!context.drafts.getDraftForMessage(messageId),
    });
  };

  const openHotkeyTarget = (replyType: ReplyType) => {
    const target = getHotkeyTarget();
    if (!target) return false;
    // The reply answers the newest message, not the hidden-messages row.
    if (context.messages.hiddenChipFocused()) leaveHiddenChip();

    return openEmailReplyComposerForMessage({
      ctx: context,
      isTouch: threadContext.isTouch(),
      message: target.message,
      replyType,
      isLastMessage: target.isLastMessage,
    });
  };

  onMount(() => {
    if (!isTouchDevice()) {
      const onMove = (event: PointerEvent) => {
        lastPointer = { x: event.clientX, y: event.clientY };
        const armed = armedPointer;
        if (!armed) return;
        if (event.clientX === armed.x && event.clientY === armed.y) return;
        releaseKeyboardPointer();
      };
      window.addEventListener('pointermove', onMove);
      onCleanup(() => window.removeEventListener('pointermove', onMove));
    }
  });
  const activate = () => {
    if (context.messages.hiddenChipFocused()) {
      const messages = untrack(context.messages.list);
      const order = untrack(threadOrder);
      // The first revealed card below where the row was: after the oldest
      // card oldest first, after the one before the newest newest first.
      const aboveChip =
        order === 'newest' ? untrack(context.messages.openedLength) - 2 : 0;
      const next = adjacentStop(
        shownStops({ length: messages.length, showMiddle: true, order }),
        { kind: 'message', index: aboveChip },
        'next'
      );
      const nextId =
        next?.kind === 'message' ? messages[next.index]?.db_id : undefined;
      setUserOpenedMiddle(true);
      if (!nextId) {
        leaveHiddenChip();
        return true;
      }
      context.messages.setFocused(nextId);
      revealMessageAfterLayout(
        nextId,
        messages,
        untrack(context.messagesListRef)
      );
      return true;
    }

    // The host captures Enter before a focused button receives it. Let the
    // button activate itself instead of opening a reply on the thread.
    if (focusedControl()) return false;

    const focusedId = context.messages.focusedId();
    const target = getHotkeyTarget();

    if (focusedId && target?.message.db_id === focusedId) {
      if (!isMessageRenderedExpanded(target)) {
        context.messages.setExpandedBodyId(focusedId, true);
        revealMessageAfterLayout(
          focusedId,
          untrack(context.messages.list),
          untrack(context.messagesListRef)
        );
        return true;
      }

      return openEmailReplyComposerForMessage({
        ctx: context,
        isTouch: threadContext.isTouch(),
        message: target.message,
        replyType: 'reply-all',
        isLastMessage: target.isLastMessage,
      });
    }

    // No message focused: reply all to the latest message.
    return openHotkeyTarget('reply-all');
  };
  const cancel = () => {
    // Skip if focus is in an editable area (compose input handles its own Escape)
    const activeEl = document.activeElement;
    if (
      activeEl?.tagName === 'INPUT' ||
      activeEl?.tagName === 'TEXTAREA' ||
      activeEl?.getAttribute('contenteditable') === 'true'
    ) {
      return false;
    }

    if (context.messages.hiddenChipFocused()) {
      clearSelection();
      return true;
    }

    if (keyboardSelecting() && listAnchor()) {
      clearSelection();
      return true;
    }

    const focusedId = context.messages.focusedId();
    if (!focusedId) {
      if (keyboardSelecting()) {
        clearSelection();
        return true;
      }
      return false;
    }

    // If there's an active reply, just clear it (don't collapse the message)
    if (
      context.messages.sameMessage(
        context.messages.replyingToMessageId(),
        focusedId
      )
    ) {
      context.messages.setReplyingToMessageId(undefined);
      return true;
    }

    const target = getHotkeyTarget();
    if (target && isMessageRenderedExpanded(target)) {
      context.messages.setExpandedBodyId(focusedId, false);
      return true;
    }

    clearSelection();
    if (
      activeEl instanceof HTMLElement &&
      activeEl.closest(`[data-message-body-id="${CSS.escape(focusedId)}"]`)
    ) {
      activeEl.blur();
      host.focusContainer?.();
    }
    return true;
  };
  const markDone = () => context.archiveThreadAndAdvance();

  /** 'o' toggles the focused (or last) message open or closed. */
  const expandFocusedMessage = () => {
    const target = getHotkeyTarget();
    const messageId = target?.message.db_id;
    if (!target || !messageId) return false;
    const expand = !isMessageRenderedExpanded(target);
    context.messages.setExpandedBodyId(messageId, expand);
    if (expand) {
      revealMessageAfterLayout(
        messageId,
        untrack(context.messages.list),
        untrack(context.messagesListRef)
      );
    }
    return true;
  };

  /** 'shift+o' opens every message, including the collapsed middle run. */
  const expandAllMessages = () => {
    const messages = context.messages.list();
    if (messages.length === 0) return false;
    setUserOpenedMiddle(true);
    if (context.messages.hiddenChipFocused()) leaveHiddenChip();
    for (const message of messages) {
      if (message.db_id)
        context.messages.setExpandedBodyId(message.db_id, true);
    }
    return true;
  };

  onMount(() =>
    host.registerKeyboard?.({
      replyToFocusedMessage: () => openHotkeyTarget('reply'),
      forwardFocusedMessage: () => openHotkeyTarget('forward'),
      canActOnSender: context.canActOnSender,
      blockSender: context.blockSender,
      markDone,
      canMarkDone: context.canMarkDone,
      markNotDone: context.markThreadNotDone,
      isThreadDone: context.isThreadDone,
      canMarkNotDone: context.canMarkThreadNotDone,
      markUnread: context.markThreadUnread,
      markRead: context.markThreadRead,
      isThreadMarkedUnread: context.isThreadMarkedUnread,
      markSenderSignal: context.markSenderSignal,
      markSenderNoise: context.markSenderNoise,
      navigateToPreviousMessage,
      navigateToNextMessage,
      pageDown: (event) => pageList('next', event),
      pageUp: (event) => pageList('prev', event),
      activate,
      cancel,
      expandFocusedMessage,
      expandAllMessages,
    })
  );

  return {
    showMiddleMessages,
    keyboardSelecting,
    armKeyboardPointer,
    leaveHiddenChip,
    setUserOpenedMiddle,
    setMarkdownDomRef: (el: HTMLDivElement) => {
      markdownDomRef = el;
    },
  };
}
