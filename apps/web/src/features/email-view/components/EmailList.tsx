import { TutorialRow } from '@app/features/video-tutorials';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { QueuedSendStatus } from '../../email-compose/queued-send-status';
import { ReadReceiptActivityMarker } from '../../email-message/views/read-receipt-history';
import '@entity/composed/ListEntity.css';
import {
  type ListActivation,
  type ListKey,
  useListInteractions,
} from '@app/components/list';
import { StickyVirtualizer } from '@app/components/list/StickyVirtualizer';
import { ViewShellListActiveContext } from '@app/components/view-shell/view-shell-context';
import { CommandState } from '@app/features/command/state';
import {
  resolveEntityActionViewContext,
  toEntityActionListState,
  useEntityActionHotkeys,
} from '@app/features/next-soup/actions';
import { SoupListSkeleton } from '@app/features/next-soup/soup-view/soup-list-skeleton';
import { EmailRowSchedule } from '@app/features/reminders/views/email-row-schedule';
import {
  createSoupEntityActions,
  MaybeSoupEntityActionDrawerManager,
  SoupEntityContextMenu,
  viewedProjectIdFromContent,
} from '@app/features/soup';
import { DEBUG_SETTING_KEYS, useDebugSetting } from '@app/lib/debugSettings';
import { t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import { useHotkeyInterceptor } from '@app/signal/hotkeyRoot';
import { PullToRefresh } from '@components/app/mobile/PullToRefresh';
import { holdRowPress } from '@components/app/mobile/rowPress';
import { SwipableRowProvider } from '@components/app/mobile/SwipableRow';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { createSplitAutofocus } from '@components/app/split-layout/utils/createSplitAutofocus';
import { toast } from '@core/component/Toast/Toast';
import { useAddInboxFlow } from '@core/email-link';
import { hotkeyScopeTree } from '@core/hotkey/state';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createScrollTopFade } from '@core/util/createScrollTopFade';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type EntityData,
  EntitySelectionToolbar,
  isEmailEntity,
  ListEntity,
  ListLayoutProvider,
  type WithNotification,
} from '@entity';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { useRestoreEmailFolderMutation } from '@queries/email/folders';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, cn } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import {
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  Match,
  on,
  onCleanup,
  type Setter,
  Show,
  Suspense,
  Switch,
  useContext,
} from 'solid-js';
import type { CacheSnapshot } from 'virtua';
import type { VirtualizerHandle } from 'virtua/solid';
import { canMarkNotDone } from '../../next-soup/actions/can-mark-not-done';
import { openEntityInSplitFromUnifiedList } from '../../next-soup/utils';
import { canSearchEmailTab, isExcludedEmailFolder } from '../constants';
import { emailListHandlesKeyEvent } from '../email-list-activation';
import {
  type EmailListActivationMetadata,
  useEmailView,
} from '../email-view-context';
import {
  createEmailListEntryStorage,
  DEFAULT_EMAIL_LIST_STATE,
  type EmailListStateSnapshot,
} from '../persistence';
import { createEmailOpenThread } from '../primitives/create-email-open-thread';
import { createEmailRowLabels } from '../primitives/create-email-row-labels';
import { createSearchScrollReset } from '../primitives/create-search-scroll-reset';
import { emailRowStyle } from '../primitives/email-row-style';
import { createEmailFolderRestore } from '../primitives/folder-restore';
import { createEmailRowActionState } from '../primitives/row-action-state';
import { createScrollAnchor } from '../primitives/scroll-anchor';
import type { EmailDataSourceItem } from '../queries/use-email-query';
import type { EmailListPane } from '../reader-pane';
import { formatEmailSearch } from '../search/email-search-scope';
import { EMAIL_TOUR } from '../tour';
import { useEmailListHotkeys } from '../use-email-list-hotkeys';
import { EmailDateGroupHeader } from './EmailDateGroupHeader';
import { EmailEmptyState } from './EmailEmptyState';
import {
  EMAIL_FOCUS_WIDE_BREAKPOINT,
  EmailFocusPreviewLeading,
  EmailFocusReason,
  EmailFocusScore,
} from './EmailFocusBadges';
import { EmailRowActions, EmailStarAction } from './EmailRowActions';
import { EmailSearchLocation } from './EmailSearchLocation';

type EmailActionRow = {
  entity: WithNotification<EntityData>;
  rowId: string;
};

export type EmailListProps = {
  /** The focusable list root, for callers that hand keyboard focus back. */
  ref?: (element: HTMLDivElement) => void;
  /** Present while threads open in a reading pane beside the list. */
  pane?: EmailListPane;
};

/**
 * Each split's last measured list, so a list that remounts after a thread
 * closes lays its rows out as before and its saved offset lands on the same
 * rows. Bounded: one entry per recently used split.
 */
const savedLayouts = new Map<
  string,
  {
    scope: string;
    cache: CacheSnapshot;
    offset: number;
    focusKey: ListKey | undefined;
  }
>();
const MAX_SAVED_LAYOUTS = 20;

type EmailThreadRow = Extract<EmailDataSourceItem, { kind: 'entity' }>;

const isGroupHeaderRow = (row: EmailDataSourceItem) =>
  row.kind === 'group-header';

export function EmailList(props: EmailListProps) {
  const {
    state,
    source,
    list,
    registerListActivationHandler,
    registerListFocus,
    openThread,
    closeThread,
    recordListOpen,
    requestThreadFocus,
    selectedThread,
    filterByTag,
    searchHasText,
    parsedSearch,
  } = useEmailView();
  // Query loading can replace the empty state without ending the connect flow.
  const connectInbox = useAddInboxFlow();
  const emailRowLabels = createEmailRowLabels();
  const rowLabelsFor = (entity: EntityData) =>
    isEmailEntity(entity) ? emailRowLabels(entity) : undefined;
  const analytics = useAnalytics();
  // Results of a search that reaches beyond the inbox say which are archived.
  const searchReachesArchived = () => {
    const search = parsedSearch();
    if (!canSearchEmailTab(state.tab) || !search.query) return false;

    // The inbox views hold no archived mail, and in Archived it all is.
    const scope = search.scope;
    return (
      scope === undefined ||
      !['inbox', 'focus', 'signal', 'noise', 'archived'].includes(scope)
    );
  };
  usePending('email.list.items', () => source.isLoading());
  // The wait is still a wait when the previous rows stay on screen for it.
  const showsPreviousRows = () => source.showsPreviousRows?.() ?? false;
  usePending('email.list.search_results', showsPreviousRows);
  const panel = useSplitPanelOrThrow();
  const notificationSource = useGlobalNotificationSource();

  function openEntity(
    entity: EntityData,
    options: {
      event?: MouseEvent;
      openInNewSplit?: boolean;
    } = {}
  ) {
    markRowNotificationsSeenOnOpen(entity, notificationSource);
    const releaseRowPress = options.event
      ? holdRowPress(options.event)
      : undefined;

    fireAndForget(
      openEntityInSplitFromUnifiedList(entity, {
        splitHandle: panel.handle,
        referredFrom: 'mail',
        openInNewSplit: options.openInNewSplit,
      }).finally(() => releaseRowPress?.()),
      'open-entity-in-split'
    );
  }

  // Its place among the listed threads, day headers left out.
  function trackFocusThreadOpen(row: EmailThreadRow) {
    if (state.tab !== 'focus') return;
    // Activating the thread the pane already shows opens nothing new.
    if (selectedThread()?.id === row.entity.id) return;
    const threads = source.items().filter((item) => item.kind === 'entity');
    analytics.track('email_focus_thread_opened', {
      position: threads.findIndex((thread) => thread.id === row.id),
      rows: threads.length,
      sort: state.focusSort,
    });
  }

  function onActivate({
    item,
    metadata,
  }: ListActivation<EmailDataSourceItem, EmailListActivationMetadata>) {
    if (item.kind === 'load-more') {
      if (!item.isLoading) void source.loadMore().catch(() => {});

      return;
    }

    if (item.kind !== 'entity') return;

    const sourceRow = source.items().find((row) => row.id === item.id);

    if (sourceRow?.kind !== 'entity') return;

    // The row opens now, not the one a keyboard move left the pane to follow.
    paneThread.cancelFollow();
    trackFocusThreadOpen(sourceRow);

    const newSplit =
      metadata?.newSplit === true || metadata?.event?.shiftKey === true;
    const inPlace = !newSplit && metadata?.event?.altKey !== true;

    if (
      inPlace &&
      openThread(
        { id: sourceRow.entity.id, fallbackName: sourceRow.entity.name },
        // Opening a row in the pane hands it the keyboard, so r, e and the
        // message arrows act on the thread just opened.
        { event: metadata?.event, takeKeyboard: props.pane !== undefined }
      )
    ) {
      return;
    }

    if (!inPlace) recordListOpen(sourceRow.entity.id);
    openEntity(sourceRow.entity, {
      event: metadata?.event,
      openInNewSplit: newSplit,
    });
  }

  registerListActivationHandler(onActivate);

  const { buildActionGroups, isFavorited } = createSoupEntityActions();
  const entityActionViewContext = () =>
    resolveEntityActionViewContext({
      activeListView: panel.handle.content().id,
      activeTab: state.tab,
    });

  // Focus's day headers stay pinned while its chronological list scrolls.
  const pinsDateHeaders = () =>
    state.tab === 'focus' && state.focusSort === 'recent';
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  // The top-edge fade would wash out a pinned header.
  createScrollTopFade(() => (pinsDateHeaders() ? undefined : viewport()));
  const [topSpacer, setTopSpacer] = createSignal<HTMLDivElement>();
  const topSpacerSize = createElementSize(topSpacer);
  // The virtualizer's item offsets exclude this; its scroll offset includes it.
  // The top spacer holds the touch inset and the pinned tutorial row.
  const listStartMargin = () => topSpacerSize.height ?? 0;
  const [emptyViewport, setEmptyViewport] = createSignal<HTMLDivElement>();
  const [grid, setGrid] = createSignal<HTMLDivElement>();
  // Coming back from a thread, or toggling the reading pane, remounts the
  // list with focus on the page; the list takes it so its keys and
  // screen-reader cursor work.
  createSplitAutofocus({
    element: () => grid() ?? null,
    enabled: () => panel.isPanelActive() && !isTouchDevice(),
  });
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  const [isPullRefreshing, setIsPullRefreshing] = createSignal(false);
  const forceEmptyState = useDebugSetting(
    DEBUG_SETTING_KEYS.FORCE_EMPTY_STATES
  );

  // Kept as the user scrolls: the virtualizer drops its handle while it
  // unmounts, before this list's state is saved.
  let scrollOffset = DEFAULT_EMAIL_LIST_STATE.scrollOffset;
  let lastHandle: VirtualizerHandle | undefined;
  const readListState = (): EmailListStateSnapshot => ({
    focusKey: list.focus.requestedKey(),
    scrollOffset: virtualizer()?.scrollOffset ?? scrollOffset,
  });

  const applyListState: Setter<EmailListStateSnapshot> = (next) => {
    const current = readListState();
    const value = typeof next === 'function' ? next(current) : next;

    // The view-owned controller survives inline detail navigation. Restore
    // persisted focus only on a cold mount that has no live focus to preserve.
    if (current.focusKey === undefined && value.focusKey !== undefined) {
      list.focus.restore(value.focusKey, { reason: 'restore' });
    }

    scrollOffset = value.scrollOffset;
    if (value.scrollOffset !== current.scrollOffset) {
      virtualizer()?.scrollTo(value.scrollOffset);
    }

    return value;
  };
  const [, setPersistedListState] = makePersistedState(
    [readListState, applyListState],
    { storages: createEmailListEntryStorage(panel.handle) }
  );

  const rows = source.items;
  const scrollAnchor = createScrollAnchor({ scroller: viewport, rows });

  const swipeRowsByEntityId = createMemo(() => {
    const entities = new Map<string, EmailActionRow>();

    for (const row of rows()) {
      if (row.kind !== 'entity') continue;

      entities.set(row.entity.id, { entity: row.entity, rowId: row.id });
    }

    return entities;
  });

  const selectedEntities = createMemo(() =>
    list.selection
      .items()
      .flatMap((row) => (row.kind === 'entity' ? [row.entity] : []))
  );

  const focusedEntity = () => {
    const row = list.focus.result()?.item;
    return row?.kind === 'entity' ? row.entity : undefined;
  };

  // With a reading pane, the open thread follows the keyboard cursor. Held
  // keys settle first; following replaces history rather than adding to it.
  const paneThread = createEmailOpenThread({
    shownThreadId: () => (props.pane ? selectedThread()?.id : undefined),
    rowIdOf: (threadId) => swipeRowsByEntityId().get(threadId)?.rowId,
    list,
    focusList: () => grid()?.focus({ preventScroll: true }),
    closePane: () => {
      closeThread();
      grid()?.focus({ preventScroll: true });
    },
    openInPane: (entity) => {
      if (!props.pane || entity.type !== 'email') return;
      requestThreadFocus(undefined);
      openThread(
        { id: entity.id, fallbackName: entity.name },
        { replace: true, keepActive: true }
      );
    },
  });
  // The row the cursor was on before its latest move, read when an action
  // moves the cursor: the pane follows only if it showed that row.
  let previousCursorId: string | undefined;
  createComputed(
    on(
      () => focusedEntity()?.id,
      (_id, previous) => {
        previousCursorId = previous;
      }
    )
  );
  // While the reader has the keyboard the list's keys stand down.
  const listActive = useContext(ViewShellListActiveContext);
  const listHasKeyboard = () =>
    listActive() &&
    panel.isPanelActive() &&
    !(props.pane?.readerHasKeyboard() ?? false);

  const [collapseEntity, setCollapseEntity] =
    createSignal<(entityId: string) => Promise<void>>();

  const restoreListFocus = () => grid()?.focus();
  registerListFocus(restoreListFocus);
  onCleanup(() => setGrid(undefined));
  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => (row.kind === 'entity' ? row.entity : undefined),
    positions: source.positions,
    collapse: {
      // Signal and Noise remove archived threads; finish the row animation first.
      enabled: () =>
        isTouchDevice() && (state.tab === 'important' || state.tab === 'noise'),
      run: async (entityId) => {
        await collapseEntity()?.(entityId);
      },
    },
    onFocus: (target) => {
      // Mark done moved past the open thread: the pane follows. An action
      // on another row (under the pointer) leaves the pane where it is.
      paneThread.actionMovedCursor(target?.entity, previousCursorId);
      if (target) {
        virtualizer()?.scrollToIndex(target.index, { align: 'nearest' });
      }

      grid()?.focus();
    },
    onEmailTrash: paneThread.trashed,
    restoreRowFocus: (rowId) => {
      paneThread.restoreRowFocus(rowId);
      // Restored rows and scroll anchoring settle before focus is revealed.
      requestAnimationFrame(() => {
        const handle = virtualizer();
        if (!disposed && list.focus.key() === rowId && handle) {
          revealFocusedRow(handle);
        }
      });
    },
    openEntity: paneThread.openEntity,
    restoreFocus: restoreListFocus,
    focusScope: () => {
      if (!listActive() || !panel.isPanelActive() || !grid()?.isConnected)
        return;
      const search = canSearchEmailTab(state.tab) ? parsedSearch() : undefined;
      return JSON.stringify([
        listScope(),
        state.facets,
        state.conditions,
        search?.query,
        search?.scope,
        search?.unsearched,
      ]);
    },
  });

  const listInteractions = useListInteractions({
    controller: list,
    scopeId: panel.splitHotkeyScope,
    scrollHandle: virtualizer,
    enabled: listHasKeyboard,
    element: grid,
    navigation: {
      onNavigate: (event) => {
        const row = event.result?.item;
        if (row?.kind === 'entity') paneThread.followInPane(row.entity);
        if (event.kind !== 'move' || event.direction !== 1) return;
        if (source.isLoadingMore() || source.error() || !source.hasMore())
          return;

        const distanceFromEnd = event.result
          ? list.items.count() - event.result.index - 1
          : 0;

        if (distanceFromEnd > 3) return;

        void source.loadMore().catch(() => {});
      },
    },
    activation: {
      shouldHandleKeyEvent: emailListHandlesKeyEvent,
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
      alternateDescription: 'Open in new split',
    },
  });

  useEntityActionHotkeys({
    scopeId: panel.splitHotkeyScope,
    list: actionState,
    selectedEntities,
    focusedEntity,
    restoreFocus: restoreListFocus,
    viewContext: entityActionViewContext,
    splitHandle: panel.handle,
    condition: listHasKeyboard,
    extraFavoriteHotkey: { hotkey: 's', hotkeyToken: TOKENS.email.star },
    extraMuteHotkey: { hotkey: 'shift+m', hotkeyToken: TOKENS.email.mute },
  });

  useEmailListHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: listHasKeyboard,
    selectedEntities,
    clearSelection: listInteractions.selection.clear,
  });

  function actionGroupsFor(row: EmailActionRow) {
    const content = panel.handle.content();

    return buildActionGroups(actionState, [row.entity], {
      viewContext: entityActionViewContext(),
      viewedProjectId: viewedProjectIdFromContent(content),
      splitHandle: panel.handle,
    });
  }

  const rowActionFor = (row: EmailActionRow, id: string) =>
    actionGroupsFor(row)
      .flatMap((group) => group.items)
      .find((action) => action.id === id);
  const markDoneActionFor = (row: EmailActionRow) =>
    rowActionFor(row, 'mark-done');
  const remindActionFor = (row: EmailActionRow) =>
    rowActionFor(row, 'create-reminder');

  function focusActionRow(row: EmailActionRow) {
    list.focus.set(row.rowId, { reason: 'pointer', force: true });
    list.selection.setAnchor(row.rowId);
  }

  const rowActionState = createEmailRowActionState();
  const restoreFolder = useRestoreEmailFolderMutation();
  const restoreLabel = () =>
    state.tab === 'spam'
      ? t('entityActions.notSpam')
      : t('entityActions.restoreEmail');
  const restoreFolderThreads = createEmailFolderRestore({
    tab: () => state.tab,
    isPending: () => restoreFolder.isPending,
    selection: list.selection.requestedKeys,
    clearSelection: listInteractions.selection.clear,
    restore: (input) => restoreFolder.mutateAsync(input),
    onRestored: () =>
      toast.success(t('entityActions.toastEmailRestoreRequested')),
    onFailed: (count) =>
      toast.failure(t('entityActions.toastEmailRestoreFailed', { count })),
  });
  function restoreThreads(
    entities: EntityData[],
    action: { clearSelection?: boolean } = {}
  ) {
    return restoreFolderThreads(
      entities
        .filter((entity) => entity.type === 'email')
        .map((entity) => entity.id),
      action
    );
  }

  async function runRowAction(
    row: EmailActionRow,
    actionId: 'favorite' | 'mark-done' | 'mark-not-done'
  ) {
    const action = actionGroupsFor(row)
      .flatMap((group) => group.items)
      .find((item) => item.id === actionId);
    if (!action || action.disabled) return;

    await rowActionState.run(row.rowId, async () => {
      focusActionRow(row);
      try {
        await action.onClick();
      } catch {
        // Entity actions own their rollback and failure notification.
      } finally {
        grid()?.focus();
      }
    });
  }

  // The row under the pointer, while it is also the list's cursor: a keyboard
  // move since the pointer last moved takes the cursor, and E with it.
  const hoveredRow = (): EmailActionRow | undefined => {
    const element = grid()?.querySelector('[data-soup-entity]:hover');
    if (!element || list.focus.key() !== element.id) return;
    const row = rows().find((item) => item.id === element.id);
    if (row?.kind !== 'entity') return;
    return { entity: row.entity, rowId: row.id };
  };

  // Beside the reading pane the open thread keeps the keyboard, and its own E
  // would mark it done. E over another row marks that row instead, as its
  // hover Done button does, and never the open thread: a row that cannot be
  // marked done takes the key and does nothing. A leader key (g, c) waiting
  // for its second key activates a command scope under the reader's, and
  // keeps its E.
  useHotkeyInterceptor((context) => {
    if (context.eventType !== 'keydown') return false;
    if (context.pressedKeysString !== 'e' || context.isEditableFocused) {
      return false;
    }
    if (isTouchDevice()) return false;
    if (!props.pane?.readerHasKeyboard() || !panel.isPanelActive()) {
      return false;
    }
    if (hotkeyScopeTree.get(context.activeScopeId)?.type === 'command') {
      return false;
    }

    const row = hoveredRow();
    if (!row || row.entity.id === selectedThread()?.id) return false;

    if (!context.event.repeat) {
      fireAndForget(runRowAction(row, 'mark-done'), 'email-view');
    }
    return true;
  });

  function RowActions(props: { row: EmailActionRow }) {
    const archived = () =>
      props.row.entity.type === 'email' && props.row.entity.done;

    return (
      <EmailRowActions
        archived={archived()}
        canArchive={entityActionViewContext().supportsMarkDone}
        canUnarchive={canMarkNotDone(props.row.entity)}
        pending={
          rowActionState.isPending(props.row.rowId) || restoreFolder.isPending
        }
        restore={
          isExcludedEmailFolder(state.tab)
            ? {
                label: restoreLabel(),
                run: () =>
                  fireAndForget(
                    restoreThreads([props.row.entity], {
                      clearSelection: false,
                    }),
                    'email-view'
                  ),
              }
            : undefined
        }
        onFocus={() => focusActionRow(props.row)}
        onArchive={() =>
          fireAndForget(
            runRowAction(props.row, archived() ? 'mark-not-done' : 'mark-done'),
            'email-view'
          )
        }
        onCommands={() => {
          // The menu lists the row's actions only while this list's split is
          // the active one, and a press activates its split only after a
          // delay, too late when another split was active.
          panel.handle.activate();
          focusActionRow(props.row);
          CommandState.openForEntityAction([props.row.entity]);
        }}
      />
    );
  }

  let restoredScroll = false;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  function registerVirtualizer(handle?: VirtualizerHandle) {
    setVirtualizer(handle);
    if (handle) lastHandle = handle;
    if (!handle || restoredScroll) return;
    restoredScroll = true;
    // The virtualizer measures its viewport after this ref runs; a scroll
    // issued against a zero-height viewport lands in the wrong place.
    let frames = 0;
    const restore = () => {
      if (disposed) return;
      if (handle.viewportSize === 0 && frames++ < 30) {
        requestAnimationFrame(restore);
        return;
      }
      handle.scrollTo(scrollOffset);
      if (!resumed || list.focus.requestedKey() === resumed.focusKey) return;
      requestAnimationFrame(() => {
        if (!disposed) revealFocusedRow(handle);
      });
    };
    requestAnimationFrame(restore);
  }
  // j/k in the open thread moves list focus. Returning keeps the list where
  // it was and scrolls only when focus moved meanwhile to a row now off
  // screen; a row the user scrolled away from stays where it is.
  function revealFocusedRow(handle: VirtualizerHandle) {
    const focused = list.focus.index();
    if (focused < 0) return;
    const top = listStartMargin() + handle.getItemOffset(focused);
    const bottom = top + handle.getItemSize(focused);
    const viewTop = handle.scrollOffset;
    // A pinned header can cover a row within these bounds; the sticky handle
    // allows for it and leaves a row that is really in view alone.
    if (
      pinsDateHeaders() ||
      top < viewTop ||
      bottom > viewTop + handle.viewportSize
    ) {
      handle.scrollToIndex(focused, { align: 'nearest' });
    }
  }

  const hasEmailRows = () => rows().some((row) => row.kind === 'entity');
  // The tutorial introduces the inbox; search results are not the inbox.
  const showsTutorial = () => state.tab === 'important' && !searchHasText();

  function showsEmptyViewport() {
    return (
      forceEmptyState() ||
      (!source.isLoading() &&
        ((Boolean(source.error()) && !hasEmailRows()) || rows().length === 0))
    );
  }

  function pullScrollContainer() {
    return showsEmptyViewport() ? emptyViewport() : viewport();
  }

  async function pullRefresh() {
    setIsPullRefreshing(true);

    try {
      await source.refresh();
    } finally {
      setIsPullRefreshing(false);
    }
  }

  // Switching tab or inbox scope is a new list: drop focus, selection, and
  // and start from the top.
  const listScope = () =>
    `${state.tab}|${state.inboxIds === undefined ? '*' : state.inboxIds.join(',')}|${state.aliasFilter?.emailAddress ?? ''}`;
  let activeScope = listScope();
  const layoutKey = panel.handle.id;
  const savedLayout = savedLayouts.get(layoutKey);
  // Closing a thread opens the list as a new history entry with no state of
  // its own; resume from this split's last layout. Back and Forward restore
  // their entry's own state instead.
  const traversed = panel.handle.lastNavigationCause().startsWith('history-');
  const resumed =
    !traversed && savedLayout?.scope === activeScope ? savedLayout : undefined;
  const initialCache = resumed?.cache;
  if (resumed) scrollOffset = resumed.offset;
  onCleanup(() => {
    const handle = lastHandle;
    if (!handle) return;
    savedLayouts.delete(layoutKey);
    savedLayouts.set(layoutKey, {
      scope: activeScope,
      cache: handle.cache,
      offset: scrollOffset,
      focusKey: list.focus.requestedKey(),
    });
    if (savedLayouts.size > MAX_SAVED_LAYOUTS) {
      const oldest = savedLayouts.keys().next().value;
      if (oldest !== undefined) savedLayouts.delete(oldest);
    }
  });
  createEffect(() => {
    const nextScope = listScope();
    if (nextScope === activeScope) return;

    activeScope = nextScope;

    listInteractions.selection.clear();
    list.focus.clear({ reason: 'programmatic' });
    setPersistedListState((current) => ({ ...current, scrollOffset: 0 }));
  });
  createSearchScrollReset({
    query: () => formatEmailSearch(parsedSearch().scope, parsedSearch().query),
    showsPreviousRows,
    reset: () =>
      setPersistedListState((current) => ({ ...current, scrollOffset: 0 })),
  });

  createEffect(() => {
    rows();
    if (source.isLoading()) return;

    if (list.focus.result()) return;

    // A row that left the list (archived from its open thread or on another
    // device) hands focus to the row that took its place, which sits where
    // the removed row was, so the list does not scroll for it.
    const requested = list.focus.requestedKey();
    const restored = list.focus.restore(requested, {
      fallback: 'successor',
      isNavigable: (row) => row.kind === 'entity',
    });
    if (restored) return;
    // Without a surviving neighbour the key waits only while rows are still
    // arriving; otherwise (search results, a stale saved key) take the first.
    if (requested !== undefined && !hasEmailRows()) return;
    if (isTouchDevice()) return;

    list.focus.first({
      isNavigable: (row) => row.kind === 'entity',
      reason: 'restore',
    });
  });

  function checkNearEnd() {
    const handle = virtualizer();
    if (!handle) return;

    if (!source.hasMore() || source.error()) return;

    const distance =
      handle.scrollSize - handle.scrollOffset - handle.viewportSize;
    if (distance < 300 && !source.isLoadingMore()) {
      void source.loadMore().catch(() => {});
    }
  }

  const listTarget = tourTarget(EMAIL_TOUR.list);
  return (
    <MaybeSoupEntityActionDrawerManager keepOnWideTouch>
      <div
        ref={(element: HTMLDivElement) => {
          setGrid(element);
          listTarget(element);
          props.ref?.(element);
        }}
        role="grid"
        aria-label="Email"
        aria-multiselectable="true"
        aria-activedescendant={list.focus.key()}
        tabIndex={0}
        class="soup-list relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden outline-none [--color-list-highlighted:var(--color-active)]"
      >
        <Show when={state.tab === 'drafts'}>
          <QueuedSendStatus inboxIds={state.inboxIds} />
        </Show>
        <PullToRefresh
          scrollContainer={pullScrollContainer}
          onRefresh={pullRefresh}
        />

        <ListLayoutProvider
          ref={grid}
          narrowLayout="inbox"
          wideBreakpoint={
            state.tab === 'focus' ? EMAIL_FOCUS_WIDE_BREAKPOINT : undefined
          }
        >
          <SwipableRowProvider
            container={viewport}
            setCollapseEntity={setCollapseEntity}
            canSwipeLeft={(entityId) => {
              const row = swipeRowsByEntityId().get(entityId);
              return row ? markDoneActionFor(row) !== undefined : false;
            }}
            onSwipeLeft={(entityId) => {
              const row = swipeRowsByEntityId().get(entityId);
              if (!row) return;

              const action = markDoneActionFor(row);
              if (!action) return;

              focusActionRow(row);
              fireAndForget(action.onClick(), 'email-view');
            }}
            canSwipeRight={(entityId) => {
              const row = swipeRowsByEntityId().get(entityId);
              return row ? remindActionFor(row) !== undefined : false;
            }}
            onSwipeRight={(entityId) => {
              const row = swipeRowsByEntityId().get(entityId);
              if (!row) return;

              const action = remindActionFor(row);
              if (!action) return;

              focusActionRow(row);
              fireAndForget(action.onClick(), 'email-view');
            }}
            // Done removes the row; Remind me keeps it until a time is picked.
            triggerBehavior={{ left: 'fly-out', right: 'spring-back' }}
          >
            <Switch>
              <Match
                when={
                  !forceEmptyState() &&
                  source.isLoading() &&
                  !isPullRefreshing()
                }
              >
                <div class="min-h-0 flex-1 overflow-hidden touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)">
                  <SoupListSkeleton label="Loading email" />
                </div>
              </Match>

              <Match
                when={!forceEmptyState() && source.error() && !hasEmailRows()}
              >
                <div
                  ref={setEmptyViewport}
                  class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 overflow-y-auto text-sm text-ink-muted touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
                >
                  <span>Email couldn’t be loaded.</span>
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() =>
                      fireAndForget(source.refresh(), 'email-view')
                    }
                  >
                    Try again
                  </Button>
                </div>
              </Match>

              <Match when={forceEmptyState() || rows().length === 0}>
                {/* EmptyStatePanel owns the top inset below the mobile chrome. */}
                <div
                  ref={setEmptyViewport}
                  class="min-h-0 flex-1 overflow-y-auto touch:pb-(--mobile-content-inset-bottom)"
                >
                  {/* New inboxes start empty, which is when the tutorial
                      matters most. Touch devices show no tutorial, so there
                      the empty state keeps its own top inset. */}
                  <Show when={showsTutorial()}>
                    <TutorialRow tutorial="mail" />
                  </Show>
                  <EmailEmptyState onConnect={connectInbox} />
                </div>
              </Match>

              <Match when={true}>
                <div
                  ref={setViewport}
                  aria-busy={showsPreviousRows()}
                  classList={{ 'opacity-50': showsPreviousRows() }}
                  class="scrollbar-hidden min-h-0 flex-1 overflow-y-auto overscroll-none transition-opacity"
                >
                  {/* Keep insets inside the scroller so rows slide under the floating chrome. */}
                  <div ref={setTopSpacer}>
                    <div
                      aria-hidden="true"
                      class="h-0 touch:h-(--mobile-content-inset-top)"
                    />
                    <Show when={showsTutorial()}>
                      <TutorialRow tutorial="mail" />
                    </Show>
                  </div>
                  {/* A row subtree that suspends (the project crumb's preview query, say)
                      detaches only itself, not the list and its scroll position. */}
                  <Suspense
                    fallback={<SoupListSkeleton label="Loading email" />}
                  >
                    <StickyVirtualizer
                      ref={registerVirtualizer}
                      cache={initialCache}
                      data={rows()}
                      scrollRef={viewport()}
                      startMargin={listStartMargin()}
                      isSticky={
                        pinsDateHeaders() ? isGroupHeaderRow : undefined
                      }
                      stickyInset={listStartMargin()}
                      bufferSize={500}
                      itemSize={44}
                      keepMounted={
                        list.focus.index() >= 0
                          ? [list.focus.index()]
                          : undefined
                      }
                      onScroll={(offset) => {
                        scrollOffset = offset;
                        scrollAnchor.capture();
                        checkNearEnd();
                      }}
                    >
                      {(row, index) => (
                        <Switch>
                          <Match
                            when={row.kind === 'group-header' ? row : undefined}
                          >
                            {(group) => (
                              <EmailDateGroupHeader
                                row={group()}
                                isFirst={rows()[0]?.id === group().id}
                              />
                            )}
                          </Match>
                          <Match when={row.kind === 'entity' ? row : undefined}>
                            {(entityRow) => (
                              <SoupEntityContextMenu
                                entity={entityRow().entity}
                                list={actionState}
                                selectedEntities={selectedEntities}
                                viewContext={entityActionViewContext()}
                                onOpenChange={(open) => {
                                  if (!open) return;
                                  focusActionRow({
                                    entity: entityRow().entity,
                                    rowId: entityRow().id,
                                  });
                                }}
                              >
                                <div
                                  id={entityRow().id}
                                  role="row"
                                  data-soup-entity
                                >
                                  <div role="gridcell">
                                    <ListEntity
                                      entity={entityRow().entity}
                                      rowStyle={emailRowStyle()}
                                      isFirstInGroup={
                                        rows()[index() - 1]?.kind !== 'entity'
                                      }
                                      onFilterByTag={filterByTag}
                                      labels={rowLabelsFor(entityRow().entity)}
                                      meta={
                                        <>
                                          <EmailSearchLocation
                                            entity={entityRow().entity}
                                            reachesArchived={searchReachesArchived()}
                                          />
                                          <EmailFocusReason
                                            entity={entityRow().entity}
                                          />
                                        </>
                                      }
                                      timestamp={
                                        source.receiptForThread?.(
                                          entityRow().entity.id
                                        )?.observedAt
                                      }
                                      metaEnd={
                                        <>
                                          <EmailFocusScore
                                            entity={entityRow().entity}
                                          />
                                          <Show
                                            when={source.receiptForThread?.(
                                              entityRow().entity.id
                                            )}
                                          >
                                            {(activity) => (
                                              <ReadReceiptActivityMarker
                                                activity={activity()}
                                              />
                                            )}
                                          </Show>
                                        </>
                                      }
                                      previewLeading={
                                        <EmailFocusPreviewLeading
                                          entity={entityRow().entity}
                                        />
                                      }
                                      scheduleStatus={
                                        <Show
                                          when={source.reminderForThread?.(
                                            entityRow().entity.id
                                          )}
                                        >
                                          {(reminder) => (
                                            <EmailRowSchedule
                                              reminder={reminder()}
                                            />
                                          )}
                                        </Show>
                                      }
                                      leadingAction={
                                        <Show when={!isTouchDevice()}>
                                          <EmailStarAction
                                            starred={isFavorited(
                                              entityRow().entity
                                            )}
                                            pending={rowActionState.isPending(
                                              entityRow().id
                                            )}
                                            onFocus={() =>
                                              focusActionRow({
                                                entity: entityRow().entity,
                                                rowId: entityRow().id,
                                              })
                                            }
                                            onStar={() =>
                                              fireAndForget(
                                                runRowAction(
                                                  {
                                                    entity: entityRow().entity,
                                                    rowId: entityRow().id,
                                                  },
                                                  'favorite'
                                                ),
                                                'email-view'
                                              )
                                            }
                                          />
                                        </Show>
                                      }
                                      actions={
                                        <Show when={!isTouchDevice()}>
                                          <RowActions
                                            row={{
                                              entity: entityRow().entity,
                                              rowId: entityRow().id,
                                            }}
                                          />
                                        </Show>
                                      }
                                      touchActions={
                                        <Show
                                          when={isExcludedEmailFolder(
                                            state.tab
                                          )}
                                        >
                                          <RowActions
                                            row={{
                                              entity: entityRow().entity,
                                              rowId: entityRow().id,
                                            }}
                                          />
                                        </Show>
                                      }
                                      checked={list.selection.isSelected(
                                        entityRow().id
                                      )}
                                      highlighted={
                                        !isTouchDevice() &&
                                        list.focus.key() === entityRow().id
                                      }
                                      current={
                                        props.pane !== undefined &&
                                        selectedThread()?.id ===
                                          entityRow().entity.id
                                      }
                                      onMouseMove={() =>
                                        list.focus.set(entityRow().id, {
                                          reason: 'hover',
                                        })
                                      }
                                      onProjectClick={(project, event) => {
                                        const openInNewSplit = event.shiftKey;
                                        openEntity(project, {
                                          openInNewSplit,
                                        });
                                      }}
                                      onChecked={(selected, shiftKey) =>
                                        listInteractions.selection.set(
                                          entityRow().id,
                                          selected,
                                          { range: shiftKey }
                                        )
                                      }
                                      entityRowConfig={{
                                        swipeLeftColor: 'bg-success',
                                        swipeLeftRevealedComponent: (
                                          <CheckIcon class="size-8 text-surface" />
                                        ),
                                        swipeRightColor: 'bg-accent',
                                        swipeRightRevealedComponent: (
                                          <BellIcon class="size-8 text-surface" />
                                        ),
                                      }}
                                      onClick={(event) => {
                                        if (
                                          event.metaKey ||
                                          event.ctrlKey ||
                                          (isTouchDevice() &&
                                            list.selection.count() > 0)
                                        ) {
                                          listInteractions.selection.toggle(
                                            entityRow().id
                                          );
                                          return;
                                        }

                                        list.activate.key(entityRow().id, {
                                          reason: 'pointer',
                                          metadata: { event },
                                        });
                                      }}
                                    />
                                  </div>
                                </div>
                              </SoupEntityContextMenu>
                            )}
                          </Match>
                          <Match
                            when={row.kind === 'load-more' ? row : undefined}
                          >
                            {(loadMore) => (
                              <div id={loadMore().id} role="row">
                                <div
                                  role="gridcell"
                                  aria-busy={loadMore().isLoading}
                                  class={cn(
                                    'my-1 flex min-h-12 items-center justify-center rounded-lg',
                                    !isTouchDevice() &&
                                      list.focus.key() === loadMore().id &&
                                      'bg-active/60'
                                  )}
                                  onMouseMove={() =>
                                    list.focus.set(loadMore().id, {
                                      reason: 'hover',
                                    })
                                  }
                                  onClick={() =>
                                    list.activate.key(loadMore().id, {
                                      reason: 'pointer',
                                    })
                                  }
                                >
                                  <Button
                                    variant="secondary"
                                    size="xs"
                                    loading={loadMore().isLoading}
                                    class="bg-surface"
                                  >
                                    <CaretDownIcon class="size-2.5" />
                                    {loadMore().label ?? 'Load More'}
                                  </Button>
                                </div>
                              </div>
                            )}
                          </Match>
                        </Switch>
                      )}
                    </StickyVirtualizer>
                  </Suspense>
                  <Show when={isTouchDevice()}>
                    <div
                      aria-hidden="true"
                      class="h-(--mobile-content-inset-bottom)"
                    />
                  </Show>
                </div>
              </Match>
            </Switch>
          </SwipableRowProvider>
        </ListLayoutProvider>

        <Show when={selectedEntities().length > 0}>
          <EntitySelectionToolbar
            selected={selectedEntities()}
            onClear={listInteractions.selection.clear}
            list={grid}
            analyticsSource="email_view_selection_toolbar"
          >
            <Show when={isExcludedEmailFolder(state.tab)}>
              <Button
                disabled={restoreFolder.isPending}
                onClick={() =>
                  fireAndForget(
                    restoreThreads(selectedEntities()),
                    'email-view'
                  )
                }
              >
                {restoreLabel()}
              </Button>
            </Show>
          </EntitySelectionToolbar>
        </Show>
      </div>
    </MaybeSoupEntityActionDrawerManager>
  );
}
