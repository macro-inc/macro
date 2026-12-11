import { listOwnedSlotName } from '@app/components/list';
import { isListViewID } from '@app/constants/list-views';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { registerListNavigationSource } from '@app/features/soup/collection/list-navigation-source';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { withSplitPanelOwner } from '@components/app/split-layout/layoutUtils';
import { entityIdSelector } from '@core/dom-selectors';
import { createHotkeyGroup, registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { type EntityData, isTaskEntity } from '@entity/types/entity';
import { Telemetry } from '@macro-inc/observability';
import { type Accessor, onCleanup } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import type { SoupState } from '../create-soup-state';

const reportSoupNavigationError = (error: unknown) =>
  Telemetry.error(error, { surface: 'soup-view' });

type UseSoupNavigationHotkeysOptions = {
  scopeId: string;
  soup: SoupState;
  splitHandle: SplitHandle;
  virtualizerHandle: Accessor<VirtualizerHandle | undefined>;
  hasNextPage?: Accessor<boolean>;
  isFetching?: Accessor<boolean>;
  isFetchingNextPage?: Accessor<boolean>;
  fetchNextPage?: () => Promise<void>;
  error?: Accessor<Error | null>;
  /** Server-grouped lists continue each group with its own pages. */
  groupPaging?: {
    load: (groupKey: string) => Promise<void>;
    isLoading: (groupKey: string) => boolean;
    failed: (groupKey: string) => boolean;
  };
  /** From `createKeyboardReturn`: a move brings focus back from a button
   * beside the list. */
  bringKeyboardIn: () => void;
  /**
   * In Search, H collapses what is open like ArrowLeft: a result's matches,
   * and the other matching chats once listed under the best matches.
   */
  search?: {
    active: Accessor<boolean>;
    shownChatIds: Accessor<string[]>;
    foldChats: () => void;
    /** The row that lists those chats or folds them again, while it shows,
     * and the row it sits under. */
    chatsFold?: Accessor<ChatsFold | undefined>;
  };
};

type ChatsFold = { button: HTMLButtonElement; underId: string };

type MountedList = {
  virtualizer?: Accessor<VirtualizerHandle | undefined>;
  bringKeyboardIn?: () => void;
  /** Moves the keyboard onto or off a row that sits between the list's rows;
   * true when that was the whole move. */
  stepBetweenRows?: (offset: 1 | -1) => boolean;
};

// These callbacks outlive SoupViewList. Keep their closure separate from the
// mounted view, and release the only routes back to it (its virtualizer and
// its focus) on cleanup.
function createPersistentNavigation(
  options: Omit<
    UseSoupNavigationHotkeysOptions,
    'virtualizerHandle' | 'bringKeyboardIn'
  >,
  mounted: MountedList
) {
  const { scopeId, soup, splitHandle } = options;
  const notificationSource = useGlobalNotificationSource();

  const scrollTo = (index: number) => {
    const handle = mounted.virtualizer?.();

    if (!handle) return;

    handle.scrollToIndex(index, {
      align: 'nearest',
    });
  };

  const navigationReferredFrom = () => {
    const content = splitHandle.content();

    if (content.type === 'component' && isListViewID(content.id)) {
      return content.id;
    }

    const referredFrom = splitHandle.referredFrom();
    return isListViewID(referredFrom) ? referredFrom : undefined;
  };

  const viewId = navigationReferredFrom();
  if (viewId) {
    // Keep navigation available when the list view leaves the split's content.
    withSplitPanelOwner(listOwnedSlotName('navigation-source'), () =>
      registerListNavigationSource(splitHandle, {
        viewId,
        entities: () =>
          soup
            .rows()
            .flatMap((row) =>
              row.getIsGrouped() || row.getIsLoadMore() ? [] : [row.original]
            ),
        hasMore: () => options.hasNextPage?.() ?? false,
        loadMore: async () => {
          await options.fetchNextPage?.();
          const error = options.error?.();
          if (error) throw error;
        },
      })
    );
  }

  const openEntity = async (entity: EntityData) => {
    const handleContent = splitHandle.content().type;

    if (handleContent === 'component' || handleContent === 'project') return;

    await openEntityInSplitFromUnifiedList(entity, {
      splitHandle,
      mergeHistory: true,
      referredFrom: navigationReferredFrom(),
      notificationSource,
    });
  };

  const navigateToOpenableEntity = (offset: -1 | 1) =>
    soup.navigate.by(offset, { skipGroupHeaders: true, skipLoadMore: true });

  // A group's next page continues right after the focused row: wait for it
  // rather than skipping the rest of the group. A failed page lets focus move on.
  const pendingGroupPage = () => {
    const { groupPaging } = options;
    if (!groupPaging) return;
    const next = soup.rows()[soup.focus.index() + 1];
    if (!next?.getIsLoadMore() || !next.group?.isExpanded()) return;
    if (groupPaging.failed(next.group.key)) return;
    return next.group.key;
  };

  const { fetchNextPage, isFetching, isFetchingNextPage, hasNextPage } =
    options;

  const LOAD_MORE_DISTANCE_FROM_END = 3;

  const fetchNextPageIfNeeded = () => {
    if (!hasNextPage?.() || isFetching?.() || isFetchingNextPage?.()) return;
    fetchNextPage?.().catch(reportSoupNavigationError);
  };

  const navigateDown = () => {
    if (mounted.stepBetweenRows?.(1)) return true;
    mounted.bringKeyboardIn?.();
    const groupKey = pendingGroupPage();
    if (groupKey !== undefined) {
      if (!options.groupPaging?.isLoading(groupKey))
        options.groupPaging?.load(groupKey).catch(reportSoupNavigationError);
      return true;
    }

    const rowCount = soup.rows().length;
    const next = navigateToOpenableEntity(1);

    if (!next) {
      fetchNextPageIfNeeded();
      return true;
    }

    scrollTo(next.index);
    openEntity(next.row.original).catch(reportSoupNavigationError);

    if (next.index >= rowCount - 1 - LOAD_MORE_DISTANCE_FROM_END) {
      fetchNextPageIfNeeded();
    }

    return true;
  };

  const navigateUp = () => {
    if (mounted.stepBetweenRows?.(-1)) return true;
    mounted.bringKeyboardIn?.();
    const next = navigateToOpenableEntity(-1);

    if (!next) return true;

    scrollTo(next.index);
    openEntity(next.row.original).catch(reportSoupNavigationError);

    return true;
  };

  const canRunListNavigation = () => {
    const contentType = splitHandle.content().type;
    const referredFrom = navigationReferredFrom();
    return (
      contentType === 'component' ||
      contentType === 'project' ||
      referredFrom === 'home' ||
      referredFrom === 'mail'
    );
  };

  // Keep j/k registered on the split scope after the list unmounts. When an
  // entity is opened from a list into the same split, this lets j/k continue
  // navigating the originating soup list and update the split content.
  registerHotkey({
    hotkey: ['j'],
    scopeId,
    description: 'Down',
    hotkeyToken: TOKENS.entity.step.end,
    condition: canRunListNavigation,
    keyDownHandler: navigateDown,
    hide: true,
    disposeWithOwner: false,
  });

  // Keep j/k registered on the split scope after the list unmounts. When an
  // entity is opened from a list into the same split, this lets j/k continue
  // navigating the originating soup list and update the split content.
  registerHotkey({
    hotkey: ['k'],
    scopeId,
    hotkeyToken: TOKENS.entity.step.start,
    description: 'Up',
    condition: canRunListNavigation,
    keyDownHandler: navigateUp,
    hide: true,
    disposeWithOwner: false,
  });

  return { scrollTo, navigateDown, navigateUp, fetchNextPageIfNeeded };
}

export const useSoupNavigationHotkeys = (
  options: UseSoupNavigationHotkeysOptions
) => {
  const { scopeId, soup, splitHandle } = options;
  const mounted: MountedList = {
    virtualizer: options.virtualizerHandle,
    bringKeyboardIn: options.bringKeyboardIn,
  };
  onCleanup(() => {
    mounted.virtualizer = undefined;
    mounted.bringKeyboardIn = undefined;
    mounted.stepBetweenRows = undefined;
  });
  const { scrollTo, navigateDown, navigateUp, fetchNextPageIfNeeded } =
    createPersistentNavigation(
      {
        scopeId,
        soup,
        splitHandle,
        hasNextPage: options.hasNextPage,
        isFetching: options.isFetching,
        isFetchingNextPage: options.isFetchingNextPage,
        fetchNextPage: options.fetchNextPage,
        error: options.error,
        groupPaging: options.groupPaging,
      },
      mounted
    );

  // The keyboard is on Search's chats fold row while its button has focus and
  // no row does: a row the pointer moves onto takes it back.
  const chatsFoldWithKeyboard = () => {
    if (soup.focus.id() !== undefined) return;
    const fold = options.search?.chatsFold?.();
    if (fold?.button !== document.activeElement) return;
    return fold;
  };

  const chatsListed = () => (options.search?.shownChatIds().length ?? 0) > 0;

  // Search's chats fold row sits between the row it is under and the next
  // one, outside the list's rows: the keyboard stops on its button, with no
  // row focused, so Enter presses it and row keys act on no row. Leaving it
  // moves on from the row it is under.
  const leaveChatsFold = () => {
    const fold = chatsFoldWithKeyboard();
    if (!fold) return;
    const under = soup.navigate.toId(fold.underId);
    options.bringKeyboardIn();
    return under;
  };

  mounted.stepBetweenRows = (offset) => {
    const fold = options.search?.chatsFold?.();
    if (!fold) return false;

    if (chatsFoldWithKeyboard()) {
      // Down from the last thing in the list stays there, as on a last row.
      if (offset === 1) {
        const openableAfter = soup
          .rows()
          .slice(soup.items.indexOf(fold.underId) + 1)
          .some((row) => !row.getIsGrouped() && !row.getIsLoadMore());
        if (!openableAfter) {
          fetchNextPageIfNeeded();
          return true;
        }
      }

      const under = leaveChatsFold();
      if (offset === 1 || !under) return false;
      scrollTo(under.index);
      return true;
    }

    // Down from the row it is under, or up from the next row, lands on it.
    const focusedId = soup.focus.id();
    if (focusedId === undefined) return false;
    let underIndex = soup.focus.index();
    if (offset === -1) {
      if (focusedId === fold.underId) return false;
      const above = soup.navigate.peekOffset(-1, {
        skipGroupHeaders: true,
        skipLoadMore: true,
      });
      underIndex = above?.index ?? -1;
    }
    if (soup.rows()[underIndex]?.id !== fold.underId) return false;

    soup.focus.clear();
    fold.button.focus({ preventScroll: true });
    scrollTo(underIndex);
    return true;
  };

  const navigateAndSelectEntity = (offset: number) => {
    const nextRow = soup.navigate.by(offset, {
      skipGroupHeaders: true,
      skipLoadMore: true,
    });
    if (!nextRow) return true;
    soup.selection.select(nextRow.row.original);
    scrollTo(nextRow.index);
    return true;
  };

  const handleNavigationSelection = (offset: number) => {
    leaveChatsFold();
    options.bringKeyboardIn();
    const focusedEntity = soup.focus.item();
    const next = soup.navigate.peekOffset(offset, {
      skipGroupHeaders: true,
      skipLoadMore: true,
    });

    const selection = soup.selection;

    const nextEntity = next?.row.original;
    if (!nextEntity) return true;

    // At the boundary (top/bottom), peekOffset clamps and returns the
    // same item we're already focused on. No-op to avoid toggling.
    if (focusedEntity && nextEntity.id === focusedEntity.id) return true;

    if (!focusedEntity) {
      navigateAndSelectEntity(offset);
      return true;
    }

    if (selection.count() === 0) {
      selection.toggle(focusedEntity);
      return true;
    }

    if (
      !selection.isSelected(focusedEntity.id) &&
      !selection.isSelected(nextEntity.id)
    ) {
      selection.toggle(focusedEntity);
      navigateAndSelectEntity(offset);
      return true;
    }

    if (selection.isSelected(nextEntity.id)) {
      selection.toggle(focusedEntity);
      soup.navigate.by(offset, { skipGroupHeaders: true, skipLoadMore: true });
      scrollTo(next.index);
      return true;
    }

    navigateAndSelectEntity(offset);

    return true;
  };

  const group = createHotkeyGroup();

  registerHotkey({
    hotkey: ['arrowdown'],
    scopeId,
    description: 'Down',
    keyDownHandler: navigateDown,
    hide: true,
  }).withGroup(group);

  registerHotkey({
    hotkey: ['arrowup'],
    scopeId,
    description: 'Up',
    keyDownHandler: navigateUp,
    hide: true,
  }).withGroup(group);

  // Select up - 'shift+arrowup'; Shift+K moves to the split above.
  registerHotkey({
    hotkey: ['shift+arrowup'],
    scopeId,
    description: 'Select up',
    hotkeyToken: TOKENS.entity.select.start,
    keyDownHandler: () => {
      return handleNavigationSelection(-1);
    },
    hide: true,
  }).withGroup(group);

  // Select down - 'shift+arrowdown'; Shift+J moves to the split below.
  registerHotkey({
    hotkey: ['shift+arrowdown'],
    scopeId,
    description: 'Select down',
    hotkeyToken: TOKENS.entity.select.end,
    keyDownHandler: () => {
      return handleNavigationSelection(1);
    },
    hide: true,
  }).withGroup(group);

  const getCollapsibleToggle = () => {
    const focusedId = soup.focus.id();
    if (!focusedId) return undefined;
    const splitEl = document.querySelector(
      `[data-split-id="${splitHandle.id}"]`
    );
    if (!splitEl) return undefined;
    const entityEl = splitEl.querySelector(entityIdSelector(focusedId));
    if (!entityEl) return undefined;
    return entityEl.querySelector(
      'button[data-collapsible-toggle]'
    ) as HTMLButtonElement | null;
  };

  // When the focused row is a group header, drive it toward `targetExpanded`.
  // Returns true if it toggled, false if already in that state, or undefined
  // when the focused row isn't a group header so the caller can fall through.
  const toggleFocusedGroupHeader = (
    targetExpanded: boolean
  ): boolean | undefined => {
    const focusedRow = soup.focus.row();
    if (!focusedRow?.getIsGrouped() || !focusedRow.group) return undefined;
    if (focusedRow.group.isExpanded() === targetExpanded) return false;
    focusedRow.group.toggle();
    return true;
  };

  const expandedToggle = () => {
    const toggle = getCollapsibleToggle();
    return toggle?.dataset.collapsibleState === 'expanded' ? toggle : undefined;
  };

  // Folds the chats Search lists under its best matches, from one of them.
  const shownChatsFold = () => {
    const search = options.search;
    const focusedId = soup.focus.id();
    if (!search?.active() || !focusedId) return undefined;
    return search.shownChatIds().includes(focusedId)
      ? search.foldChats
      : undefined;
  };

  // H stays Remind me on rows other than tasks, unless Search has something
  // open there.
  const hCollapses = (openInSearch: boolean) => {
    const row = soup.focus.row();
    if (row && isTaskEntity(row.original)) return true;
    return openInSearch && !!options.search?.active();
  };

  registerHotkey({
    hotkey: ['h'],
    scopeId,
    description: 'Collapse group',
    hotkeyToken: TOKENS.unifiedList.navigation.collapseGroup,
    // Consume H on headers even when already collapsed; selected entities
    // elsewhere must not turn this into a reminder action.
    keyDownHandler: () => toggleFocusedGroupHeader(false) !== undefined,
    registrationType: 'add',
    handlerPriority: 4,
    hide: true,
  }).withGroup(group);

  registerHotkey({
    hotkey: ['arrowleft', 'h'],
    scopeId,
    description: 'Collapse item',
    hotkeyToken: TOKENS.unifiedList.navigation.parent,
    keyDownHandler: (event) => {
      const fold = chatsFoldWithKeyboard();
      if (fold) {
        // Like a group header, the row consumes H even with the chats folded.
        if (!chatsListed()) return event?.key.toLowerCase() === 'h';
        options.search?.foldChats();
        return true;
      }

      const toggle = expandedToggle();
      const foldChats = shownChatsFold();
      if (
        event?.key.toLowerCase() === 'h' &&
        !hCollapses(!!toggle || !!foldChats)
      )
        return false;
      const groupHandled = toggleFocusedGroupHeader(false);
      if (groupHandled !== undefined) return groupHandled;

      if (toggle) {
        toggle.click();
        return true;
      }

      if (foldChats) {
        foldChats();
        return true;
      }

      // From a child row, collapse its parent group and focus the header.
      const focusedGroup = soup.focus.row()?.group;
      if (focusedGroup?.isExpanded()) {
        focusedGroup.toggle();
        const header = soup.navigate.toId(`header:${focusedGroup.key}`);
        if (header) scrollTo(header.index);
        return true;
      }

      return false;
    },
    registrationType: 'add',
    handlerPriority: 4,
    hide: true,
  }).withGroup(group);

  registerHotkey({
    hotkey: ['l', 'arrowright'],
    scopeId,
    description: 'Expand item',
    hotkeyToken: TOKENS.unifiedList.navigation.child,
    keyDownHandler: () => {
      const fold = chatsFoldWithKeyboard();
      if (fold) {
        if (chatsListed()) return false;
        fold.button.click();
        return true;
      }

      const groupHandled = toggleFocusedGroupHeader(true);
      if (groupHandled !== undefined) return groupHandled;

      const toggle = getCollapsibleToggle();
      if (toggle?.dataset.collapsibleState === 'collapsed') {
        toggle.click();
        return true;
      }

      return false;
    },
    registrationType: 'add',
    handlerPriority: 4,
    hide: true,
  }).withGroup(group);

  onCleanup(() => group.dispose());
};
