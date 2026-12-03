import {
  clearListSearch,
  hasListSearch,
} from '@app/components/view-shell/list-search-escape';
import { GO_TO_COMMAND_SCOPE, GO_TO_LEADER_KEY } from '@app/constants/hotkeys';
import { isListViewID, type ListView } from '@app/constants/list-views';
import { CommandState } from '@app/features/command/state';
import {
  markChannelNotificationsSeenOnOpen,
  openEntityInSplitFromUnifiedList,
} from '@app/features/next-soup/utils';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { createHotkeyGroup, registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isScopeInActiveBranch } from '@core/hotkey/utils';
import {
  type EntityData,
  filterNotDoneNotifications,
  filterValidNotifications,
  isEmailEntity,
  isSearchEntity,
  isWithNotification,
  type SearchLocation,
} from '@entity';
import { Telemetry } from '@macro-inc/observability';
import { openSingleStackNotification } from '@notifications';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { type Accessor, onCleanup } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import type { SoupState } from '../create-soup-state';

const reportSoupViewError = (error: unknown) =>
  Telemetry.error(error, { surface: 'soup-view' });

type UseSoupViewHotkeysOptions = {
  onOpenProject?: (id: string) => void;
  onOpenEntity?: (entity: EntityData, event?: KeyboardEvent) => boolean;
  scopeId: string;
  soup: SoupState;
  splitHandle: SplitHandle;
  virtualizerHandle: Accessor<VirtualizerHandle | undefined>;
  currentView: Accessor<ListView | undefined>;
  fetchNextGroupPage: (groupKey: string) => Promise<void>;
  /** A row the last search left on screen while the next one loads, which
   * Enter doesn't open. */
  isKeptRow?: (id: string) => boolean;
  /** The element holding the list's rows, while it has any. A focused button
   * or link outside it answers Enter itself. */
  rows: Accessor<HTMLElement | undefined>;
  /** From `createKeyboardReturn`: Home, End and g g bring focus back from a
   * button beside the list. */
  bringKeyboardIn: () => void;
};

/**
 * A focused button or link answers Enter itself, as a click would (the filter
 * bar's Filter or Sort, the selection toolbar's Actions), as in lists on the
 * list controller, unless it sits in the list's rows: a row's checkbox that a
 * click left focused still leaves Enter to the list. A reminder button, or one
 * marked `data-owns-enter`, answers Enter wherever it is.
 */
function controlOwnsEnter(
  target: EventTarget | null | undefined,
  rows: HTMLElement | undefined
) {
  if (!(target instanceof Element)) return false;
  const control = target.closest('button, a[href]');
  if (!control) return false;
  if (control.matches('[data-reminder-action], [data-owns-enter]')) return true;
  return !rows?.contains(control);
}

/**
 * The keyboard follows the highlight: once a click has left focus on a button
 * beside the list, a key that moves the highlight (an arrow, j or k, Home,
 * End) brings focus back to the list, so Enter opens the row it lands on
 * rather than pressing that button again. A button in a region with keys of
 * its own (an open preview's Reply) keeps focus.
 */
export function createKeyboardReturn(
  view: Accessor<HTMLElement | undefined>,
  rows: Accessor<HTMLElement | undefined>
) {
  return () => {
    const element = view();
    const list = rows();
    const active = document.activeElement;
    // An empty or failed list shows no rows: its Retry keeps focus.
    if (!element || !list?.isConnected) return;
    if (!controlOwnsEnter(active, list)) return;
    if (!active?.closest('[data-hotkey-scope]')?.contains(element)) return;
    element.focus({ preventScroll: true });
  };
}

// Escape belongs to the split, not the mounted list. Do not capture view
// props, virtualizers, or the other view hotkeys in its persistent callbacks.
function registerSplitEscapeHotkey(
  scopeId: string,
  selection: SoupState['selection'],
  splitHandle: SplitHandle
) {
  const splitIsUnifiedList = () => isListViewID(splitHandle.content().id);

  // escape - Multi-purpose: Clear selection / Close spotlight
  const clearMultiCondition = () =>
    selection.count() > 0 && splitIsUnifiedList();
  const closeSpotlightCondition = () => splitHandle.isSpotLight();

  const escapeDescription = () => {
    if (clearMultiCondition()) {
      return 'Clear multi selection';
    }
    if (hasListSearch(scopeId)) {
      return 'Clear search';
    }
    if (closeSpotlightCondition()) {
      return 'Close spotlight';
    }
    return '';
  };

  // escape - Multi-purpose: Clear selection / Clear search / Close spotlight
  // Deliberately outside the group and kept past this view's unmount: the
  // soup selection and split spotlight it acts on live at the split-panel
  // level, so escape keeps working after a list entity is opened in place.
  // The token is required for a persistent registration: same-token override
  // replacement is what dedupes it when this view remounts on the same split.
  registerHotkey({
    hotkey: ['escape'],
    scopeId,
    hotkeyToken: TOKENS.soup.dismiss,
    description: escapeDescription,
    condition: () =>
      clearMultiCondition() ||
      hasListSearch(scopeId) ||
      closeSpotlightCondition(),
    keyDownHandler: () => {
      if (clearMultiCondition()) {
        const length = selection.count();
        selection.clear();
        // One Escape steps back one level, so a search waits for the next.
        if (length > 1 || hasListSearch(scopeId)) return true;
      }
      // This override eclipses the header search field's own Escape whenever
      // the field registered first, so the search is cleared from here.
      if (clearListSearch(scopeId)) return true;
      if (closeSpotlightCondition()) {
        splitHandle.toggleSpotlight();
        return true;
      }
      return false;
    },
    disposeWithOwner: false,
  });
}

export const useSoupViewHotkeys = (options: UseSoupViewHotkeysOptions) => {
  const {
    scopeId,
    soup,
    splitHandle,
    virtualizerHandle,
    currentView,
    fetchNextGroupPage,
  } = options;

  const analytics = useAnalytics();
  const notificationSource = useGlobalNotificationSource();
  registerSplitEscapeHotkey(scopeId, soup.selection, splitHandle);

  const group = createHotkeyGroup();

  // home, cmd+arrowup - Jump to top of list
  registerHotkey({
    hotkey: ['home', 'cmd+arrowup'],
    scopeId,
    hotkeyToken: TOKENS.entity.jump.home,
    description: 'Go to top of list',
    keyDownHandler: () => {
      const next = soup.navigate.toFirst();
      if (next) {
        options.bringKeyboardIn();
        virtualizerHandle()?.scrollToIndex(next.index, { align: 'nearest' });
      }
      // A search field reads an empty list from this and keeps the keys.
      return Boolean(next);
    },
    hide: true,
  }).withGroup(group);

  // Register 'g' in the global GO_TO command scope for g+g (jump to top)
  // Uses condition to only run for the soup-view that was focused when 'g' was pressed
  registerHotkey({
    hotkey: GO_TO_LEADER_KEY,
    scopeId: GO_TO_COMMAND_SCOPE,
    description: 'Go to top of list',
    condition: () => isScopeInActiveBranch(scopeId),
    keyDownHandler: () => {
      const next = soup.navigate.toFirst();
      if (next) {
        options.bringKeyboardIn();
        virtualizerHandle()?.scrollToIndex(next.index, { align: 'nearest' });
      }
      return true;
    },
    registrationType: 'add',
  }).withGroup(group);

  // shift+g, end, cmd+arrowdown - Jump to bottom of list
  registerHotkey({
    hotkey: ['shift+g', 'end', 'cmd+arrowdown'],
    scopeId,
    hotkeyToken: TOKENS.entity.jump.end,
    description: 'Go to bottom of list',
    keyDownHandler: () => {
      const next = soup.navigate.toLast();
      if (next) {
        options.bringKeyboardIn();
        virtualizerHandle()?.scrollToIndex(next.index, { align: 'nearest' });
      }
      return true;
    },
    hide: true,
  }).withGroup(group);

  const tryOpenChannelNotification = (newSplit: boolean): boolean => {
    const entity = soup.focus.item();
    if (!entity) return false;
    if (entity.type !== 'channel' || !isWithNotification(entity)) return false;
    const validNotifs = filterNotDoneNotifications(
      filterValidNotifications(entity.notifications?.() ?? [])
    );
    const splitManager = globalSplitManager();
    const didOpen =
      !!splitManager &&
      openSingleStackNotification(
        validNotifs,
        splitManager,
        newSplit,
        splitHandle
      );
    if (didOpen) {
      markChannelNotificationsSeenOnOpen(entity, notificationSource);
    }
    return didOpen;
  };

  const openEntityFromList = async (
    entity: EntityData,
    openOptions: { location?: SearchLocation; openInNewSplit?: boolean }
  ) => {
    markRowNotificationsSeenOnOpen(entity, notificationSource);
    await openEntityInSplitFromUnifiedList(entity, {
      ...openOptions,
      splitHandle,
      referredFrom: currentView(),
      notificationSource,
    });
  };

  const loadMoreInGroup = async (groupKey: string, index: number) => {
    await fetchNextGroupPage(groupKey);
    soup.navigate.toIndex(index);
    virtualizerHandle()?.scrollToIndex(index, { align: 'nearest' });
  };

  // The document hotkey runs during capture, before the control's own
  // handlers.
  const enterIsTheControls = (event?: KeyboardEvent) =>
    controlOwnsEnter(event?.target, options.rows());

  // enter - Open entity in split, toggle group, or load more
  registerHotkey({
    hotkey: ['enter'],
    hotkeyToken: TOKENS.entity.open,
    scopeId,
    description: 'Open',
    hide: true,
    keyDownHandler: (event) => {
      if (enterIsTheControls(event)) return false;
      const focusedRow = soup.focus.row();
      if (!focusedRow) return false;

      // If focused on a group header, toggle expand/collapse
      if (focusedRow.getIsGrouped() && focusedRow.group) {
        focusedRow.group.toggle();
        return true;
      }

      // If focused on a load more row, trigger load more and stay at same index
      if (focusedRow.getIsLoadMore() && focusedRow.group) {
        loadMoreInGroup(focusedRow.group.key, focusedRow.index).catch(
          reportSoupViewError
        );
        return true;
      }

      // A new search's Enter never opens the last search's rows, kept on
      // screen until its own arrive.
      const kept = soup.focus.item();
      if (kept && options.isKeptRow?.(kept.id)) return true;

      if (tryOpenChannelNotification(false)) return true;

      const entity = soup.focus.item();
      if (!entity) return false;

      if (entity.type === 'project' && options.onOpenProject) {
        options.onOpenProject(entity.id);
        return true;
      }
      if (options.onOpenEntity?.(entity, event)) return true;

      const contentHitData = isSearchEntity(entity)
        ? entity.search.contentHitData
        : undefined;
      // An email opens at its one hit; other results open at their first hit
      // through the row's own rule, as a click does.
      const location =
        isEmailEntity(entity) && contentHitData?.length === 1
          ? contentHitData[0]?.location
          : undefined;

      openEntityFromList(entity, { location }).catch(reportSoupViewError);
      return true;
    },
    displayPriority: 4,
  }).withGroup(group);

  // x - Toggle select item
  registerHotkey({
    hotkey: ['x'],
    scopeId,
    description: 'Toggle select item',
    keyDownHandler: () => {
      const entity = soup.focus.item();
      if (!entity) return false;
      soup.selection.toggle(entity);
      return true;
    },
    displayPriority: 10,
  }).withGroup(group);

  // cmd+a - Toggle select all items
  registerHotkey({
    hotkey: ['cmd+a'],
    scopeId,
    description: 'Toggle select all',
    keyDownHandler: (e) => {
      const rows = soup.rows();
      if (rows.length === 0) return false;
      e?.preventDefault();
      if (soup.selection.count() === rows.length) {
        soup.selection.clear();
      } else {
        soup.selection.set(rows.map((r) => r.original));
      }
      return true;
    },
    displayPriority: 10,
  }).withGroup(group);

  // cmd+k - Open command menu with selection context
  // When there's a selection, opens in entity action mode showing only
  // selection modification commands with a preview of the selected entities
  registerHotkey({
    scopeId,
    description: () => {
      return CommandState.isOpen() ? 'Close command menu' : 'Open command menu';
    },
    hotkeyToken: TOKENS.global.commandMenu,
    hotkey: 'cmd+k',
    condition: () => !CommandState.isOpen(),
    keyDownHandler: (e) => {
      console.log('## CMD K - soup view');
      e?.preventDefault();
      const multiSelectEntities = soup.selection.selected();

      if (multiSelectEntities.length > 0) {
        analytics.track('command_menu_open', {
          from: 'soup_view_entity_action',
        });
        // Open in entity action mode with selection
        CommandState.openForEntityAction(multiSelectEntities.slice());
      } else {
        analytics.track('command_menu_open', {
          from: 'soup_view',
        });
        // Normal toggle
        CommandState.toggle();
      }
      return true;
    },
    displayPriority: 10,
    hide: CommandState.isOpen,
    runWithInputFocused: true,
  }).withGroup(group);

  // shift+enter - Open in new split
  registerHotkey({
    hotkey: ['shift+enter'],
    scopeId,
    description: 'Open in new split',
    condition: () => soup.focus.id() !== undefined,
    keyDownHandler: (event) => {
      if (enterIsTheControls(event)) return false;

      const kept = soup.focus.item();
      if (kept && options.isKeptRow?.(kept.id)) return true;

      if (tryOpenChannelNotification(true)) return true;

      const entity = soup.focus.item();
      if (!entity) return false;
      openEntityFromList(entity, { openInNewSplit: true }).catch(
        reportSoupViewError
      );
      return true;
    },
    hide: true,
  }).withGroup(group);

  onCleanup(() => group.dispose());
};
