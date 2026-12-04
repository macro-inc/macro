import type { EntityData } from '@entity';
import { createLazyMemo } from '@solid-primitives/memo';
import {
  type Accessor,
  createMemo,
  createSignal,
  getOwner,
  runWithOwner,
  untrack,
} from 'solid-js';
import type { DriveActiveSelection } from '../context/drive-redesign-context';

/** One row of a list or grid, in the order the view shows them. */
type BrowseRow = { id: string; entity: EntityData };

/** What a list or grid keeps for the Drive state it was made in. */
type ScopedBrowseState = {
  selectedIds: readonly string[];
  /** Where a Shift range starts: the row the last plain toggle hit. */
  anchorId: string | undefined;
  expandedFolderIds: readonly string[];
  collapsedGroups: readonly string[];
  /** The focus ring shows only while the keyboard moves the focus. */
  keyboardNav: boolean;
};

const FRESH: ScopedBrowseState = {
  selectedIds: [],
  anchorId: undefined,
  expandedFolderIds: [],
  collapsedGroups: [],
  keyboardNav: false,
};

const toggled = (values: readonly string[], value: string) =>
  values.includes(value)
    ? values.filter((entry) => entry !== value)
    : [...values, value];

export type DriveBrowseState = ReturnType<typeof createDriveBrowseState>;

/**
 * Focus, selection, and expanded rows for the redesigned list and grid.
 * Everything but focus belongs to one `scope` value, compared by identity,
 * and starts over when it changes. Focus always names a row on screen: the
 * one last focused, until it leaves the screen, then the first. Nothing reads
 * `rows` before the first read of a value, so `rows` may read state the view
 * derives from this one (collapsed groups).
 */
export function createDriveBrowseState(options: {
  scope: Accessor<unknown>;
  rows: Accessor<readonly BrowseRow[]>;
}) {
  const [stored, setStored] = createSignal<{
    scope: unknown;
    state: ScopedBrowseState;
  }>();
  // Each focus() is a new request, so focusing the same row again counts.
  const [focusRequest, setFocusRequest] = createSignal<{ id: string }>();

  const scoped = (): ScopedBrowseState => {
    const current = stored();
    return current && current.scope === options.scope() ? current.state : FRESH;
  };

  const update = (
    change: (state: ScopedBrowseState) => Partial<ScopedBrowseState>
  ) => {
    const state = untrack(scoped);
    setStored({
      scope: untrack(options.scope),
      state: { ...state, ...change(state) },
    });
  };

  // Folds focus requests and row changes: a focused row that leaves the
  // screen hands focus to the first row for good, even if it comes back.
  let appliedRequest: { id: string } | undefined;
  const foldFocus = (previous: string | undefined) => {
    const rows = options.rows();
    const request = focusRequest();
    let id = previous;
    if (request !== appliedRequest) {
      appliedRequest = request;
      id = request?.id;
    }
    if (id !== undefined && rows.some((row) => row.id === id)) return id;
    return rows[0]?.id;
  };
  // Made on the first read, under this state's owner, then kept current on
  // every change, read or not, so it sees a row leave even off screen.
  const owner = getOwner();
  let focusMemo: Accessor<string | undefined> | undefined;
  const focusedId = () => {
    focusMemo ??= runWithOwner(owner, () =>
      createMemo<string | undefined>(foldFocus, undefined)
    );
    return focusMemo?.();
  };

  // Lookups for per-row checks, rebuilt only when their stored list changes:
  // these memos pass a list on only when it is another array (a lazy memo
  // notifies its readers on every run).
  const selectedIds = createMemo(() => scoped().selectedIds);
  const expandedIds = createMemo(() => scoped().expandedFolderIds);
  const selectedIdSet = createLazyMemo<ReadonlySet<string>>(
    () => new Set(selectedIds())
  );
  const expandedIdSet = createLazyMemo<ReadonlySet<string>>(
    () => new Set(expandedIds())
  );

  const selectedEntities = createLazyMemo(() => {
    const ids = selectedIdSet();
    if (ids.size === 0) return [];
    return options
      .rows()
      .filter((row) => ids.has(row.id))
      .map((row) => row.entity);
  });

  return {
    focusedId,
    focus: (id: string) => setFocusRequest({ id }),
    keyboardNav: () => scoped().keyboardNav,
    setKeyboardNav: (keyboardNav: boolean) => {
      if (untrack(scoped).keyboardNav !== keyboardNav)
        update(() => ({ keyboardNav }));
    },

    selectedIds,
    selectedIdSet,
    isSelected: (id: string) => selectedIdSet().has(id),
    hasSelection: () => selectedIds().length > 0,
    /** The selected rows on screen, in view order. */
    selectedEntities,
    anchorId: () => scoped().anchorId,
    /** Adds or removes one row, which becomes the Shift range's anchor. */
    toggleSelected: (id: string) =>
      update((state) => ({
        selectedIds: toggled(state.selectedIds, id),
        anchorId: id,
      })),
    /**
     * Adds every row from one to the other, inclusive, keeping the anchor.
     * Returns false, changing nothing, when either row is not on screen.
     */
    selectRange: (fromId: string, toId: string) => {
      const rows = untrack(options.rows);
      const from = rows.findIndex((row) => row.id === fromId);
      const to = rows.findIndex((row) => row.id === toId);
      if (from < 0 || to < 0) return false;
      const [start, end] = from < to ? [from, to] : [to, from];
      const range = rows.slice(start, end + 1).map((row) => row.id);
      update((state) => ({
        selectedIds: [...new Set([...state.selectedIds, ...range])],
      }));
      return true;
    },
    selectAll: () =>
      update(() => ({
        selectedIds: untrack(options.rows).map((row) => row.id),
      })),
    clearSelection: () =>
      update(() => ({ selectedIds: [], anchorId: undefined })),

    isExpanded: (id: string) => expandedIdSet().has(id),
    expandedIdSet,
    toggleExpanded: (id: string) =>
      update((state) => ({
        expandedFolderIds: toggled(state.expandedFolderIds, id),
      })),

    isGroupExpanded: (key: string) => !scoped().collapsedGroups.includes(key),
    toggleGroup: (key: string) =>
      update((state) => ({
        collapsedGroups: toggled(state.collapsedGroups, key),
      })),
  };
}

/**
 * The redesign's one view of the active selection: whichever browser view
 * registered last, read through, never copied.
 */
export function createDriveActiveSelection() {
  const [active, setActive] = createSignal<DriveActiveSelection>();
  return {
    selectedEntities: () => active()?.entities() ?? [],
    clearActiveSelection: () => untrack(active)?.clear(),
    registerSelection: (selection: DriveActiveSelection) => {
      setActive(() => selection);
      return () =>
        setActive((current) => (current === selection ? undefined : current));
    },
  };
}
