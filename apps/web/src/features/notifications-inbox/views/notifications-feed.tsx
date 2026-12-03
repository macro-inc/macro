import { t } from '@app/lib/i18n';
import { formatTimestamp } from '@entity/utils/timestamp';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  on,
  onCleanup,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { Dynamic } from 'solid-js/web';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import { FeedCard, pressesControl } from '../components/feed-card';
import { FeedMessage } from '../components/feed-message';
import { FeedRail } from '../components/feed-rail';
import { FeedRowMenu } from '../components/feed-row-menu';
import { inboxKindLabel } from '../components/inbox-kind-icon';
import { InboxSenderAvatar } from '../components/inbox-sender-avatar';
import { RowActionButtons } from '../components/row-action-buttons';
import type { NotificationsFeedHost } from '../context/notifications-feed-host';
import {
  type NotificationInboxRow,
  useNotificationsInboxContext,
} from '../context/notifications-inbox-context';
import type { InboxDecision, InboxRowAction } from '../core/inbox-row';
import { describeInboxCard, inboxCardKind } from '../primitives/describe-row';
import {
  feedCardBody,
  feedCardLines,
  feedEarlierCount,
  feedReplyName,
  feedThreadRoot,
} from '../primitives/feed-card';
import { rowButtons } from '../primitives/row-actions';
import { InboxRowAvatar } from './inbox-row-avatar';

/** Distance from the end of the feed, in pixels, that loads the next page. */
const LOAD_MORE_DISTANCE_PX = 300;
/** A card's height before it is measured: a header, two lines and an input. */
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
   * The row whose document the view's preview claim holds: its card shows the
   * document's editor in place of its picture. Every other card is all that
   * shows its row.
   */
  previewId: string | undefined;
  /** The decision in flight for a row, which disables its buttons. */
  pendingDecision: (rowId: string) => InboxDecision | undefined;
  /** Show a row: a press on its card, or the reader at work inside it. */
  onSelect: (row: NotificationInboxRow) => void;
  /** The reader pressed the shown row's card: the keys stay on its row. */
  onKeep: (row: NotificationInboxRow) => void;
  /**
   * The reader worked in the card of a row already shown and still unseen:
   * the row is seen, and stays as it is.
   */
  onAct: (row: NotificationInboxRow) => void;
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

/**
 * The notifications inbox as one centered feed of cards: one card per row, in
 * the inbox's order, each beside the rail of what the reader does with it. A
 * conversation's card holds its messages as the channel shows them, with the
 * channel input under them; an email's its thread; a document comment's its
 * comment threads; any other row's what its notifications say. Only cards in
 * or near view are mounted, so only their messages are fetched; the shown
 * row's card, the one the list's keys are on and the one holding the keyboard
 * stay mounted. Mounting a card reads nothing: a row is marked seen when it is
 * shown, as in the list, or when the reader answers in its card.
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

  // Messages sent from a card show under its messages until the feed closes;
  // the row itself lists only what others sent.
  const [sentMessages, setSentMessages] = createStore<Record<string, string[]>>(
    {}
  );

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

  // What a card embeds closes its own input on Esc (a thread's reply, an
  // email's reply, a comment's), and the closed input takes the keyboard with
  // it. The card's channel input hands the keyboard back itself (`onEscape`);
  // after any other Esc inside the feed that leaves the keyboard nowhere, the
  // feed takes it, so the list's keys go on. The check waits a frame: the
  // input closes while the key is still being handled.
  let lostKeyboardFrame: number | undefined;
  const returnLostKeyboard = (event: KeyboardEvent) => {
    if (event.key !== 'Escape') return;
    const container = scroller();
    const from = event.target;
    if (!container || !(from instanceof Node) || !container.contains(from)) {
      return;
    }

    if (lostKeyboardFrame !== undefined) {
      cancelAnimationFrame(lostKeyboardFrame);
    }
    lostKeyboardFrame = requestAnimationFrame(() => {
      lostKeyboardFrame = undefined;
      const active = document.activeElement;
      if (!active || active === document.body) props.onEscapeToList();
    });
  };
  // On the document, where the app's hotkeys handle the key before it
  // reaches the feed's own elements.
  document.addEventListener('keydown', returnLostKeyboard, { capture: true });
  onCleanup(() => {
    document.removeEventListener('keydown', returnLostKeyboard, {
      capture: true,
    });
    if (lostKeyboardFrame !== undefined) {
      cancelAnimationFrame(lostKeyboardFrame);
    }
  });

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
  // just grew a document's editor is measured first.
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

        // Where the row is when the frame runs: a live change may move it.
        const frame = requestAnimationFrame(() => {
          const index = rowIds().indexOf(id);
          if (index >= 0) handle.scrollToIndex(index, { align: 'nearest' });
        });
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
      // The cards' rails hang outside the column when the pane has the room.
      class="@container/feed min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain outline-none"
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
                    live={props.previewId === rowId}
                    sentMessages={sentMessages[rowId] ?? []}
                    pendingDecision={props.pendingDecision(rowId)}
                    onSelect={() => props.onSelect(row())}
                    onKeep={() => props.onKeep(row())}
                    onAct={() => props.onAct(row())}
                    onDone={() => props.onDone(row())}
                    onOpen={(options) => props.onOpen(row(), options)}
                    onAction={(action) => props.onAction(row(), action)}
                    onEscapeToList={props.onEscapeToList}
                    onComposerReady={(composer) =>
                      registerComposer(rowId, composer)
                    }
                    onComposerGone={() => releaseComposer(rowId)}
                    onSent={(messageId) =>
                      setSentMessages(rowId, (sent = []) => [
                        ...sent,
                        messageId,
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
  /** Whether the view's preview claim holds the card's document. */
  live: boolean;
  /** The messages the reader sent from the card, oldest first. */
  sentMessages: readonly string[];
  pendingDecision: InboxDecision | undefined;
  onSelect: () => void;
  onKeep: () => void;
  onAct: () => void;
  onDone: () => void;
  onOpen: (options: { newSplit: boolean }) => void;
  onAction: (action: InboxRowAction) => void;
  onEscapeToList: () => void;
  onComposerReady: (composer: { focus: () => void }) => void;
  /** The reply box unmounted, with its card or because its target changed. */
  onComposerGone: () => void;
  onSent: (messageId: string) => void;
};

/**
 * One row's card: what the row says, composed for the kind of row it is, and
 * the rail beside it.
 */
function FeedRowCard(props: FeedRowCardProps) {
  const context = useNotificationsInboxContext();
  const display = createMemo(() => describeInboxCard(props.row, context));
  const lines = createMemo(() => feedCardLines(props.row, context));
  const kind = () => inboxCardKind(props.row);
  const entity = () => props.row.content.entity;

  const body = createMemo(() => feedCardBody(props.row));
  const conversation = () => {
    const shown = body();
    return shown.kind === 'conversation' ? shown : undefined;
  };
  const email = () => {
    const shown = body();
    return shown.kind === 'email' ? shown : undefined;
  };
  const comments = () => {
    const shown = body();
    return shown.kind === 'comments' ? shown : undefined;
  };
  const pullRequest = () => {
    const shown = body();
    return shown.kind === 'pull_request' ? shown : undefined;
  };
  const agentSession = () => {
    const shown = body();
    return shown.kind === 'agent_session' ? shown : undefined;
  };
  const document = () => {
    const shown = body();
    return shown.kind === 'document' ? shown : undefined;
  };
  // A PR's card shows its status and size until the reader expands it.
  const [prExpanded, setPrExpanded] = createSignal(false);
  // A message the reader sent from the card is a top-level message of the
  // conversation too, shown after the ones the row is about.
  const threadIds = createMemo(() => [
    ...new Set([...(conversation()?.rootIds ?? []), ...props.sentMessages]),
  ]);
  // The channel input is the conversation's: a row that changes keeps it.
  const channelId = createMemo(() => conversation()?.channelId);

  const label = () =>
    props.row.count > 1
      ? t('notificationsInbox.feedKindCount', {
          kind: inboxKindLabel(kind()),
          count: props.row.count,
        })
      : inboxKindLabel(kind());
  const replyPlaceholder = () => {
    const name = feedReplyName(props.row);
    return name
      ? t('notificationsInbox.feedReplyTo', { name })
      : t('notificationsInbox.feedReply');
  };
  /** The row's own buttons, without Open: the rail has its own. */
  const decisions = () =>
    rowButtons(props.row).filter((action) => action.kind !== 'open');
  // The revision of the row the card last had marked seen, by showing it or
  // by the reader's work in it: once is enough until the row has news.
  let seenAt: string | undefined;
  /** Showing the shown row again would re-aim its preview. */
  const select = () => {
    // The shown row is shown again only to keep the keys on it, which drops
    // a move the keys queued; its preview isn't re-aimed.
    if (props.selected) {
      props.onKeep();
      return;
    }
    // Showing a row marks it seen.
    seenAt = props.row.revision;
    props.onSelect();
  };
  const markSeen = () => {
    if (!props.row.unseen || seenAt === props.row.revision) return;
    seenAt = props.row.revision;
    props.onAct();
  };

  // What a card embeds is held (unread, and telling no one it was opened)
  // until the reader opens the row or works in the card. Once released it
  // stays released while the card is mounted: choosing another card must not
  // take a mail's images away again.
  const [worked, setWorked] = createSignal(false);
  const opened = createMemo<boolean>(
    (was) => was || props.selected || worked(),
    false
  );

  // The reader at work in what a card shows (a conversation's messages, an
  // email's thread, a comment thread, a PR it expands, a session's composer,
  // a document's editor) shows the row, as a press on the card does. A row
  // already shown and still unseen (it has news since, or it was shown
  // without being read) is marked seen instead: showing it again would do
  // nothing.
  const work = () => {
    setWorked(true);
    if (props.selected) markSeen();
    else select();
  };
  // A press on a control of the row's own content is the reader at work in
  // the card; a press beside the controls is the card's own, which shows it.
  const onControl = (handler: () => void) => (event: MouseEvent) => {
    if (pressesControl(event)) handler();
  };

  /** What notifications say, as text: each with its sender and time. */
  const textLines = (shown: ReturnType<typeof lines>) => (
    <For each={shown}>
      {(line) => (
        <FeedMessage
          icon={
            <InboxSenderAvatar
              notification={line.notification}
              kind={kind()}
              entity={entity()}
            />
          }
          by={line.by}
          time={formatTimestamp(line.at)}
          text={line.text}
        />
      )}
    </For>
  );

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
      answers={
        <Show when={decisions().length > 0}>
          <RowActionButtons
            actions={decisions()}
            pending={props.pendingDecision}
            onChoose={props.onAction}
          />
        </Show>
      }
      rail={
        <FeedRail
          onDone={props.onDone}
          onOpen={props.onOpen}
          menu={
            <FeedRowMenu
              onCopyLink={() => props.host.copyLink(entity())}
              onOpenInNewSplit={() => props.onOpen({ newSplit: true })}
              muteMenu={props.host.muteMenu(entity())}
              onMarkUnread={props.host.markUnread(entity())}
            />
          }
        />
      }
    >
      {/* An email's thread holds every message, earlier ones too. */}
      <Show when={feedEarlierCount(props.row) > 0 && !email()}>
        <div class="text-xs text-ink-extra-muted">
          {t('notificationsInbox.feedEarlier', {
            count: feedEarlierCount(props.row),
          })}
        </div>
      </Show>
      {/* What a card embeds loads and reads by itself: a card waiting on it
        must not suspend the feed around it. */}
      <Suspense>
        <Switch
          fallback={
            <div
              data-feed-messages=""
              class="flex max-h-96 flex-col gap-3 overflow-y-auto"
            >
              {textLines(lines())}
            </div>
          }
        >
          {/* A conversation whose notifications name no message keeps their
          text, above the channel input. */}
          <Match when={threadIds().length > 0 && conversation()}>
            {(shown) => (
              // As tall as its messages up to a height it scrolls within, so
              // a long thread doesn't make a card taller than the pane. A
              // reversed column rests at its end: the newest message, the
              // one the row is about, is the one in view. The space above
              // the first message is its hover menu's.
              <div
                data-feed-threads=""
                class="-mt-5 flex max-h-[min(48rem,80vh)] min-w-0 flex-col-reverse overflow-y-auto"
                // Reacting or replying in a thread shows the row, as writing
                // in the channel input does.
                onClick={onControl(work)}
                onFocusIn={work}
              >
                <div class="flex min-w-0 flex-col pt-5">
                  <For each={threadIds()}>
                    {(messageId) => (
                      <div data-feed-thread={messageId} class="min-w-0">
                        <Dynamic
                          component={props.host.MessageThread}
                          channelId={shown().channelId}
                          messageId={messageId}
                          revision={props.row.revision}
                          expanded={shown().repliedRootIds.includes(messageId)}
                          fallback={
                            <div class="flex flex-col gap-3 py-1.5">
                              {textLines(
                                lines().filter(
                                  (line) =>
                                    feedThreadRoot(
                                      props.row,
                                      line.notification
                                    ) === messageId
                                )
                              )}
                            </div>
                          }
                        />
                      </div>
                    )}
                  </For>
                </div>
              </div>
            )}
          </Match>
          <Match when={email()}>
            {(shown) => (
              <div
                data-feed-email=""
                class="min-w-0"
                onClick={onControl(work)}
                onFocusIn={work}
              >
                <Dynamic
                  component={props.host.EmailThread}
                  threadId={shown().threadId}
                  opened={opened()}
                />
              </div>
            )}
          </Match>
          <Match when={pullRequest()}>
            {(shown) => (
              <div
                data-feed-pull-request=""
                class="flex min-w-0 flex-col gap-3"
                onClick={onControl(work)}
                onFocusIn={work}
              >
                <div
                  data-feed-messages=""
                  class="flex max-h-96 flex-col gap-3 overflow-y-auto"
                >
                  {textLines(lines())}
                </div>
                <Dynamic
                  component={props.host.PullRequest}
                  foreignEntityId={shown().foreignEntityId}
                  expanded={prExpanded()}
                />
                <Button
                  variant="ghost"
                  size="sm"
                  class="self-start"
                  aria-expanded={prExpanded()}
                  onClick={() => setPrExpanded((open) => !open)}
                >
                  {prExpanded()
                    ? t('notificationsInbox.feedCollapse')
                    : t('notificationsInbox.feedExpand')}
                </Button>
              </div>
            )}
          </Match>
          <Match when={agentSession()}>
            {(shown) => (
              <div
                data-feed-agent-session=""
                class="min-w-0"
                onClick={onControl(work)}
                onFocusIn={work}
              >
                <Dynamic
                  component={props.host.AgentSession}
                  sessionId={shown().sessionId}
                  revision={props.row.revision}
                  opened={opened()}
                />
              </div>
            )}
          </Match>
          <Match when={document()}>
            {(shown) => (
              <div
                data-feed-document=""
                class="flex min-w-0 flex-col gap-3"
                onClick={onControl(work)}
                onFocusIn={work}
              >
                <div
                  data-feed-messages=""
                  class="flex max-h-96 flex-col gap-3 overflow-y-auto"
                >
                  {textLines(lines())}
                </div>
                <Dynamic
                  component={props.host.Document}
                  document={shown().document}
                  revision={props.row.revision}
                  live={props.live}
                />
              </div>
            )}
          </Match>
          <Match when={comments()}>
            {(shown) => (
              <div
                data-feed-comments=""
                class="flex min-w-0 flex-col gap-3"
                onClick={onControl(work)}
                onFocusIn={work}
              >
                <For each={shown().threadIds}>
                  {(threadId) => (
                    <div data-feed-comment-thread={threadId} class="min-w-0">
                      <Dynamic
                        component={props.host.CommentThread}
                        document={shown().document}
                        threadId={threadId}
                        revision={props.row.revision}
                        opened={opened()}
                      />
                    </div>
                  )}
                </For>
              </div>
            )}
          </Match>
        </Switch>
      </Suspense>
      <Show when={channelId()} keyed>
        {(channel) => {
          onCleanup(() => props.onComposerGone());
          return (
            // Writing in a card shows its row, as choosing the row does.
            <div data-feed-reply="" onFocusIn={work}>
              {/* Its module loads with the first card that has one. */}
              <Suspense>
                <Dynamic
                  component={props.host.ReplyComposer}
                  channelId={channel}
                  placeholder={replyPlaceholder()}
                  onReady={props.onComposerReady}
                  onSent={props.onSent}
                  onEscape={props.onEscapeToList}
                />
              </Suspense>
            </div>
          );
        }}
      </Show>
    </FeedCard>
  );
}
