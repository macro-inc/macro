import type { CommandWithInfo } from '@core/hotkey/getCommands';
import { createControlledOpenSignal } from '@core/util/createControlledOpenSignal';
import type { EntityData } from '@entity';
import { type Accessor, createSignal, type Setter, untrack } from 'solid-js';
import type { Draft } from '../universal-input/core/input';
import type { CategoryFilter } from './types';

/**
 * A suggestion shown above the results for the place the menu was opened
 * from, e.g. a design's own actions menu. Cleared when the menu closes.
 */
export interface CommandMenuHint {
  message: string;
  /** The key that runs it, as shown (`⌘P`). */
  shortcut: string;
  /** Whether a key press in the menu is that key. */
  matches: (e: KeyboardEvent) => boolean;
  run: () => void;
}

/**
 * What the menu held when it was dismissed (Escape, a click outside), given
 * back with its text selected the next time it opens on its own.
 */
export interface KeptCommandDraft {
  query: string;
  /** The composer's draft, when the menu was showing the composer. */
  composer?: Draft;
}

interface ICommandState {
  /** visibility */
  isOpen: Accessor<boolean>;
  setIsOpen: Setter<boolean>;
  toggle: () => void;
  open: () => void;
  /**
   * Closes after acting on what was typed, which the next opening drops.
   * `returnFocus: false` leaves focus where the selected result put it.
   */
  close: (options?: { returnFocus?: boolean }) => void;
  /** Closes without acting, keeping what was typed for the next opening. */
  dismiss: () => void;
  /** The kept draft this opening shows, if it shows one. */
  restoringDraft: () => KeptCommandDraft | undefined;
  /** The composer's current draft, for `dismiss` to keep. */
  setComposerDraft: (draft: Draft | undefined) => void;
  /** Let a selected destination claim focus when the menu closes. */
  focusDestinationOnClose: Accessor<boolean>;
  setFocusDestinationOnClose: Setter<boolean>;

  /** query */
  query: Accessor<string>;
  setQuery: Setter<string>;
  clearQuery: () => void;

  /** selected index */
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  resetSelectedIndex: () => void;

  /** category filter */
  categoryFilter: Accessor<CategoryFilter>;
  setCategoryFilter: Setter<CategoryFilter>;
  resetCategoryFilter: () => void;

  /** command scope (for multi-stage commands) */
  commandScopeCommands: Accessor<CommandWithInfo[]>;
  setCommandScopeCommands: Setter<CommandWithInfo[]>;
  clearCommandScopeCommands: () => void;
  isInCommandScope: Accessor<boolean>;

  /** input placeholder while a command scope is active */
  commandScopePlaceholder: Accessor<string | undefined>;
  registerCommandScopePlaceholder: (
    scopeId: string,
    placeholder: () => string
  ) => () => void;
  activateCommandScopePlaceholder: (scopeId: string) => void;

  /** entity action mode (for selection modification commands) */
  entityActionEntities: Accessor<EntityData[]>;
  setEntityActionEntities: Setter<EntityData[]>;
  clearEntityActionEntities: () => void;
  isEntityActionMode: Accessor<boolean>;
  openForEntityAction: (entities: EntityData[]) => void;

  /** a suggestion for where the menu was opened */
  hint: Accessor<CommandMenuHint | undefined>;
  setHint: Setter<CommandMenuHint | undefined>;

  /** lifecycle */
  onMenuClose: () => void;
  onMenuOpen: () => void;
}

function createCommandState(): ICommandState {
  const [isOpen, setIsOpen] = createControlledOpenSignal(false, {
    id: 'command',
  });
  const [query, setQuery] = createSignal('');
  const [focusDestinationOnClose, setFocusDestinationOnClose] =
    createSignal(false);
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const [categoryFilter, setCategoryFilter] =
    createSignal<CategoryFilter>('all');
  const [commandScopeCommands, setCommandScopeCommands] = createSignal<
    CommandWithInfo[]
  >([]);
  const [entityActionEntities, setEntityActionEntities] = createSignal<
    EntityData[]
  >([]);

  /**
   * Optional input placeholders for command scopes, keyed by scope id. Stored
   * as accessors so a translated placeholder follows the interface language.
   */
  const commandScopePlaceholders = new Map<string, () => string>();
  const [activePlaceholder, setActivePlaceholder] =
    createSignal<() => string>();
  const commandScopePlaceholder = () => activePlaceholder()?.();
  const setCommandScopePlaceholder = (
    placeholder: (() => string) | undefined
  ) => setActivePlaceholder(() => placeholder);

  const [hint, setHint] = createSignal<CommandMenuHint>();
  const [kept, setKept] = createSignal<KeptCommandDraft>();
  let composerDraft: Draft | undefined;
  let restored = false;

  function registerCommandScopePlaceholder(
    scopeId: string,
    placeholder: () => string
  ) {
    commandScopePlaceholders.set(scopeId, placeholder);
    return () => {
      commandScopePlaceholders.delete(scopeId);
    };
  }

  function activateCommandScopePlaceholder(scopeId: string) {
    setCommandScopePlaceholder(commandScopePlaceholders.get(scopeId));
  }

  function toggle() {
    if (isOpen()) dismiss();
    else setIsOpen(true);
  }

  function open() {
    setIsOpen(true);
  }

  function close(options?: { returnFocus?: boolean }) {
    // Acting on a kept draft uses it up; an opening for something else
    // leaves it for the next one.
    if (restored) setKept(undefined);
    setIsOpen(false, options?.returnFocus ?? true);
  }

  function dismiss() {
    const text = query();
    if (text.trim() && !isInCommandScope() && !isEntityActionMode()) {
      setKept({
        query: text,
        composer: composerDraft && {
          ...composerDraft,
          submissionId: undefined,
        },
      });
    } else if (restored) {
      // The kept draft was emptied by hand. An opening for actions or a
      // command that never showed it leaves it for the next one.
      setKept(undefined);
    }
    setIsOpen(false, true);
  }

  // The menu mounts before `onMenuOpen` runs, reading the query the close
  // left, so an opening of its own (All, no command scope or entity actions)
  // shows the kept draft from its first frame.
  function restoringDraft() {
    const draft = kept();
    if (!draft || query() !== draft.query) return undefined;
    if (isInCommandScope() || isEntityActionMode()) return undefined;
    if (categoryFilter() !== 'all') return undefined;
    return draft;
  }

  function setComposerDraft(draft: Draft | undefined) {
    composerDraft = draft;
  }

  function clearQuery() {
    setQuery('');
  }

  function resetSelectedIndex() {
    setSelectedIndex(0);
  }

  function resetCategoryFilter() {
    setCategoryFilter('all');
  }

  function clearCommandScopeCommands() {
    setCommandScopeCommands([]);
    setCommandScopePlaceholder(undefined);
  }

  function isInCommandScope() {
    return commandScopeCommands().length > 0;
  }

  function clearEntityActionEntities() {
    setEntityActionEntities([]);
  }

  function isEntityActionMode() {
    return entityActionEntities().length > 0;
  }

  function openForEntityAction(entities: EntityData[]) {
    setEntityActionEntities(entities);
    clearQuery();
    setIsOpen(true);
  }

  function onMenuClose() {
    setHint(undefined);
    // Opening clears the query too late for a menu that mounts reading it, and
    // the previous search's results would briefly reappear. A dismissed
    // draft stays in it instead, for the next opening to show.
    setQuery(untrack(kept)?.query ?? '');
    composerDraft = undefined;
    restored = false;
    // Each opening starts on All, as Raycast, Linear and Slack do; a category
    // shortcut sets its category after this, just before it opens the menu.
    resetCategoryFilter();
    clearCommandScopeCommands();
    clearEntityActionEntities();
  }

  function onMenuOpen() {
    // Runs in the menu's open effect, which must not follow the query.
    restored = untrack(restoringDraft) !== undefined;
    if (!restored) clearQuery();
    resetSelectedIndex();
  }

  return {
    isOpen,
    setIsOpen,
    toggle,
    open,
    close,
    dismiss,
    restoringDraft,
    setComposerDraft,
    focusDestinationOnClose,
    setFocusDestinationOnClose,

    query,
    setQuery,
    clearQuery,

    selectedIndex,
    setSelectedIndex,
    resetSelectedIndex,

    categoryFilter,
    setCategoryFilter,
    resetCategoryFilter,

    commandScopeCommands,
    setCommandScopeCommands,
    clearCommandScopeCommands,
    isInCommandScope,

    commandScopePlaceholder,
    registerCommandScopePlaceholder,
    activateCommandScopePlaceholder,

    entityActionEntities,
    setEntityActionEntities,
    clearEntityActionEntities,
    isEntityActionMode,
    openForEntityAction,

    hint,
    setHint,

    onMenuClose,
    onMenuOpen,
  };
}

/** Global command menu state singleton */
export const CommandState = createCommandState();
