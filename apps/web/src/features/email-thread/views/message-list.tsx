import { useOptionalGlobalNotificationSource } from '@components/app/GlobalAppState';
import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import { MessageReadVisibilityProvider } from '@notifications/components/MessageReadVisibility';
import {
  markNotificationsForEntityAsReadInBackground,
  shownUnseenNotificationIds,
} from '@notifications/notification-helpers';
import { Key } from '@solid-primitives/keyed';
import { cn, Layer } from '@ui';
import { CollapseTransition } from '@ui/components/CollapseTransition';
import {
  createEffect,
  createMemo,
  createSelector,
  createSignal,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import { EmailThreadTitle } from '../components/email-thread-title';
import { useEmailThreadState } from '../context/email-thread-state-context';
import { useEmailThreadViewContext } from '../context/email-thread-view-context';
import { isUnreadMessage, shownMessageOrder } from '../core/thread-window';
import {
  createArrivalReads,
  useArrivalSeen,
} from '../primitives/arrival-reads';
import {
  fetchOlderMessages,
  isTruncatedMiddleMessage,
  listNeedsOlderPage,
  threadMessageIsExpanded,
  truncatedMiddleCount,
} from '../primitives/scroll-to-message';
import { MessageContainer } from './message-container';

interface MessageListProps {
  initialLoadComplete: boolean;
  markdownDomRef?: (ref: HTMLDivElement) => void | HTMLDivElement;
  title?: string;
  /**
   * Full-frame mobile: when nothing is in flow below the list (the collapsed
   * reply buttons float in the accessory region), the list carries the bottom
   * inset in-scroll so the last message rests above the floating chrome.
   */
  underScrollsBottom?: boolean;
  showMiddleMessages: boolean;
  hiddenChipFocused: boolean;
  allowRowHover: boolean;
  onHiddenChipFocus: () => void;
  onOpenMiddle: () => void;
}

export function MessageList(props: MessageListProps) {
  const getIsScrollingToMessage = () => context.isScrollingToMessage();
  const context = useEmailThreadState();
  const viewContext = useEmailThreadViewContext();
  // One selected message at a time, whether it was reached by click, tab, or
  // arrow keys — they all write the same focused id.
  const isSelectedSelector = createSelector(
    context.messages.focusedId,
    (a, b) => !!a && !!b && a === b
  );
  const hiddenCount = createMemo(() =>
    truncatedMiddleCount(context.messages.openedLength())
  );
  const order = () => viewContext.thread.order?.() ?? 'oldest';
  const newestFirst = () => order() === 'newest';
  const shownMessages = createMemo(() =>
    shownMessageOrder(context.messages.list(), order())
  );
  // Older pages join the end the list shows them at: the top oldest first,
  // where the list keeps the reader's place, and the bottom newest first.
  const loadOlder = (list: HTMLElement) =>
    fireAndForget(
      fetchOlderMessages(list, context.query.fetchNextPage, {
        keepPlace: !newestFirst(),
      }),
      'email-thread'
    );
  const splitPanel = useSplitPanel();
  // On touch the split header floats over the top of the list, and the reply
  // buttons over its bottom when nothing is in flow below it, as in a channel:
  // mail under them is not on screen yet.
  const readInsets = () =>
    viewContext.thread.isTouch()
      ? {
          start: splitPanel?.contentOffsetTop() ?? 0,
          end: props.underScrollsBottom ? FloatRegions.hostHeight() : 0,
        }
      : { start: 0, end: 0 };
  const notificationSource = useOptionalGlobalNotificationSource();
  const threadId = () => context.thread()?.db_id;
  const arrivalReads = createArrivalReads({
    threadId,
    arrivals: () =>
      context.messages.list().slice(context.messages.openedLength()),
    unseenNotificationIds: () => {
      const id = threadId();
      return notificationSource && id
        ? shownUnseenNotificationIds(notificationSource, {
            type: 'email_thread',
            id,
          })
        : [];
    },
    markThreadSeen: () => context.markArrivalSeen(),
    markNotificationsRead: async () => {
      const id = threadId();
      if (!notificationSource || !id) return;
      await markNotificationsForEntityAsReadInBackground(notificationSource, {
        type: 'email_thread',
        id,
      });
    },
  });
  createEffect(() => {
    const list = context.messagesListRef();
    if (!list) return;

    const applyHeight = () => {
      list.style.setProperty('--thread-height', `${list.clientHeight}px`);
    };

    const maybeFetchOlder = () => {
      if (
        !listNeedsOlderPage({
          initialLoadComplete: props.initialLoadComplete,
          isScrollingToMessage: getIsScrollingToMessage(),
          isFetching: context.query.isFetching(),
          hasMore: context.query.hasMore(),
          scrollHeight: list.scrollHeight,
          clientHeight: list.clientHeight,
        })
      ) {
        return;
      }
      loadOlder(list);
    };

    applyHeight();
    maybeFetchOlder();
    const observer = new ResizeObserver(() => {
      applyHeight();
      maybeFetchOlder();
    });
    observer.observe(list);
    onCleanup(() => observer.disconnect());
  });

  return (
    <div
      class={cn(
        'pt-4 pb-6 w-full flex flex-col items-center gap-2 overflow-y-scroll overflow-x-hidden [overflow-anchor:none] scrollbar-hidden text-sm scroll-pt-4 scroll-pb-4 scroll-smooth motion-reduce:scroll-auto',
        'touch:pt-[calc(var(--mobile-content-inset-top,0)+0.5rem)] mobile:gap-0',
        // The in-scroll insets only clear the floating chrome at the ends of
        // the list. Every alignment in between — focusing a card, revealing one
        // that just grew, keyboard paging — lands against the scrollport edges,
        // so scroll-padding has to describe the same chrome or a card gets
        // parked underneath it with its attachments out of reach.
        'touch:scroll-pt-[calc(var(--mobile-content-inset-top,0px)+1rem)] touch:scroll-pb-[calc(var(--mobile-content-inset-bottom,0px)+1rem)]',
        props.underScrollsBottom &&
          'touch:pb-[calc(var(--mobile-content-inset-bottom,0)+1.5rem)]'
      )}
      ref={context.registerMessagesList}
      onscroll={(e) => {
        const list = e.currentTarget;

        if (getIsScrollingToMessage() || !props.initialLoadComplete) return;

        const distanceToOldest = newestFirst()
          ? list.scrollHeight - list.clientHeight - list.scrollTop
          : list.scrollTop;

        if (
          distanceToOldest <= 300 &&
          !context.query.isFetching() &&
          context.query.hasMore()
        ) {
          loadOlder(list);
        }
      }}
    >
      {/* Desktop pins the subject and participants above this list; touch
          scrolls the subject with the messages. */}
      <Show when={viewContext.thread.isTouch() && props.title}>
        {(title) => (
          <div class="shrink-0 w-full flex justify-center">
            <div class="macro-message-width macro-message-padding w-full pt-6 pb-3">
              <EmailThreadTitle
                onCopy={viewContext.copySubject}
                title={title()}
                copyReveal="always"
                class="text-xl pt-1 pb-0"
              />
            </div>
          </div>
        )}
      </Show>
      <MessageReadVisibilityProvider
        root={context.messagesListRef}
        insets={readInsets}
      >
        <Layer depth={1}>
          <StaticMarkdownContext>
            {/* Key by the card's identity so prepends, refetches and the
              server's copy of a sent reply keep per-row state. */}
            <Key
              each={shownMessages()}
              by={(message) => context.messages.cardKey(message)}
            >
              {(message) => {
                const chronologicalIndex = createMemo(() =>
                  context.messages
                    .list()
                    .findIndex((item) => item.db_id === message().db_id)
                );
                const normalizedIndex = createMemo(() => {
                  // The element at the 0th index isn't actually the first message
                  // if there is more data to load so we return -1 so that `isFirstMessage`
                  // evaluates to false. This fixes an issue with the "first" message' full
                  // html to show in `EmailMessageBody`
                  if (chronologicalIndex() === 0 && context.query.hasMore()) {
                    return -1;
                  }

                  return chronologicalIndex();
                });

                const isLastMessage = createMemo(() => {
                  return (
                    chronologicalIndex() ===
                    (context.messages.list().length ?? 0) - 1
                  );
                });
                const hideMiddle = createMemo(() => {
                  return (
                    !props.showMiddleMessages &&
                    isTruncatedMiddleMessage(
                      chronologicalIndex(),
                      context.messages.openedLength()
                    )
                  );
                });

                // A message with an in-progress draft reply stays expanded so the
                // draft (inline on desktop, a preview on touch) remains visible
                // even after newer messages arrive. A touch preview leaves with
                // a draft discarded in another tab.
                const hasDraft = createMemo(() => {
                  const messageId = message().db_id;
                  if (!messageId) return false;
                  const draft = context.drafts.getDraftForMessage(messageId);
                  return (
                    !!draft &&
                    !(
                      viewContext.thread.isTouch() &&
                      viewContext.thread.source
                        .discardedDrafts?.()
                        .has(draft.db_id)
                    )
                  );
                });

                const isExpanded = createMemo(() => {
                  const messageId = message().db_id;
                  if (!messageId) return false;
                  return threadMessageIsExpanded({
                    shownExpanded: context.messages.shownExpanded(message()),
                    expansionOverride:
                      context.messages.expandedBodyIds[messageId],
                    isUnread: isUnreadMessage(message()),
                    hasDraft: hasDraft(),
                  });
                });

                const [card, setCard] = createSignal<HTMLDivElement>();
                useArrivalSeen(arrivalReads, {
                  id: () => message().db_id,
                  element: card,
                  arrived: () =>
                    chronologicalIndex() >= context.messages.openedLength(),
                  cameUnread: untrack(() => message().is_read === false),
                });

                // Below the oldest card oldest first, above it newest first:
                // either way between it and the messages that follow in time.
                const hiddenChip = () => (
                  <Show
                    when={
                      chronologicalIndex() === 0 &&
                      !props.showMiddleMessages &&
                      hiddenCount() > 0
                    }
                  >
                    <div class="shrink-0 w-full flex justify-center">
                      <div class="macro-message-width macro-message-padding w-full">
                        <div
                          class={cn(
                            'grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 rounded-[28px]',
                            props.hiddenChipFocused &&
                              'overlay-[color-mix(in_oklab,var(--color-ink)_2%,transparent)]'
                          )}
                        >
                          <span
                            aria-hidden="true"
                            class="border-t border-edge-muted"
                          />
                          {/* Plain text, no chip: the same color as the
                            collapsed previews around it, faded until
                            hovered or focused. */}
                          <button
                            type="button"
                            class={cn(
                              'shrink-0 px-2 py-1 text-sm text-ink-extra-muted/60 outline-none transition-colors not-touch:hover:text-ink-extra-muted focus-visible:text-ink-muted',
                              props.hiddenChipFocused && 'text-ink-muted'
                            )}
                            data-hidden-messages
                            data-selected={
                              props.hiddenChipFocused ? '' : undefined
                            }
                            onPointerEnter={() =>
                              context.messages.setHovered({
                                kind: 'hidden-chip',
                              })
                            }
                            onPointerLeave={() => {
                              if (
                                context.messages.hovered()?.kind ===
                                'hidden-chip'
                              ) {
                                context.messages.setHovered(undefined);
                              }
                            }}
                            onFocus={() => props.onHiddenChipFocus()}
                            onClick={() => props.onOpenMiddle()}
                          >
                            Show {hiddenCount()} hidden{' '}
                            {hiddenCount() === 1 ? 'message' : 'messages'}
                          </button>
                          <span
                            aria-hidden="true"
                            class="border-t border-edge-muted"
                          />
                        </div>
                      </div>
                    </div>
                  </Show>
                );

                return (
                  <>
                    <Show when={newestFirst()}>{hiddenChip()}</Show>
                    <CollapseTransition open={!hideMiddle()}>
                      <div ref={setCard} class="w-full shrink-0">
                        <MessageContainer
                          isFirstMessage={normalizedIndex() === 0}
                          isLastMessage={isLastMessage()}
                          isSelected={isSelectedSelector(
                            message().db_id ?? undefined
                          )}
                          allowHover={props.allowRowHover}
                          message={message()}
                          isExpanded={isExpanded()}
                          markdownDomRef={
                            isLastMessage() ? props.markdownDomRef : undefined
                          }
                        />
                      </div>
                    </CollapseTransition>
                    <Show when={!newestFirst()}>{hiddenChip()}</Show>
                  </>
                );
              }}
            </Key>
          </StaticMarkdownContext>
        </Layer>
      </MessageReadVisibilityProvider>
    </div>
  );
}
