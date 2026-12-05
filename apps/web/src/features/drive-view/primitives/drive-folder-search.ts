import { createFreshSearch, NAME_MATCH_RANKING } from '@core/util/freshSort';
import { type Accessor, createSignal } from 'solid-js';
import { type FlatFolderResult, flatFolderList } from '../core/folder-tree';
import type { DriveFolder } from '../core/types';

/** A sidebar's folder filter: closed, or open with what has been typed. */
type FolderSearchState = { kind: 'closed' } | { kind: 'open'; query: string };

const CLOSED: FolderSearchState = { kind: 'closed' };

export type DriveFolderSearch = {
  isOpen: Accessor<boolean>;
  /** The typed filter; always empty while the field is closed. */
  query: Accessor<string>;
  /** Opens an empty field, or closes it and drops its filter. */
  toggle: () => void;
  /** Opens the field; an open one keeps what has been typed. */
  open: () => void;
  /** Closes the field and drops its filter. */
  close: () => void;
  setQuery: (query: string) => void;
};

/**
 * The folder filter field in the desktop and touch Drive sidebars. A closed
 * field filters nothing, so a hidden field can never leave the tree filtered.
 */
export function createDriveFolderSearch(): DriveFolderSearch {
  const [state, setState] = createSignal<FolderSearchState>(CLOSED);

  return {
    isOpen: () => state().kind === 'open',
    query: () => {
      const current = state();
      return current.kind === 'open' ? current.query : '';
    },
    toggle: () =>
      setState((current) =>
        current.kind === 'open' ? CLOSED : { kind: 'open', query: '' }
      ),
    open: () =>
      setState((current) =>
        current.kind === 'open' ? current : { kind: 'open', query: '' }
      ),
    close: () => setState(CLOSED),
    setQuery: (query) =>
      setState((current) =>
        current.kind === 'open' ? { kind: 'open', query } : current
      ),
  };
}

/**
 * Every folder as one flat list: by name without a query, and best name match
 * first with one. `boost` orders rows within a name-match group; it never
 * lifts a row past a better name match.
 */
export function searchFoldersFlat<T extends DriveFolder>(
  folders: readonly T[],
  query: string,
  options: { boost?: (folder: T) => number } = {}
): FlatFolderResult<T>[] {
  const rows = flatFolderList(folders);
  const term = query.trim();
  if (!term) return rows;
  const boost = options.boost;
  return createFreshSearch<FlatFolderResult<T>>({
    config: {
      ...NAME_MATCH_RANKING,
      timeWeight: 0,
      boostFn: boost ? (row) => boost(row.folder) : undefined,
    },
    getName: (row) => row.folder.name,
    getTimestamp: () => ({}),
  })(rows, term)
    .toSorted(
      (a, b) =>
        b.nameMatchRank - a.nameMatchRank || b.combinedScore - a.combinedScore
    )
    .map(({ item }) => item);
}
