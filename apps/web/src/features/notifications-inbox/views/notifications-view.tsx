import {
  createDisclosureState,
  createListController,
  useListInteractions,
} from '@app/components/list';
import {
  useViewControlHotkeys,
  useViewTabHotkeys,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { ListHeader } from '@app/components/view-shell/ListHeader';
import { HomeDateGroupHeader } from '@app/features/home/components/HomeDateGroupHeader';
import type { CalendarPreviewSelection } from '@app/features/next-soup/utils';
import { projectClaim } from '@app/features/projects/project-content';
import { t } from '@app/lib/i18n';
import { SplitRouter, useClaim } from '@app/lib/split-router';
import { markEmailReadOnOpen } from '@app/preferences/email-read-on-open';
import {
  createPreviewSelectionGuard,
  type PreviewYieldOptions,
} from '@components/app/createPreviewSelectionGuard';
import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
import { MobileTopEdgeFade } from '@components/app/mobile/MobileEdgeFade';
import { PullToRefresh } from '@components/app/mobile/PullToRefresh';
import {
  SwipableRow,
  SwipableRowProvider,
} from '@components/app/mobile/SwipableRow';
import { PreviewPanel } from '@components/app/PreviewPanel';
import type { PreviewBlockTarget } from '@components/app/previewTarget';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { SplitPanel } from '@components/app/split-panel';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isModality } from '@core/mobile/inputModality';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { deepEqual } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import EmptyStateInboxTrayGraphic from '@design/empty-state-inbox-tray.svg';
import { formatTimestamp } from '@entity/utils/timestamp';
import CheckIcon from '@icon/system/regular/check.svg';
import type { UnifiedNotification } from '@notifications/types';
import { useMutationUndoContext } from '@queries/undo';
import { createElementSize } from '@solid-primitives/resize-observer';
import { debounce } from '@solid-primitives/scheduled';
import { Button, EmptyStatePanel } from '@ui';
import {
  type Accessor,
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  on,
  onCleanup,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import { InboxClearDrawer } from '../components/inbox-clear-drawer';
import { InboxClearMenu } from '../components/inbox-clear-menu';
import { InboxDateHeader } from '../components/inbox-date-header';
import { InboxDisplayMenu } from '../components/inbox-display-menu';
import { InboxFilterDrawer } from '../components/inbox-filter-drawer';
import { InboxFilterMenu } from '../components/inbox-filter-menu';
import {
  InboxListHeader,
  InboxListStatus,
} from '../components/inbox-list-header';
import { InboxListSkeleton } from '../components/inbox-list-skeleton';
import { InboxSenderAvatar } from '../components/inbox-sender-avatar';
import {
  InboxStatusPills,
  InboxStatusTabs,
} from '../components/inbox-status-tabs';
import { NotificationRow } from '../components/notification-row';
import { NotificationStackItem } from '../components/notification-stack-item';
import { RowActionButtons } from '../components/row-action-buttons';
import { NotificationsCalendarPaneProvider } from '../context/notifications-calendar-context';
import type { NotificationsFeedHost } from '../context/notifications-feed-host';
import {
  type NotificationInboxRow,
  useNotificationsInboxContext,
} from '../context/notifications-inbox-context';
import {
  clearFor,
  clearIncludes,
  type InboxClearChoice,
  type InboxStatus,
} from '../core/inbox-filters';
import {
  describeInboxCard,
  describeStackItem,
  inboxCardKind,
} from '../primitives/describe-row';
import { feedConversation, feedShownByCard } from '../primitives/feed-card';
import {
  createInboxListItems,
  dateHeaderLabel,
  type InboxListItem,
  type InboxStackItemPlace,
  inboxSectionEnds,
  isInboxNotification,
  isInboxRow,
  isInboxStackItem,
} from '../primitives/inbox-date-headers';
import {
  createCondensedPreference,
  createLayoutPreference,
  type InboxLayout,
} from '../primitives/inbox-display';
import { createInboxFilters } from '../primitives/inbox-filters';
import { createInboxList } from '../primitives/inbox-list';
import {
  createInboxSelection,
  type InboxShownRow,
  type InboxShownRowLocation,
} from '../primitives/inbox-selection';
import { createRowActions, rowButtons } from '../primitives/row-actions';
import { rowEntity } from '../primitives/row-entity';
import { CondensedNotificationRow } from './condensed-notification-row';
import {
  decisionFailure,
  decisionOutcome,
  INBOX_ANNOUNCEMENTS,
} from './inbox-notices';
import { calendarSelection, previewTargetFor } from './inbox-preview-target';
import { InboxRowAvatar } from './inbox-row-avatar';
import {
  NotificationsFeed,
  type NotificationsFeedHandle,
} from './notifications-feed';
import { NotificationsNoneSelected } from './notifications-none-selected';

const InboxProjectPreview = lazyNamed(
  () => import('./inbox-project-preview'),
  'InboxProjectPreview'
);

type ActivationMetadata = { event?: MouseEvent; newSplit?: boolean };
/** Stepping through the list and moving on from a done row replace the entry. */
type HistoryOptions = { replace?: boolean };

export type NotificationsViewProps = {
  /** Open what a row is about, or one of its notifications; the host decides where. */
  onOpen: (
    row: NotificationInboxRow,
    options: { newSplit: boolean; notification?: UnifiedNotification }
  ) => void;
  /** Open the settings that decide which notifications are delivered. */
  onOpenSettings: () => void;
  /** Where the shown row is kept, so opening one is a history entry. */
  shownRow: InboxShownRowLocation;
  /** Calendar events show in the content area through the view's calendar route. */
  calendarPreview: {
    /**
     * Show the event in the content area, keeping the row that chose it in
     * the same history entry; false when it can't be shown there.
     */
    open: (
      entity: CalendarPreviewSelection,
      navigation: { shown: InboxShownRow; replace: boolean }
    ) => boolean;
    isOpen: Accessor<boolean>;
    /** Bumped when the shown event is chosen again. */
    refocus: Accessor<number>;
  };
  /**
   * With the feed's rollout on, what its cards take from the app: desktop
   * Display options then offer the feed of cards, one per row, as a layout
   * beside the list and its preview pane. Absent, nothing changes.
   */
  feed?: NotificationsFeedHost;
};

/** Distance from the end of the list, in pixels, that loads the next page. */
const LOAD_MORE_DISTANCE_PX = 300;
const INBOX_STATUSES: readonly InboxStatus[] = ['all', 'unread'];
/** Frames a visible row is held in place after a live change above it. */
const ANCHOR_HOLD_FRAMES = 12;

/**
 * The unified notifications list beside a preview of the chosen row: one row
 * per thing that needs the viewer, newest first under Home's date dividers.
 * Several notifications about one thing show as a stack; its button, or the
 * right arrow, unfolds them below the row, and each opens at its own location.
 * All and Unread switch the list, and the choice is kept between visits.
 * `j`/`k` move through rows and unfolded notifications (and follow in an open
 * preview), Enter previews, `e` marks the focused row done. Touch shows the list
 * alone: a tap opens the row or notification in place, a stack's button unfolds
 * it, a left swipe marks it done, and pulling down refreshes. With `feed`,
 * desktop's Display options offer the feed layout: no list and no preview
 * pane, one centered feed with a card per row beside its rail of actions,
 * which the list's keys still move through; see `NotificationsFeed`.
 */
export function NotificationsView(props: NotificationsViewProps) {
  const panel = useSplitPanelOrThrow();
  const context = useNotificationsInboxContext();
  const { pushUndo } = useMutationUndoContext();
  const filters = createInboxFilters(context.filterStorage);
  const feed = context.createFeed(filters.scope);
  const inbox = createInboxList(feed, {
    pushUndo: (entry) => pushUndo(entry),
    ...INBOX_ANNOUNCEMENTS,
  });

  createEffect(() => panel.handle.setDisplayName(t('nav.notifications')));
  const display = createCondensedPreference(context.displayStorage);
  // Condensed is a desktop display option; touch, which has no Display
  // options to turn it off, always shows full rows.
  const condensed = () => !isTouchDevice() && display.condensed();
  const layout = createLayoutPreference(context.layoutStorage);

  const [statusTabs, setStatusTabs] = createSignal<HTMLElement>();
  useViewTabHotkeys<InboxStatus>({
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    tabs: statusTabs,
    ids: () => INBOX_STATUSES,
    activeId: () => filters.filters().status,
    setActiveId: filters.setStatus,
    label: (status) =>
      status === 'all'
        ? t('notificationsInbox.statusAll')
        : t('notificationsInbox.statusUnread'),
  });

  const [filterOpen, setFilterOpen] = createSignal(false);
  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    filter: {
      description: t('notificationsInbox.filter'),
      run: () => {
        setFilterOpen(true);
      },
    },
  });

  const view = createMemo(inbox.view);
  const rows = (): readonly NotificationInboxRow[] => {
    const current = view();
    return current.t === 'ready' ? current.rows : [];
  };
  // Held by row id, not on the row: a live change replaces the row's object
  // and a stack stays open through it.
  const stacks = createDisclosureState();
  // The feed layout is the whole desktop view: a card per row, with no list
  // beside it. Touch keeps its list, and without the rollout there is no feed.
  const feedHost = () => {
    if (isTouchDevice() || layout.layout() !== 'feed') return undefined;
    return props.feed;
  };
  // Display options offer the layout only with the rollout on.
  // Switching takes away the header that held the keyboard: the new layout's
  // home takes it, so the list's keys go on.
  const chooseLayout = (next: InboxLayout) => {
    layout.setLayout(next);
    focusList();
  };
  const layoutChoice = () =>
    props.feed ? { value: layout.layout(), onChange: chooseLayout } : undefined;
  // A condensed row stays one line, and a card shows its whole stack: neither
  // unfolds.
  const isUnfolded = (id: string) =>
    !condensed() && !feedHost() && stacks.isExpanded(id);
  const listItems = createInboxListItems(rows, isUnfolded);
  const sectionEnds = createMemo(() => inboxSectionEnds(listItems()));
  const rowsById = createMemo(
    () => new Map(rows().map((row) => [row.id, row] as const))
  );
  /** The row an item stands for, or the row an unfolded notification is on. */
  const rowOf = (item: InboxListItem | undefined) => {
    if (!item || !isInboxNotification(item)) return undefined;
    return rowsById().get(isInboxStackItem(item) ? item.rowId : item.id);
  };
  /** An unfolded notification's place, by its item id. */
  const stackItemOf = (id: string) =>
    listItems().find(
      (item): item is InboxStackItemPlace =>
        isInboxStackItem(item) && item.id === id
    );
  const notificationOf = (item: InboxListItem | undefined) =>
    item && isInboxStackItem(item)
      ? rowOf(item)?.content.notifications.find(
          (notification) => notification.id === item.notificationId
        )
      : undefined;

  const orchestrator = useGlobalBlockOrchestrator();
  const guard = createPreviewSelectionGuard();
  const selection = createInboxSelection(rows, props.shownRow);
  // A live update rebuilds the target; an unchanged one keeps its identity,
  // so what the preview chose for it (a project's section) holds.
  const previewTarget = createMemo(
    () => {
      const row = selection.selected();
      if (!row) return undefined;
      return previewTargetFor(row, selection.selectedNotification());
    },
    undefined,
    { equals: deepEqual }
  );

  let feedHandle: NotificationsFeedHandle | undefined;
  /**
   * The block the preview mounts and claims. In the feed a card is its row's
   * preview and mounts no block, so only a Markdown document's row claims
   * one: its card holds the document's editor, which a tab mounts once.
   */
  const blockTarget = createMemo(() => {
    const row = selection.selected();
    if (feedHost() && row && feedShownByCard(row)) return undefined;
    return previewTarget();
  });

  const markSeen = (row: NotificationInboxRow) => {
    if (!row.unseen) return;
    // An email row stays unread while its mail does, so with "Mark as read
    // when opened" off, opening it clears its notifications but leaves it
    // unread.
    const showSeen = row.type !== 'email' || markEmailReadOnOpen();
    fireAndForget(feed.markSeen([row], { showSeen }), 'notifications-inbox');
  };

  // A project shows in Tasks under its own route, which the preview guard
  // can't see. The preview holds that route's claim, and yields to another
  // pane holding it as the guard yields to any other open view.
  const projectClaimOf = (target: PreviewBlockTarget | undefined) =>
    target?.blockType === 'initiative'
      ? projectClaim(target.blockId)
      : undefined;
  const claims = useClaim(() => projectClaimOf(previewTarget()));
  const projectHeldElsewhere = (target: PreviewBlockTarget | undefined) => {
    const claim = projectClaimOf(target);
    return claim ? claims.heldElsewhere(claim) : undefined;
  };

  /**
   * Show a row in the preview, at one of its notifications when one is named:
   * a calendar event in the Calendar, anything else in its block. A row with
   * no inline preview opens instead. Each shown row is a history entry. Only
   * a click or Enter brings forward another pane already showing the row; a
   * preview following the keyboard or moving on from a done leaves this list
   * active, so its keys keep working.
   */
  const preview = (
    row: NotificationInboxRow,
    notification?: UnifiedNotification,
    history: HistoryOptions = {},
    yieldOptions: PreviewYieldOptions = { keepActive: true }
  ) => {
    // The feed has no pane for the Calendar: an event's card shows it, and its
    // Open goes to the Calendar.
    const calendarEvent = feedHost()
      ? undefined
      : calendarSelection(rowEntity(row, notification));
    if (
      calendarEvent &&
      guard.canSelect(undefined) &&
      props.calendarPreview.open(calendarEvent, {
        shown: { row: row.id, item: notification?.id ?? '' },
        replace: history.replace ?? false,
      })
    ) {
      guard(undefined);
      markSeen(row);
      return;
    }
    const target = previewTargetFor(row, notification);
    // In the feed, a row with no document to claim is shown by its card
    // alone: nothing another pane could already be showing.
    if (feedHost() && (!target || feedShownByCard(row))) {
      selection.select(row, notification?.id, history);
      guard(undefined);
      markSeen(row);
      return;
    }
    if (!target) {
      props.onOpen(row, { newSplit: false, notification });
      return;
    }
    const holder = projectHeldElsewhere(target);
    if (holder) {
      guard.bringForward(holder.activate, yieldOptions);
      toast.alert(t('nav.contentAlreadyOpen'));
      return;
    }
    if (!guard.canSelect(target, 'navigate', yieldOptions)) return;
    // Only a click or Enter locates the shown row again; the keyboard
    // following onto it leaves the preview as it is.
    selection.select(row, notification?.id, {
      ...history,
      followsKeyboard: yieldOptions.focus !== true,
    });
    guard(target);
    markSeen(row);
  };

  // Back and forward change the shown row too; the preview claims what it
  // shows, and yields to another split that already shows it, leaving this
  // list active as a keyboard move does. Touch has no preview to claim for.
  createEffect(
    on(
      blockTarget,
      (target, previous) => {
        if (isTouchDevice()) return;
        if (
          target?.blockType === previous?.blockType &&
          target?.blockId === previous?.blockId
        ) {
          return;
        }
        if (
          projectHeldElsewhere(target) ||
          !guard(target, undefined, { keepActive: true })
        ) {
          selection.clear({ replace: true });
        }
      },
      { defer: true }
    )
  );

  /** Leave what the content area shows for the list. */
  const closePreview = (history: HistoryOptions = {}) =>
    selection.clear(history);
  // A click or Enter on a conversation's row hands its composer focus, also
  // when the preview already shows it; browsing the list keeps focus here.
  const [composerFocus, setComposerFocus] = createSignal<{
    blockId: string;
    id: number;
  }>();
  let lastComposerFocusId = 0;
  const previewComposerFocus = () => {
    const request = composerFocus();
    return request && request.blockId === previewTarget()?.blockId
      ? request.id
      : 0;
  };
  // An open preview follows the keyboard a moment after it stops moving.
  let pendingMove:
    | { row: NotificationInboxRow; notification?: UnifiedNotification }
    | undefined;
  const followMove = () => {
    const move = pendingMove;
    pendingMove = undefined;
    if (!move) return;
    setComposerFocus(undefined);
    preview(move.row, move.notification, { replace: true });
  };
  const previewAfterMove = debounce(followMove, 150);
  const dropMove = () => {
    previewAfterMove.clear();
    pendingMove = undefined;
  };
  /** A done first brings the preview to where the keyboard already is. */
  const settleMove = () => {
    previewAfterMove.clear();
    followMove();
  };
  onCleanup(dropMove);

  // Esc from a previewed conversation returns to its row, which stays the
  // list's focused row while the preview shows it. The feed has no list: the
  // frame around it holds the keyboard for the list's keys, and stays while
  // the cards are away (loading, or an inbox a clear just emptied).
  let listRoot: HTMLDivElement | undefined;
  let feedFrame: HTMLDivElement | undefined;
  const keyboardHome = () => {
    const home = feedHost() ? feedFrame : listRoot;
    return home?.isConnected ? home : undefined;
  };
  const focusList = () => {
    const home = keyboardHome();
    if (!home) return false;
    // The feed's scroller, inside the frame, keeps the page keys scrolling it.
    const scroller = feedHost() ? feedHandle?.scroller() : undefined;
    const target = scroller?.isConnected ? scroller : home;
    target.focus({ preventScroll: true });
    return true;
  };

  const list = createListController<InboxListItem, ActivationMetadata>({
    items: listItems,
    getKey: (item) => item.id,
    isNavigable: isInboxNotification,
    isSelectable: isInboxRow,
    onActivate: ({ item, metadata }) => {
      const row = rowOf(item);
      if (!row) return;
      const notification = notificationOf(item);
      dropMove();
      // Phones show one pane: open in place.
      if (isTouchDevice()) {
        markSeen(row);
        props.onOpen(row, { newSplit: false, notification });
        return;
      }
      if (metadata?.newSplit === true || metadata?.event?.shiftKey === true) {
        markSeen(row);
        props.onOpen(row, { newSplit: true, notification });
        return;
      }
      const target = previewTargetFor(row, notification);
      setComposerFocus(
        target?.blockType === 'channel' && !isModality('touch')
          ? { blockId: target.blockId, id: ++lastComposerFocusId }
          : undefined
      );
      preview(row, notification, {}, { focus: true });
      // The feed's card is the conversation's preview: its channel input
      // takes the keyboard as the previewed channel's composer does.
      if (feedHost() && feedConversation(row) && !isModality('touch')) {
        feedHandle?.focusReply(row.id);
      }
    },
  });

  /**
   * Move the list's focus off the cards a done takes, so `e` and the arrows
   * go on from there: to `next` when given, else to the nearest row that
   * stays, later ones first, as the preview moves.
   */
  const focusPast = (leaving: readonly string[], next?: string) => {
    const focused = list.focus.key();
    if (focused === undefined || !leaving.includes(focused)) return;
    if (next !== undefined) {
      list.focus.set(next);
      return;
    }

    const items = listItems();
    const index = items.findIndex((item) => item.id === focused);
    const stays = (item: InboxListItem) =>
      isInboxRow(item) && !leaving.includes(item.id) && !folding.has(item.id);
    const successor =
      items.slice(index + 1).find(stays) ??
      items.slice(0, index).reverse().find(stays);
    if (successor) list.focus.set(successor.id);
  };

  // On touch a done first folds its cards away (the swipe row's collapse), so
  // the rows below slide up instead of jumping into the gap. Desktop mounts no
  // swipe rows and removes them at once.
  const [collapseCard, setCollapseCard] =
    createSignal<(id: string) => Promise<void>>();
  const [expandCard, setExpandCard] = createSignal<(id: string) => void>();
  /** Cards folding now; a second done of one (a repeated `e`) is ignored. */
  const folding = new Set<string>();
  /** The cards a done takes: each row's and its unfolded notifications'. */
  const cardIds = (rows: readonly NotificationInboxRow[]) => {
    const rowIds = new Set(rows.map((row) => row.id));
    return listItems().flatMap((item) => {
      const rowId = isInboxStackItem(item) ? item.rowId : item.id;
      return isInboxNotification(item) && rowIds.has(rowId) ? [item.id] : [];
    });
  };
  /**
   * Run `remove` once the cards are folded away. A card still listed once
   * `remove` settles was kept (its row changed while it folded), so it
   * unfolds again rather than staying folded in the list.
   */
  const afterFolding = async <T,>(
    ids: readonly string[],
    remove: () => Promise<T>
  ): Promise<T> => {
    const collapse = collapseCard();
    if (!collapse) return remove();

    for (const id of ids) folding.add(id);
    await Promise.all(ids.map((id) => collapse(id)));
    for (const id of ids) folding.delete(id);
    try {
      return await remove();
    } finally {
      const listed = new Set(listItems().map((item) => item.id));
      for (const id of ids) {
        if (listed.has(id)) expandCard()?.(id);
      }
    }
  };

  const rowActions = createRowActions({
    requests: context.requests,
    open: (row) => list.activate.key(row.id, { reason: 'pointer' }),
    review: (row, url) => {
      context.openUrl(url);
      markSeen(row);
    },
    complete: (row) => {
      const leaving = cardIds([row]);
      return afterFolding(leaving, () => {
        focusPast(leaving);
        stacks.collapse(row.id);
        const next = selection.afterLeaving([row.id]);
        if (next === 'none') closePreview({ replace: true });
        else if (next !== 'stay') preview(next, undefined, { replace: true });
        return feed.markDone([row]);
      });
    },
    notices: {
      succeeded: (decision) => toast.success(decisionOutcome(decision)),
      failed: (decision) => toast.failure(decisionFailure(decision)),
    },
  });

  /**
   * Complete one notification of a stack. The stack's last one completes the
   * row. An open preview of it moves to the stack's next notification, or its
   * previous one when it was the last.
   */
  const markNotificationDone = (
    row: NotificationInboxRow,
    notification: UnifiedNotification
  ) => {
    if (row.count <= 1) {
      markDone([row]);
      return;
    }
    // A stack left with one notification is listed as its row alone, so the
    // other unfolded card leaves with this one.
    const unfolded = listItems().filter(
      (item) => isInboxStackItem(item) && item.rowId === row.id
    );
    const leaving = (
      row.count <= 2
        ? unfolded
        : unfolded.filter(
            (item) =>
              isInboxStackItem(item) && item.notificationId === notification.id
          )
    ).map((item) => item.id);
    if (leaving.some((id) => folding.has(id))) return;

    settleMove();
    // While an earlier done still folds a card of this stack away, the stack
    // is changing under it: focus and the preview go to its row.
    const settled = !unfolded.some((item) => folding.has(item.id));
    const shown = row.content.notifications;
    const index = shown.findIndex(
      (candidate) => candidate.id === notification.id
    );
    const next = settled ? (shown[index + 1] ?? shown[index - 1]) : undefined;
    if (selection.selectedNotification()?.id === notification.id) {
      if (next) preview(row, next);
      else preview(row);
    }
    const nextCard =
      row.count > 2 && next
        ? unfolded.find(
            (item) => isInboxStackItem(item) && item.notificationId === next.id
          )
        : undefined;
    focusPast(leaving, nextCard?.id ?? row.id);
    fireAndForget(
      afterFolding(leaving, () =>
        inbox.markNotificationDone(row, notification)
      ),
      'notifications-inbox'
    );
  };

  /**
   * A clear is chosen from the list's header, so as it is undone the list
   * takes the keyboard back, as a list does as a done's undo starts, unless
   * its split is no longer the active one or the keyboard has left the list's
   * column (for a preview, or another split).
   */
  const returnToListOnUndo = () => {
    const home = keyboardHome();
    if (!panel.isPanelActive() || !home) return;
    const active = document.activeElement;
    if (active && home.contains(active)) return;
    const column = home.closest(
      '[data-view-shell-aside], [data-view-shell-main]'
    );
    if (active && active !== document.body && !column?.contains(active)) {
      return;
    }
    focusList();
  };

  /**
   * Clear what the reader chose, under their filters. A preview of a row the
   * clear takes closes, as the list leaves it.
   */
  const clear = (choice: InboxClearChoice) => {
    const request = clearFor(choice, filters.filters(), new Date());
    const shown = selection.selected();
    if (shown && clearIncludes(request, shown)) closePreview();
    fireAndForget(
      inbox.clear(request, returnToListOnUndo),
      'notifications-inbox'
    );
  };

  const markDone = (rows: readonly NotificationInboxRow[]) => {
    const done = rows.filter((row) => !folding.has(row.id));
    if (done.length === 0) return;

    const leaving = cardIds(done);
    const remove = () => {
      settleMove();
      focusPast(leaving);
      for (const row of done) stacks.collapse(row.id);
      const next = selection.afterLeaving(done.map((row) => row.id));
      if (next === 'none') closePreview({ replace: true });
      else if (next !== 'stay') preview(next, undefined, { replace: true });
      return inbox.markDone(done);
    };
    fireAndForget(afterFolding(leaving, remove), 'notifications-inbox');
  };

  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  const viewportSize = createElementSize(viewport);
  const [topSpacer, setTopSpacer] = createSignal<HTMLDivElement>();
  const topSpacerSize = createElementSize(topSpacer);
  const [listFrame, setListFrame] = createSignal<HTMLDivElement>();

  const loadMore = () => fireAndForget(inbox.loadMore(), 'notifications-inbox');

  // A live change above what's being read shouldn't move it: note where the
  // first visible row is before the list changes, and put it back after. At the
  // top of the list new cards simply appear.
  let anchor: { id: string; top: number } | undefined;
  createComputed(
    on(
      listItems,
      () => {
        anchor = undefined;
        const container = viewport();
        if (!container || container.scrollTop <= 0) return;
        const edge = container.getBoundingClientRect().top;
        for (const row of container.querySelectorAll(
          '[data-notification-row],[data-stack-item]'
        )) {
          const { top, bottom } = row.getBoundingClientRect();
          if (bottom > edge) {
            anchor = { id: row.id, top };
            return;
          }
        }
      },
      { defer: true }
    )
  );
  createEffect(
    on(
      listItems,
      () => {
        const noted = anchor;
        const container = viewport();
        if (!noted || !container) return;
        // A new card is measured a moment after it mounts, so hold the row
        // in place for a few frames rather than correcting once.
        let frames = ANCHOR_HOLD_FRAMES;
        let frame = requestAnimationFrame(function hold() {
          const row = document.getElementById(noted.id);
          if (!row) return;
          container.scrollTop += row.getBoundingClientRect().top - noted.top;
          frames -= 1;
          if (frames > 0) frame = requestAnimationFrame(hold);
        });
        onCleanup(() => cancelAnimationFrame(frame));
      },
      { defer: true }
    )
  );

  useListInteractions({
    controller: list,
    scopeId: panel.splitHotkeyScope,
    // Let the open filter menu own arrows, Home/End, and selection keys.
    enabled: () => panel.isPanelActive() && !filterOpen(),
    scrollHandle: virtualizer,
    navigation: {
      onNavigate: (event) => {
        // An open preview follows the keyboard.
        const moved = rowOf(event.result?.item);
        if (moved && selection.selected()) {
          pendingMove = {
            row: moved,
            notification: notificationOf(event.result?.item),
          };
          previewAfterMove();
        }
        if (event.kind !== 'move' || event.direction !== 1) return;
        if (!event.result || list.items.count() - event.result.index <= 4) {
          loadMore();
        }
      },
    },
    activation: {
      // A focused button, such as a stack's caret, answers Enter itself.
      shouldHandleKeyEvent: (event) =>
        !(event?.target instanceof Element && event.target.closest('button')),
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
      alternateDescription: t('nav.openInNewSplit'),
    },
    disclosure: {
      isHeader: () => false,
      // A stack answers for itself and for each notification unfolded from it.
      getKey: (item) => {
        const row = rowOf(item);
        const unfolds = row && row.count > 1 && !condensed() && !feedHost();
        return unfolds ? row.id : undefined;
      },
      isExpanded: stacks.isExpanded,
      setExpanded: stacks.setExpanded,
      getFocusKey: (key) => key,
    },
  });

  registerHotkey({
    hotkey: ['e'],
    hotkeyToken: TOKENS.entity.action.markDone,
    scopeId: panel.splitHotkeyScope,
    description: () => t('notificationsInbox.markDone'),
    condition: () => panel.isPanelActive() && list.focus.item() !== undefined,
    keyDownHandler: (event) => {
      if (event?.repeat) return true;
      const item = list.focus.item();
      const row = rowOf(item);
      if (!row) return false;
      const notification = notificationOf(item);
      if (notification) markNotificationDone(row, notification);
      else markDone([row]);
      return true;
    },
  });

  // Keep paging while the loaded rows don't fill the viewport, including a
  // page whose rows all wait for the next one.
  const checkNearEnd = () => {
    const current = view();
    if (current.t !== 'ready' || !current.hasMore || current.loadingMore) {
      return;
    }
    // The feed scrolls its own cards; a page landing is checked against them.
    const container = feedHost() ? feedHandle?.scroller() : viewport();
    if (!container || container.clientHeight === 0) {
      if (current.rows.length === 0) loadMore();
      return;
    }
    const distance =
      container.scrollHeight - container.scrollTop - container.clientHeight;
    if (distance < LOAD_MORE_DISTANCE_PX) loadMore();
  };
  createEffect(() => {
    view();
    viewportSize.height;
    const frame = requestAnimationFrame(checkNearEnd);
    onCleanup(() => cancelAnimationFrame(frame));
  });

  /** On touch, a left swipe marks the row or stack notification done. */
  const SwipeToDone = (swipe: { id: string; children: JSX.Element }) => (
    <Show when={isTouchDevice()} fallback={swipe.children}>
      <SwipableRow
        id={swipe.id}
        swipeLeftColor="bg-success"
        swipeLeftRevealedComponent={<CheckIcon class="size-8 text-surface" />}
      >
        {swipe.children}
      </SwipableRow>
    </Show>
  );

  const RowCard = (card: { row: () => NotificationInboxRow }) => {
    const display = createMemo(() => describeInboxCard(card.row(), context));
    const highlighted = () =>
      list.focus.key() === card.row().id ||
      (selection.selected()?.id === card.row().id &&
        // A chosen notification shows on its own line while it's visible.
        !(
          selection.selectedNotification() && stacks.isExpanded(card.row().id)
        ));
    return (
      <SwipeToDone id={card.row().id}>
        <NotificationRow
          id={card.row().id}
          icon={<InboxRowAvatar row={card.row()} />}
          who={display().who}
          what={display().what}
          body={display().body}
          time={formatTimestamp(new Date(card.row().latestAt))}
          count={card.row().count}
          unfolded={stacks.isExpanded(card.row().id)}
          unseen={card.row().unseen}
          highlighted={highlighted()}
          endsSection={sectionEnds().has(card.row().id)}
          onHover={() => list.focus.set(card.row().id, { reason: 'hover' })}
          onClick={(event) =>
            list.activate.key(card.row().id, {
              reason: 'pointer',
              metadata: { event },
            })
          }
          onDone={() => markDone([card.row()])}
          onToggleStack={() => stacks.toggle(card.row().id)}
          actions={
            rowButtons(card.row()).length > 0 ? (
              <RowActionButtons
                actions={rowButtons(card.row())}
                pending={rowActions.pending(card.row().id)}
                onChoose={(action) =>
                  fireAndForget(
                    rowActions.run(card.row(), action),
                    'notifications-inbox'
                  )
                }
              />
            ) : undefined
          }
        />
      </SwipeToDone>
    );
  };

  const StackItemCard = (entry: {
    place: InboxStackItemPlace;
    row: () => NotificationInboxRow;
    notification: () => UnifiedNotification;
  }) => {
    const item = createMemo(() =>
      describeStackItem(entry.row(), entry.notification(), context)
    );
    const isLast = () =>
      entry.row().content.notifications.at(-1)?.id ===
      entry.place.notificationId;
    return (
      <SwipeToDone id={entry.place.id}>
        <NotificationStackItem
          id={entry.place.id}
          icon={
            <InboxSenderAvatar
              notification={entry.notification()}
              kind={inboxCardKind(entry.row())}
              entity={entry.row().content.entity}
              compact
            />
          }
          by={item().by}
          text={item().text}
          time={formatTimestamp(item().at)}
          last={isLast()}
          count={entry.row().count}
          endsSection={sectionEnds().has(entry.place.id)}
          more={
            isLast()
              ? entry.row().count - entry.row().content.notifications.length
              : 0
          }
          unseen={entry.row().unseen}
          highlighted={
            list.focus.key() === entry.place.id ||
            selection.selectedNotification()?.id === entry.place.notificationId
          }
          onHover={() => list.focus.set(entry.place.id, { reason: 'hover' })}
          onClick={(event) =>
            list.activate.key(entry.place.id, {
              reason: 'pointer',
              metadata: { event },
            })
          }
          onDone={() => markNotificationDone(entry.row(), entry.notification())}
          onToggleStack={() => {
            // Hide leaves with the item; focus returns to its stack's row.
            list.focus.set(entry.row().id, { reason: 'pointer' });
            stacks.toggle(entry.row().id);
          }}
        />
      </SwipeToDone>
    );
  };

  /** What stands in for rows: loading, a failed load, or nothing to show. */
  const listStates = () => (
    <>
      <Match when={view().t === 'loading'}>
        <InboxListSkeleton />
      </Match>
      <Match when={view().t === 'error'}>
        <InboxListStatus>
          <span>{t('notificationsInbox.loadFailed')}</span>
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              fireAndForget(inbox.refresh(), 'notifications-inbox')
            }
          >
            {t('notificationsInbox.tryAgain')}
          </Button>
        </InboxListStatus>
      </Match>
      <Match when={view().t === 'empty' && filters.activeCount() > 0}>
        <InboxListStatus>
          <span>{t('notificationsInbox.noMatches')}</span>
          <Button variant="secondary" size="sm" onClick={filters.reset}>
            {t('notificationsInbox.resetFilters')}
          </Button>
        </InboxListStatus>
      </Match>
      <Match when={view().t === 'empty'}>
        <div class="min-h-0 flex-1 overflow-y-auto touch:pt-(--mobile-content-inset-top)">
          <EmptyStatePanel
            centered
            graphic={EmptyStateInboxTrayGraphic}
            title={t('notificationsInbox.caughtUpTitle')}
            description={t('notificationsInbox.caughtUpDescription')}
          />
        </div>
      </Match>
    </>
  );

  const listBody = () => (
    <Switch>
      {listStates()}
      <Match when={view().t === 'ready'}>
        <div
          ref={setViewport}
          class="scrollbar-hidden min-h-0 flex-1 overflow-y-auto overscroll-none pb-[max(0.5rem,var(--mobile-content-inset-bottom,0px))]"
          onScroll={checkNearEnd}
        >
          {/* The spacer scrolls away; the viewport stays behind the header. */}
          <div
            ref={setTopSpacer}
            aria-hidden="true"
            class="h-0 touch:h-(--mobile-content-inset-top)"
          />
          <Suspense>
            <Virtualizer
              ref={setVirtualizer}
              data={listItems()}
              scrollRef={viewport()}
              startMargin={isTouchDevice() ? (topSpacerSize.height ?? 0) : 0}
              bufferSize={500}
              itemSize={condensed() ? 32 : 95}
              keepMounted={
                list.focus.index() >= 0 ? [list.focus.index()] : undefined
              }
              onScroll={checkNearEnd}
            >
              {(item) =>
                match(item)
                  .with({ type: 'row' }, (place) => (
                    <Show when={rowsById().get(place.id)}>
                      {(row) => (
                        <Show
                          when={condensed()}
                          fallback={<RowCard row={row} />}
                        >
                          <CondensedNotificationRow
                            row={row()}
                            highlighted={
                              list.focus.key() === row().id ||
                              selection.selected()?.id === row().id
                            }
                            onHover={() =>
                              list.focus.set(row().id, { reason: 'hover' })
                            }
                            onClick={(event) =>
                              list.activate.key(row().id, {
                                reason: 'pointer',
                                metadata: { event },
                              })
                            }
                            onDone={() => markDone([row()])}
                          />
                        </Show>
                      )}
                    </Show>
                  ))
                  .with({ type: 'stack_item' }, (place) => (
                    <Show when={rowOf(place)}>
                      {(row) => (
                        <Show when={notificationOf(place)}>
                          {(notification) => (
                            <StackItemCard
                              place={place}
                              row={row}
                              notification={notification}
                            />
                          )}
                        </Show>
                      )}
                    </Show>
                  ))
                  .with({ type: 'date_header' }, (header) => (
                    // Condensed rows are Home's, so they take Home's dividers.
                    <Show
                      when={condensed()}
                      fallback={
                        <InboxDateHeader
                          id={header.id}
                          label={dateHeaderLabel(header)}
                          isFirst={listItems()[0]?.id === header.id}
                        />
                      }
                    >
                      <HomeDateGroupHeader
                        row={{
                          kind: 'group-header',
                          id: header.id,
                          groupId: header.id,
                          label: dateHeaderLabel(header),
                        }}
                        isFirst={listItems()[0]?.id === header.id}
                      />
                    </Show>
                  ))
                  .exhaustive()
              }
            </Virtualizer>
          </Suspense>
        </div>
      </Match>
    </Switch>
  );

  /** The shown row's block: in the content area, or in its card of the feed. */
  const previewPane = (fallback?: () => JSX.Element) => (
    <Switch fallback={fallback?.()}>
      <Match when={blockTarget()?.blockType === 'initiative' && blockTarget()}>
        {(target) => (
          <InboxProjectPreview
            target={target()}
            navigationRequest={selection.navigationRequest()}
            splitPanelContext={panel}
            onDelete={() => closePreview()}
          />
        )}
      </Match>
      <Match when={blockTarget()}>
        <PreviewPanel
          target={blockTarget()}
          navigationRequest={selection.navigationRequest()}
          focusRequest={previewComposerFocus()}
          onEscapeToList={focusList}
          orchestrator={orchestrator}
          splitPanelContext={panel}
        />
      </Match>
    </Switch>
  );

  const loadMoreFromFeed = () => {
    const current = view();
    if (current.t !== 'ready' || !current.hasMore || current.loadingMore) {
      return;
    }
    loadMore();
  };

  const filterControls = {
    get open() {
      return filterOpen();
    },
    onOpenChange: setFilterOpen,
    isSelected: filters.isSelected,
    isOnly: filters.isOnly,
    onOnly: filters.toggleOnly,
    onNone: filters.selectNone,
    get hasTypeFilter() {
      return filters.hasTypeFilter();
    },
    get activeCount() {
      return filters.activeCount();
    },
    onSelectedChange: filters.setSelected,
    onReset: filters.reset,
  };

  /** Filter and Clear, at the desktop header's right. */
  const listActions = () => (
    <>
      <div class="relative">
        <InboxFilterMenu {...filterControls} />
      </div>
      <InboxClearMenu
        unreadOnly={filters.filters().status === 'unread'}
        filteredKinds={
          filters.hasTypeFilter() ? filters.selectedCategories() : []
        }
        disabled={filters.rowTypes().length === 0}
        onClear={clear}
      />
    </>
  );

  const touchLayout = () => (
    <ViewShell.Root aside={false} main={{ min: 224 }}>
      <ViewShell.Main>
        <div
          ref={setListFrame}
          class="relative flex size-full min-h-0 min-w-0 flex-col"
          style={{
            '--mobile-content-inset-top':
              'calc(var(--safe-top, 0px) + 3.75rem)',
          }}
        >
          <header class="pointer-events-none absolute inset-x-0 top-0 z-split-panel-chrome flex shrink-0 flex-col px-(--mobile-chrome-gutter) pt-[calc(var(--safe-top,0px)+0.5rem)]">
            <InboxStatusPills
              status={filters.filters().status}
              onChange={filters.setStatus}
              leading={
                <>
                  <InboxFilterDrawer {...filterControls} />
                  <InboxClearDrawer
                    unreadOnly={filters.filters().status === 'unread'}
                    filteredKinds={
                      filters.hasTypeFilter()
                        ? filters.selectedCategories()
                        : []
                    }
                    disabled={filters.rowTypes().length === 0}
                    onClear={clear}
                  />
                </>
              }
            />
          </header>
          <PullToRefresh
            scrollContainer={() => viewport() ?? listFrame()}
            onRefresh={inbox.refresh}
          />
          <SwipableRowProvider
            container={viewport}
            setCollapseEntity={setCollapseCard}
            setExpandEntity={setExpandCard}
            canSwipeLeft={(id) =>
              rowsById().has(id) || stackItemOf(id) !== undefined
            }
            onSwipeLeft={(id) => {
              const row = rowsById().get(id);
              if (row) {
                markDone([row]);
                return;
              }
              const place = stackItemOf(id);
              const stackRow = rowOf(place);
              const notification = notificationOf(place);
              if (stackRow && notification) {
                markNotificationDone(stackRow, notification);
              }
            }}
          >
            <div
              role="grid"
              aria-label={t('nav.notifications')}
              class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
            >
              {listBody()}
            </div>
          </SwipableRowProvider>
          <MobileTopEdgeFade />
        </div>
      </ViewShell.Main>
    </ViewShell.Root>
  );

  const dockedLayout = () => (
    <ViewShell.Root
      asidePreferenceKey="notifications"
      // Rows read as sentences, so the list starts wider than a nav rail.
      aside={{
        width: 360,
        max: 480,
        preserveDuringResize: false,
      }}
      // Narrow, the list and what it opens take turns.
      asideList={{
        open: props.calendarPreview.isOpen() || previewTarget() !== undefined,
        onBack: () => closePreview(),
      }}
      main={{ preferredWidth: 640 }}
      resizable
    >
      <ViewShell.Aside class="flex flex-col bg-panel">
        <InboxListHeader
          actions={
            <>
              {listActions()}
              <InboxDisplayMenu
                condensed={condensed()}
                onCondensedChange={display.setCondensed}
                layout={layoutChoice()}
                onOpenSettings={() => props.onOpenSettings()}
              />
            </>
          }
        />
        <div class="shrink-0 px-3 pb-1">
          <InboxStatusTabs
            ref={setStatusTabs}
            status={filters.filters().status}
            onChange={filters.setStatus}
          />
        </div>
        <div
          ref={listRoot}
          role="grid"
          aria-label={t('nav.notifications')}
          aria-activedescendant={list.focus.key()}
          tabIndex={0}
          class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden outline-none"
        >
          {listBody()}
        </div>
      </ViewShell.Aside>
      <ViewShell.Main class="overflow-hidden">
        <NotificationsCalendarPaneProvider
          value={{ refocus: props.calendarPreview.refocus }}
        >
          {/* A calendar event shows under the view's calendar route, which
            loads lazily: suspend only this pane, so the list keeps its
            place. */}
          <Suspense>
            <SplitRouter.Outlet
              fallback={() => previewPane(() => <NotificationsNoneSelected />)}
            />
          </Suspense>
        </NotificationsCalendarPaneProvider>
      </ViewShell.Main>
    </ViewShell.Root>
  );

  // The row the list's keys are on, which the feed marks on its card. Held as
  // an id: the focused item is a new object on every change of the list.
  const focusedRowId = createMemo(() => rowOf(list.focus.item())?.id);

  /**
   * The feed alone: one centered column of cards under the view's header,
   * with no list beside it. Loading, a failed load and an empty inbox show in
   * the same column.
   */
  const feedLayout = (host: Accessor<NotificationsFeedHost>) => (
    <ViewShell.Root aside={false} main={{ min: 224 }}>
      <ViewShell.Main class="overflow-hidden">
        <ListHeader
          title={
            <div class="flex min-w-0 items-center gap-3">
              <ViewSidebar.Title caret={false}>
                {t('nav.notifications')}
              </ViewSidebar.Title>
              <InboxStatusTabs
                inline
                ref={setStatusTabs}
                status={filters.filters().status}
                onChange={filters.setStatus}
              />
            </div>
          }
        >
          {listActions()}
          <InboxDisplayMenu
            condensed={condensed()}
            onCondensedChange={display.setCondensed}
            layout={layoutChoice()}
            onOpenSettings={() => props.onOpenSettings()}
          />
        </ListHeader>
        {/* Always mounted, so the keyboard has a home while the cards are
          away. The feed opens events in the Calendar, so the view's calendar
          route has no outlet here. */}
        <div
          ref={feedFrame}
          tabIndex={-1}
          data-pane-focus=""
          class="flex min-h-0 flex-1 flex-col outline-none"
        >
          <Suspense>
            <Switch
              fallback={
                <div class="mx-auto flex min-h-0 w-full max-w-[76.8rem] flex-1 flex-col">
                  <Switch>{listStates()}</Switch>
                </div>
              }
            >
              <Match when={view().t === 'ready'}>
                <NotificationsFeed
                  ref={(handle) => {
                    feedHandle = handle;
                  }}
                  rows={rows()}
                  host={host()}
                  selectedId={selection.selected()?.id}
                  focusedId={focusedRowId()}
                  previewId={
                    blockTarget() ? selection.selected()?.id : undefined
                  }
                  pendingDecision={rowActions.pending}
                  onSelect={(row) => {
                    dropMove();
                    // The list's keys go on from the card's row.
                    list.focus.set(row.id, { reason: 'pointer' });
                    preview(row);
                  }}
                  onKeep={(row) => {
                    dropMove();
                    list.focus.set(row.id, { reason: 'pointer' });
                  }}
                  onAct={(row) => {
                    dropMove();
                    // The list's keys go on from the card's row here too.
                    list.focus.set(row.id, { reason: 'pointer' });
                    markSeen(row);
                  }}
                  onDone={(row) => markDone([row])}
                  onOpen={(row, { newSplit }) => {
                    markSeen(row);
                    props.onOpen(row, { newSplit });
                  }}
                  onAction={(row, action) =>
                    fireAndForget(
                      rowActions.run(row, action),
                      'notifications-inbox'
                    )
                  }
                  onEscapeToList={focusList}
                  onNearEnd={loadMoreFromFeed}
                />
              </Match>
            </Switch>
          </Suspense>
        </div>
      </ViewShell.Main>
    </ViewShell.Root>
  );

  // One editor renders every card's text; without it each line of each card
  // builds its own.
  return (
    <StaticMarkdownContext>
      <SplitPanel.Root>
        <SplitPanel.Body>
          <Show when={!isTouchDevice()} fallback={touchLayout()}>
            <div class="size-full min-h-0 bg-panel">
              <Show when={feedHost()} fallback={dockedLayout()}>
                {(host) => feedLayout(host)}
              </Show>
            </div>
          </Show>
        </SplitPanel.Body>
      </SplitPanel.Root>
    </StaticMarkdownContext>
  );
}
