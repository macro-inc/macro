import {
  type SearchOperatorBinding,
  searchBindingsIn,
} from '@app/features/next-soup/core/search-operators';
import { createControlledOpenSignal } from '@core/util/createControlledOpenSignal';
import { Telemetry } from '@macro-inc/observability';
import { type Accessor, batch, createSignal } from 'solid-js';
import { shouldUseUniversalInputForSearch } from '../core/universal-input-mode';
import type { EntitySearchCategory } from '../queries/entity-search';

export type MobileSearchSnapshot = {
  query: string;
  category?: EntitySearchCategory;
  mode: 'name' | 'full-text';
  universalInputActive?: boolean;
  /** What the opener's tokens in `query` stand for, by id. */
  bindings?: SearchOperatorBinding[];
};

export interface MobileSearchSession {
  /** A promoted input stays in composer mode until cleared; UI checks the rollout flag. */
  universalInputActive: Accessor<boolean>;
  /**
   * What the category pills limit the search to, without typed search; with
   * it, `type:` in the query does.
   */
  category: Accessor<EntitySearchCategory>;
  setCategory: (category: EntitySearchCategory) => void;
  mode: Accessor<'name' | 'full-text'>;
  /** `category` is the one the results show: the pills' or the query's `type:`. */
  searchFullText: (category: EntitySearchCategory) => void;

  /** query (the dock input's live value) */
  query: Accessor<string>;
  setQuery: (value: string) => void;
  /** The opener's bindings its tokens still hold; an edited token lets go. */
  bindings: Accessor<SearchOperatorBinding[]>;
  snapshot: () => MobileSearchSnapshot;
}

/** Query state belongs to a Search history entry, including while it is covered. */
export function createMobileSearchSession(
  initial?: MobileSearchSnapshot
): MobileSearchSession {
  const [query, writeQuery] = createSignal(initial?.query ?? '');
  const [bindings, setBindings] = createSignal(
    searchBindingsIn(initial?.query ?? '', initial?.bindings ?? [])
  );
  // A session that starts unpromoted, such as one an opener searches, stays a
  // search until the person edits it.
  const [universalInputActive, setUniversalInputActive] = createSignal(
    initial?.universalInputActive !== false &&
      shouldUseUniversalInputForSearch(
        initial?.query ?? '',
        initial?.universalInputActive,
        bindings()
      )
  );
  const [category, writeCategory] = createSignal<EntitySearchCategory>(
    initial?.category ?? 'all'
  );
  const [mode, setMode] = createSignal<'name' | 'full-text'>(
    initial?.mode ?? 'name'
  );
  const setQuery = (value: string) =>
    batch(() => {
      writeQuery(value);
      setBindings((kept) => {
        const next = searchBindingsIn(value, kept);
        return next.length === kept.length ? kept : next;
      });
      setUniversalInputActive((active) =>
        shouldUseUniversalInputForSearch(value, active, bindings())
      );
      if (!value.trim()) setMode('name');
    });
  const setCategory = (value: EntitySearchCategory) =>
    batch(() => {
      writeCategory(value);
      if (value === 'projects') setMode('name');
    });
  const searchFullText = (shown: EntitySearchCategory) => {
    // Projects have names only.
    if (!query().trim() || shown === 'projects') return;
    const span = Telemetry.span('mobile.search.full_text');
    try {
      span.setAttr('search.category', shown);
      span.setAttr('search.query_length', query().trim().length);
      setMode('full-text');
    } finally {
      span.end();
    }
  };

  return {
    universalInputActive,
    query,
    setQuery,
    bindings,
    category,
    setCategory,
    mode,
    searchFullText,
    snapshot: () => ({
      query: query(),
      category: category(),
      mode: mode(),
      universalInputActive: universalInputActive(),
      bindings: bindings(),
    }),
  };
}

export function createMobileSearchState() {
  const [isOpen, setIsOpen] = createControlledOpenSignal(false, {
    id: 'command',
  });
  const [session, setSession] = createSignal(createMobileSearchSession());
  return {
    isOpen,
    session,
    open: () => {
      if (isOpen()) return;
      batch(() => {
        setSession(createMobileSearchSession());
        setIsOpen(true);
      });
    },
    close: () => {
      batch(() => {
        setIsOpen(false, false);
        setSession(createMobileSearchSession());
      });
    },
    resume: (value: MobileSearchSession) => {
      batch(() => {
        setSession(value);
        setIsOpen(true);
      });
    },
    suspend: (value: MobileSearchSession) => {
      if (session() === value) setIsOpen(false, false);
    },
    query: () => session().query(),
    setQuery: (value: string) => session().setQuery(value),
    mode: () => session().mode(),
    searchFullText: (category: EntitySearchCategory) =>
      session().searchFullText(category),
  };
}

/**
 * App chrome controls the foreground Search entry. Opening from the dock
 * creates a session before mounting/focusing its input in the tap handler.
 */
export const SearchState = createMobileSearchState();
