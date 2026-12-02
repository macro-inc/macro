import { t } from '@app/lib/i18n';
import { formatTimestamp } from '@entity/utils/timestamp';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { Dynamic } from 'solid-js/web';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import { FeedCard } from '../components/feed-card';
import { FeedMessage } from '../components/feed-message';
import { FeedMuteMenu } from '../components/feed-mute-menu';
import { inboxKindLabel } from '../components/inbox-kind-icon';
import { InboxSenderAvatar } from '../components/inbox-sender-avatar';
import { RowActionButtons } from '../components/row-action-buttons';
import type {
  FeedSentReply,
  NotificationsFeedHost,
} from '../context/notifications-feed-host';
import {
  type NotificationInboxRow,
  useNotificationsInboxContext,
} from '../context/notifications-inbox-context';
import type { InboxDecision, InboxRowAction } from '../core/inbox-row';
import { describeInboxCard, inboxCardKind } from '../primitives/describe-row';
import {
  type FeedReplyTarget,
  feedCardLines,
  feedEarlierCount,
  feedReplyName,
  feedReplyTarget,
} from '../primitives/feed-card';
import { rowButtons } from '../primitives/row-actions';
import { InboxRowAvatar } from './inbox-row-avatar';

/** Distance from the end of the feed, in pixels, that loads the next page. */
const LOAD_MORE_DISTANCE_PX = 300;
/** A card's height before it is measured: a header, two lines and a footer. */
const CARD_HEIGHT_ESTIMATE_PX = 220;
/** Space above the first card, which the virtualizer starts below. */
const FEED_TOP_PADDING_PX = 16;

export type NotificationsFeedHandle = {
  /** Put the keyboard in a row's reply box, once its card has mounted it. */
  focusReply: (rowId: string) => void;
  /** The feed's scroller, which holds the keyboard between cards. */
  scroller: () => HTMLElement | undefined;
};

export type NotificationsFeedProps = {
  /** The inbox's rows, in its order and under its filters. */
  rows: readonly NotificationInboxRow[];
  host: NotificationsFeedHost;
  /** The row the view shows; its card is outlined and scrolled into view. */
  selectedId: string | undefined;
  /** The row the keyboard is on; its card is marked and scrolled into view. */
  focusedId: string | undefined;
  /**
   * The row whose card embeds `preview`. A conversation's card needs none: its
   * messages and reply box are the preview.
   */
  previewId: string | undefined;
  /** The view's own preview of the shown row. */
  preview: JSX.Element;
  /** The decision in flight for a row, which disables its buttons. */
  pendingDecision: (rowId: string) => InboxDecision | undefined;
  /** Show a row: a press on its card, or the keyboard in its reply box. */
  onSelect: (row: NotificationInboxRow) => void;
  onDone: (row: NotificationInboxRow) => void;
  /** Open what a row is about in place of the inbox, or beside it. */
  onOpen: (row: NotificationInboxRow, options: { newSplit: boolean }) => void;
  onAction: (row: NotificationInboxRow, action: InboxRowAction) => void;
  /** Esc from a reply box returns the keyboard to the feed. */
  onEscapeToList: () => void;
  /** The feed's end is near: scrolled to, or never past the viewport. */
  onNearEnd: () => void;
  ref?: (handle: NotificationsFeedHandle) => void;
};

const sameIds = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((id, index) => id === b[index]);

const sameTarget = (
  a: FeedReplyTarget | undefined,
  b: FeedReplyTarget | undefined
) => a?.channelId === b?.channelId && a?.threadId === b?.threadId;

/**
 * The notifications inbox as one centered feed of cards: one card per row, in
 * the inbox's order, with what each notification says and, for a conversation,
 * the channel input to answer it in place. Only cards in or near view are
 * mounted, so only their reply boxes exist; the shown row's card, the one the
 * list's keys are on and the one holding the keyboard stay mounted. Mounting a
 * card reads nothing: a row is marked seen when it is shown, as in the list.
 */
export function NotificationsFeed(props: NotificationsFeedProps) {
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();

  // Cards are keyed by row id: a live change replaces a row's object, and its
  // card, with a reply being written in it, stays.
  const rowIds = createMemo(() => props.rows.map((row) => row.id), [], {
    equals: sameIds,
  });
  const rowsById = createMemo(
    () => new Map(props.rows.map((row) => [row.id, row] as const))
  );

  // Replies sent from a card show under its messages until the feed closes;
  // the row itself lists only what others sent.
  const [sentReplies, setSentReplies] = createStore<
    Record<string, FeedSentReply[]>
  >({});

  const composers = new Map<string, { focus: () => void }>();
  let awaitingFocus: string | undefined;
  // Showing a row mounts its card at once, but the virtualizer keeps a card
  // hidden until it has measured it, and a hidden editor can't take the
  // keyboard: a reply box is focused once that frame is laid out and drawn.
  let focusFrame: number | undefined;
  const cancelFocusFrame = () => {
    if (focusFrame !== undefined) cancelAnimationFrame(focusFrame);
    focusFrame = undefined;
  };
  const focusOnceShown = (composer: { focus: () => void }) => {
    cancelFocusFrame();
    focusFrame = requestAnimationFrame(() => {
      focusFrame = requestAnimationFrame(() => {
        focusFrame = undefined;
        composer.focus();
      });
    });
  };
  onCleanup(cancelFocusFrame);

  const focusReply = (rowId: string) => {
    const composer = composers.get(rowId);
    awaitingFocus = composer ? undefined : rowId;
    if (composer) focusOnceShown(composer);
    else cancelFocusFrame();
  };
  const registerComposer = (rowId: string, composer: { focus: () => void }) => {
    composers.set(rowId, composer);
    if (awaitingFocus !== rowId) return;
    awaitingFocus = undefined;
    focusOnceShown(composer);
  };
  const releaseComposer = (rowId: string) => composers.delete(rowId);
  props.ref?.({ focusReply, scroller });

  // The card holding the keyboard stays mounted while it scrolls out of view.
  const [focusedId, setFocusedId] = createSignal<string>();
  const keepMounted = createMemo(() => {
    const ids = rowIds();
    const kept = [props.selectedId, props.focusedId, focusedId()]
      .map((id) => (id === undefined ? -1 : ids.indexOf(id)))
      .filter((index) => index >= 0);
    return [...new Set(kept)];
  });

  // Showing a row, from the keyboard or history, or moving the list's keys
  // to it, brings its card into view. The scroll waits a frame, so a card that
  // just grew an embedded preview is measured first.
  const bringIntoView = (readRowId: () => string | undefined) => {
    // The same id read again (its row replaced by a live change, a page
    // landing) is not a move: only a new id scrolls.
    const rowId = createMemo(readRowId);
    const isListed = createMemo(() => {
      const id = rowId();
      return id !== undefined && rowIds().includes(id);
    });
    createEffect(
      on([rowId, isListed, virtualizer], ([id, listed, handle]) => {
        if (id === undefined || !listed || !handle) return;
        const index = rowIds().indexOf(id);

        const frame = requestAnimationFrame(() =>
          handle.scrollToIndex(index, { align: 'nearest' })
        );
        onCleanup(() => cancelAnimationFrame(frame));
      })
    );
  };
  bringIntoView(() => props.selectedId);
  bringIntoView(() => props.focusedId);

  const checkNearEnd = () => {
    const container = scroller();
    if (!container) return;
    const distance =
      container.scrollHeight - container.scrollTop - container.clientHeight;
    if (distance < LOAD_MORE_DISTANCE_PX) props.onNearEnd();
  };
  // Nothing scrolls while the loaded cards end above the fold, so the end is
  // checked as cards land and as the feed grows taller, once laid out.
  const scrollerSize = createElementSize(scroller);
  createEffect(
    on([rowIds, () => scrollerSize.height], () => {
      const frame = requestAnimationFrame(checkNearEnd);
      onCleanup(() => cancelAnimationFrame(frame));
    })
  );

  return (
    <div
      ref={setScroller}
      role="feed"
      aria-label={t('notificationsInbox.feedLabel')}
      data-notifications-feed=""
      // The pane's own focus target: the header's tab keys answer from here.
      data-pane-focus=""
      // A press on a card leaves the keyboard here, inside the split, so
      // the list's keys still answer.
      tabIndex={-1}
      class="min-h-0 flex-1 overflow-y-auto overscroll-contain outline-none"
      onScroll={checkNearEnd}
    >
      <div
        class="mx-auto w-full max-w-[76.8rem] px-6 pb-8"
        style={{ 'padding-top': `${FEED_TOP_PADDING_PX}px` }}
      >
        <Virtualizer
          ref={setVirtualizer}
          data={rowIds()}
          scrollRef={scroller()}
          startMargin={FEED_TOP_PADDING_PX}
          itemSize={CARD_HEIGHT_ESTIMATE_PX}
          keepMounted={keepMounted()}
        >
          {(rowId) => (
            <Show when={rowsById().get(rowId)}>
              {(row) => (
                <div
                  class="pb-4"
                  onFocusIn={() => setFocusedId(rowId)}
                  onFocusOut={(event) => {
                    const next = event.relatedTarget;
                    if (
                      next instanceof Node &&
                      event.currentTarget.contains(next)
                    ) {
                      return;
                    }
                    setFocusedId((current) =>
                      current === rowId ? undefined : current
                    );
                  }}
                >
                  <FeedRowCard
                    row={row()}
                    host={props.host}
                    selected={props.selectedId === rowId}
                    focused={props.focusedId === rowId}
                    embedsPreview={props.previewId === rowId}
                    preview={props.preview}
                    sentReplies={sentReplies[rowId] ?? []}
                    pendingDecision={props.pendingDecision(rowId)}
                    onSelect={() => props.onSelect(row())}
                    onDone={() => props.onDone(row())}
                    onOpen={(options) => props.onOpen(row(), options)}
                    onAction={(action) => props.onAction(row(), action)}
                    onEscapeToList={props.onEscapeToList}
                    onComposerReady={(composer) =>
                      registerComposer(rowId, composer)
                    }
                    onComposerGone={() => releaseComposer(rowId)}
                    onSent={(reply) =>
                      setSentReplies(rowId, (replies = []) => [
                        ...replies,
                        reply,
                      ])
                    }
                  />
                </div>
              )}
            </Show>
          )}
        </Virtualizer>
      </div>
    </div>
  );
}

type FeedRowCardProps = {
  row: NotificationInboxRow;
  host: NotificationsFeedHost;
  selected: boolean;
  /** Whether the list's keys are on the card's row. */
  focused: boolean;
  /** Whether the card embeds `preview`, the view's preview of its row. */
  embedsPreview: boolean;
  preview: JSX.Element;
  sentReplies: readonly FeedSentReply[];
  pendingDecision: InboxDecision | undefined;
  onSelect: () => void;
  onDone: () => void;
  onOpen: (options: { newSplit: boolean }) => void;
  onAction: (action: InboxRowAction) => void;
  onEscapeToList: () => void;
  onComposerReady: (composer: { focus: () => void }) => void;
  /** The reply box unmounted, with its card or because its target changed. */
  onComposerGone: () => void;
  onSent: (reply: FeedSentReply) => void;
};

/** One row's card: what the row says, composed for the kind of row it is. */
function FeedRowCard(props: FeedRowCardProps) {
  const context = useNotificationsInboxContext();
  const display = createMemo(() => describeInboxCard(props.row, context));
  const lines = createMemo(() => feedCardLines(props.row, context));
  const kind = () => inboxCardKind(props.row);
  const replyTarget = createMemo(() => feedReplyTarget(props.row), undefined, {
    equals: sameTarget,
  });

  const label = () =>
    props.row.count > 1
      ? t('notificationsInbox.feedKindCount', {
          kind: inboxKindLabel(kind()),
          count: props.row.count,
        })
      : inboxKindLabel(kind());
  const replyPlaceholder = (target: FeedReplyTarget) => {
    if (target.threadId) return t('notificationsInbox.feedReplyInThread');
    const name = feedReplyName(props.row);
    return name
      ? t('notificationsInbox.feedReplyTo', { name })
      : t('notificationsInbox.feedReply');
  };
  /** The row's own buttons, without Open: the card has its own. */
  const decisions = () =>
    rowButtons(props.row).filter((action) => action.kind !== 'open');
  /** Showing the shown row again would re-aim its preview. */
  const select = () => {
    if (!props.selected) props.onSelect();
  };

  return (
    <FeedCard
      rowId={props.row.id}
      icon={<InboxRowAvatar row={props.row} />}
      title={display().who}
      subject={display().what}
      label={label()}
      unseen={props.row.unseen}
      selected={props.selected}
      focused={props.focused}
      onSelect={select}
      onDone={props.onDone}
      actions={
        <>
          <div class="flex min-w-0 flex-wrap items-center gap-1">
            <Button size="sm" variant="secondary" onClick={props.onDone}>
              {t('notificationsInbox.markDone')}
            </Button>
            <Show when={props.host.muteMenu(props.row.content.entity)}>
              {(menu) => <FeedMuteMenu menu={menu()} />}
            </Show>
            <Show when={decisions().length > 0}>
              <RowActionButtons
                actions={decisions()}
                pending={props.pendingDecision}
                onChoose={props.onAction}
              />
            </Show>
          </div>
          <Button
            size="sm"
            variant="ghost"
            onClick={(event) => props.onOpen({ newSplit: event.shiftKey })}
          >
            {t('notificationsInbox.actionOpen')}
          </Button>
        </>
      }
    >
      <div
        data-feed-messages=""
        class="flex max-h-96 flex-col gap-3 overflow-y-auto"
      >
        <Show when={feedEarlierCount(props.row) > 0}>
          <div class="text-xs text-ink-extra-muted">
            {t('notificationsInbox.feedEarlier', {
              count: feedEarlierCount(props.row),
            })}
          </div>
        </Show>
        <For each={lines()}>
          {(line) => (
            <FeedMessage
              icon={
                <InboxSenderAvatar
                  notification={line.notification}
                  kind={kind()}
                  entity={props.row.content.entity}
                />
              }
              by={line.by}
              time={formatTimestamp(line.at)}
              text={line.text}
            />
          )}
        </For>
        <For each={props.sentReplies}>
          {(reply) => (
            <FeedMessage
              by={t('notificationsInbox.feedYou')}
              text={reply.text}
            />
          )}
        </For>
      </div>
      <Show when={replyTarget()} keyed>
        {(target) => {
          onCleanup(() => props.onComposerGone());
          return (
            // Writing in a card shows its row, as choosing the row does.
            <div data-feed-reply="" onFocusIn={select}>
              <Dynamic
                component={props.host.ReplyComposer}
                channelId={target.channelId}
                threadId={target.threadId}
                placeholder={replyPlaceholder(target)}
                onReady={props.onComposerReady}
                onSent={props.onSent}
                onEscape={props.onEscapeToList}
              />
            </div>
          );
        }}
      </Show>
      <Show when={props.embedsPreview}>
        {/* A fixed height, so the embedded view scrolls inside the card. */}
        <div
          data-feed-embed=""
          class="h-[min(36rem,70vh)] min-h-0 overflow-hidden rounded-lg border border-edge-muted bg-panel"
        >
          {props.preview}
        </div>
      </Show>
    </FeedCard>
  );
}
