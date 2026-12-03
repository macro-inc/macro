import type { EntityData } from '@entity';
import { createLazyMemo } from '@solid-primitives/memo';
import { type Accessor, createSignal, untrack } from 'solid-js';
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
 * one last focused while it is shown, else the first. Its reads are lazy, so
 * `rows` may read state the view derives from this one (collapsed groups).
 */
export function createDriveBrowseState(options: {
  scope: Accessor<unknown>;
  rows: Accessor<readonly BrowseRow[]>;
}) {
  const [stored, setStored] = createSignal<{
    scope: unknown;
    state: ScopedBrowseState;
  }>();
  const [lastFocusedId, setLastFocusedId] = createSignal<string>();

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

  const focusedId = createLazyMemo(() => {
    const rows = options.rows();
    const id = lastFocusedId();
    if (id !== undefined && rows.some((row) => row.id === id)) return id;
    return rows[0]?.id;
  });

  const selectedEntities = createLazyMemo(() => {
    const ids = scoped().selectedIds;
    if (ids.length === 0) return [];
    return options
      .rows()
      .filter((row) => ids.includes(row.id))
      .map((row) => row.entity);
  });

  return {
    focusedId,
    focus: (id: string) => setLastFocusedId(id),
    keyboardNav: () => scoped().keyboardNav,
    setKeyboardNav: (keyboardNav: boolean) => {
      if (untrack(scoped).keyboardNav !== keyboardNav)
        update(() => ({ keyboardNav }));
    },

    selectedIds: () => scoped().selectedIds,
    isSelected: (id: string) => scoped().selectedIds.includes(id),
    hasSelection: () => scoped().selectedIds.length > 0,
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

    isExpanded: (id: string) => scoped().expandedFolderIds.includes(id),
    expandedFolderIds: () => scoped().expandedFolderIds,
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
