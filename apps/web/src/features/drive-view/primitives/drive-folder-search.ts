import { type Accessor, createSignal } from 'solid-js';

/** A sidebar's folder filter: closed, or open with what has been typed. */
type FolderSearchState = { kind: 'closed' } | { kind: 'open'; query: string };

const CLOSED: FolderSearchState = { kind: 'closed' };

export type DriveFolderSearch = {
  isOpen: Accessor<boolean>;
  /** The typed filter; always empty while the field is closed. */
  query: Accessor<string>;
  /** Opens an empty field, or closes it and drops its filter. */
  toggle: () => void;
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
    setQuery: (query) =>
      setState((current) =>
        current.kind === 'open' ? { kind: 'open', query } : current
      ),
  };
}
