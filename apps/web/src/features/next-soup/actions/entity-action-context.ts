import {
  createListController,
  type ListController,
} from '@app/components/list';
import { isListViewID } from '@app/constants/list-views';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import type { SoupRow, SoupState } from '../create-soup-state';
import { canExecuteMarkDoneOnView } from './make-mark-done-action';

type MaybePromise<T> = T | Promise<T>;

export type EntityActionSenderBucket = 'signal' | 'noise';

export type EntityActionViewContext = {
  supportsMarkDone: boolean;
  supportsOpenInNewSplit: boolean;
  senderBucket: EntityActionSenderBucket | undefined;
  /**
   * How an open action treats a conversation, for views whose rows don't
   * stand for a notification. Unset views keep the open defaults.
   */
  channelNavigation?: 'latest';
  channelReadScope?: 'top-level';
};

export type EntityActionNavigationEvent = {
  actionId: string;
  entity: EntityData | undefined;
};

export type EntityActionNavigationHandler = (
  event: EntityActionNavigationEvent
) => void;

export type OpenEntity = {
  id: string;
  /** Focuses the open entity's row again, without scrolling the list. */
  refocus: () => void;
};

/** Soup list capabilities used by entity actions. */
export type EntityActionListState = {
  focus: Pick<SoupState['focus'], 'id' | 'index' | 'set'>;
  navigate: Pick<SoupState['navigate'], 'peekOffset'>;
  items: Pick<SoupState['items'], 'count' | 'get' | 'at'>;
  /** `select` is there in a list a phone can start a selection in. */
  selection: Pick<SoupState['selection'], 'clear'> &
    Partial<Pick<SoupState['selection'], 'select'>>;
  collapseEntity: Pick<
    SoupState['collapseEntity'],
    'callback' | 'shouldCollapse'
  >;
  /** Unfolds an entity's rows that a done folded but the list kept. */
  expandEntity?: { callback: () => ((entityId: string) => void) | undefined };
  /** Lists that can keep rows in place while an action changes their sort. */
  positions?: Pick<SoupState['positions'], 'hold'>;
  /**
   * The entity a list shows open, while it shows one, for a list whose focus
   * can leave it: Home's preview stays while a row's menu or a swipe focuses
   * the row it acts on. An action that takes rows away moves the list on only
   * when it takes this entity; with nothing open it moves on from focus.
   */
  openEntity?: () => OpenEntity | undefined;
  /**
   * Gives the list the keyboard back once something an action opened over it
   * (an editor, a dialog) has closed. Without it `restoreSoupFocus` looks for
   * a Soup view in the active split, so every other list passes its own.
   */
  restoreFocus?: (entityId?: string) => MaybePromise<void>;
  /** Refocuses an Undo's restored row without reopening it in a reading pane. */
  restoreRowFocus?: (rowId: string) => void;
  /** Lets a reading pane leave a trashed thread even when no row survives. */
  onEmailTrash?: (
    ids: ReadonlySet<string>,
    next: EntityData | undefined
  ) => void;
  /** The visible list's identity, or undefined when it can no longer take focus. */
  focusScope?: () => string | undefined;
};

export type EntityActionListFocusTarget = {
  key: string;
  index: number;
  entity: EntityData;
};

export type ToEntityActionListStateOptions<TItem, TMetadata> = {
  controller: ListController<TItem, TMetadata>;
  getEntity: (item: TItem) => EntityData | undefined;
  onFocus?: (
    target: EntityActionListFocusTarget | undefined
  ) => MaybePromise<void>;
  collapse?: {
    enabled: () => boolean;
    run: (entityId: string) => Promise<void>;
  };
  /** Unfolds an entity's rows that a done folded but the list kept. */
  expand?: (entityId: string) => void;
  positions?: EntityActionListState['positions'];
  openEntity?: EntityActionListState['openEntity'];
  restoreFocus?: EntityActionListState['restoreFocus'];
  restoreRowFocus?: EntityActionListState['restoreRowFocus'];
  onEmailTrash?: EntityActionListState['onEmailTrash'];
  focusScope?: EntityActionListState['focusScope'];
};

type AdaptedRow = {
  row: SoupRow;
  controllerIndex: number;
  entity: EntityData;
};

/** The Signal or Noise bucket an email is in, when the server said. */
export function emailSenderBucket(
  entity: EntityData | undefined
): EntityActionSenderBucket | undefined {
  if (entity?.type !== 'email' || entity.isSignal === undefined) return;
  return entity.isSignal ? 'signal' : 'noise';
}

/**
 * The sender bucket a view's tab shows. Views without a Signal or Noise tab
 * (Search, folders, Recent) have none, so their rows offer no sender moves.
 */
function resolveSenderBucket(
  activeTab: string | undefined
): EntityActionSenderBucket | undefined {
  if (activeTab === 'noise') return 'noise';
  if (activeTab === 'signal' || activeTab === 'important') return 'signal';
  return undefined;
}

export function resolveEntityActionViewContext(options: {
  activeListView: string;
  activeTab: string | undefined;
}): EntityActionViewContext {
  const { activeListView, activeTab } = options;

  return {
    supportsMarkDone:
      activeTab !== undefined &&
      isListViewID(activeListView) &&
      canExecuteMarkDoneOnView(activeListView, activeTab),
    supportsOpenInNewSplit: true,
    senderBucket: resolveSenderBucket(activeTab),
  };
}

/**
 * Adapts a generic list controller to the narrow Soup-shaped state consumed by
 * entity actions.
 */
export function toEntityActionListState<TItem, TMetadata>(
  options: ToEntityActionListStateOptions<TItem, TMetadata>
): EntityActionListState {
  const { controller } = options;

  const rows = (): AdaptedRow[] => {
    const result: AdaptedRow[] = [];

    controller.items.all().forEach((item, controllerIndex) => {
      const entity = options.getEntity(item);
      if (!entity) return;

      const key = controller.items.keyOf(item);
      const row: SoupRow = {
        identityKey: key,
        id: key,
        index: result.length,
        original: entity,
        group: undefined,
        getIsGrouped: () => false,
        getIsLoadMore: () => false,
        isFocused: () => controller.focus.key() === key,
        isSelected: () => controller.selection.isSelected(key),
      };
      result.push({ row, controllerIndex, entity });
    });

    return result;
  };

  const focusedRow = () => {
    const key = controller.focus.key();
    if (key === undefined) return undefined;

    return rows().find(({ row }) => row.id === key);
  };

  const getRow = (id: string) => {
    const allRows = rows();
    return (
      allRows.find(({ row }) => row.id === id) ??
      allRows.find(({ entity }) => entity.id === id)
    );
  };

  const setFocus = (id: string | undefined) => {
    if (id === undefined) {
      controller.focus.clear({ reason: 'programmatic' });
      fireAndForget(options.onFocus?.(undefined), 'next-soup');
      return;
    }

    const target = getRow(id);
    if (!target) return;

    const focused = controller.focus.set(target.row.id, {
      reason: 'programmatic',
      force: true,
    });
    if (!focused) return;

    fireAndForget(
      options.onFocus?.({
        key: focused.key,
        index: target.controllerIndex,
        entity: target.entity,
      }),
      'next-soup'
    );
  };

  const peekOffset: EntityActionListState['navigate']['peekOffset'] = (
    offset,
    navigationOptions
  ) => {
    if (!Number.isSafeInteger(offset)) {
      throw new RangeError('List navigation offset must be a finite integer');
    }

    const allRows = rows();
    if (allRows.length === 0) return undefined;

    const shouldSkip = (row: SoupRow) =>
      navigationOptions?.skip?.(row) ?? false;
    const currentIndex = focusedRow()?.row.index ?? -1;

    if (offset === 0) {
      const current = allRows[currentIndex];
      return current && !shouldSkip(current.row)
        ? { row: current.row, index: currentIndex }
        : undefined;
    }

    const direction = offset > 0 ? 1 : -1;
    if (currentIndex === -1) {
      let index = direction > 0 ? 0 : allRows.length - 1;
      while (index >= 0 && index < allRows.length) {
        const candidate = allRows[index];
        if (candidate && !shouldSkip(candidate.row)) {
          return { row: candidate.row, index };
        }
        index += direction;
      }
      return undefined;
    }

    let remaining = Math.abs(offset);
    let cursor = currentIndex;
    let lastValid = shouldSkip(allRows[currentIndex]?.row) ? -1 : currentIndex;
    let iterations = 0;
    const iterationLimit = allRows.length * remaining;
    const shouldWrap = navigationOptions?.wrapNavigation ?? false;

    while (remaining > 0 && iterations < iterationLimit) {
      iterations += 1;
      cursor += direction;

      if (cursor < 0 || cursor >= allRows.length) {
        if (!shouldWrap) break;
        cursor = (cursor + allRows.length) % allRows.length;
      }

      const candidate = allRows[cursor];
      if (!candidate || shouldSkip(candidate.row)) continue;

      lastValid = cursor;
      remaining -= 1;
    }

    const result = allRows[lastValid];
    return result ? { row: result.row, index: lastValid } : undefined;
  };

  const collapseCallback = () => {
    const collapse = options.collapse;
    return collapse ? (entityId: string) => collapse.run(entityId) : undefined;
  };

  return {
    focus: {
      id: () => focusedRow()?.row.id,
      index: () => focusedRow()?.row.index ?? -1,
      set: setFocus,
    },
    navigate: {
      peekOffset,
    },
    items: {
      count: () => rows().length,
      get: (id) => getRow(id)?.row,
      at: (index) => rows()[index]?.row,
    },
    selection: {
      clear: controller.selection.clear,
    },
    collapseEntity: {
      callback: collapseCallback,
      shouldCollapse: () => options.collapse?.enabled() ?? false,
    },
    expandEntity: { callback: () => options.expand },
    positions: options.positions,
    openEntity: options.openEntity,
    restoreFocus: options.restoreFocus,
    restoreRowFocus: options.restoreRowFocus,
    onEmailTrash: options.onEmailTrash,
    focusScope: options.focusScope,
  };
}

/**
 * List state for a surface that shows a single entity rather than a list of
 * them, such as a detail header's action menu. Actions that would advance or
 * clear a list find only this entity, so they leave the surface as it is.
 */
export function toSingleEntityActionListState(
  entity: () => EntityData | undefined
): EntityActionListState {
  const controller = createListController({
    items: () => {
      const only = entity();
      return only ? [only] : [];
    },
    getKey: (item) => item.id,
    isSelectable: () => false,
  });

  return toEntityActionListState({ controller, getEntity: (item) => item });
}
