import {
  createSearchParams,
  useOwnsSearchNamespace,
} from '@app/lib/split-router';
import { createSignal } from 'solid-js';
import { changesSearch } from './changes-search';
import type { PaneViewState } from './context/changes-context';
import type { DiffStyle, PaneLayout } from './core/layout';

/** View state that lives only as long as the host, starting closed. */
export function createLocalPaneViewState(): PaneViewState {
  const [layout, setLayout] = createSignal<PaneLayout>('closed');
  const [diffStyle, setDiffStyle] = createSignal<DiffStyle>('unified');
  return { layout, setLayout, diffStyle, setDiffStyle };
}

/**
 * View state in the split's URL when its route owns `changesSearch`, so a
 * copied URL, a reload, and Back/Forward restore the pane; local elsewhere,
 * opening/closing pushes by default; a host can replace for in-page tabs.
 * Switching the diff style always replaces the current entry.
 */
export function createPaneViewState(
  layoutHistory: 'push' | 'replace' = 'push'
): PaneViewState {
  if (!useOwnsSearchNamespace(changesSearch.namespace)()) {
    return createLocalPaneViewState();
  }
  const [search, setSearch] = createSearchParams(changesSearch);
  return {
    layout: () => search.pane,
    setLayout: (pane) => setSearch({ pane }, { history: layoutHistory }),
    diffStyle: () => search.style,
    setDiffStyle: (style) => setSearch({ style }, { history: 'replace' }),
  };
}
