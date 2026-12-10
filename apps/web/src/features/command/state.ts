import { COMMAND_MENU_CATEGORY_SCOPE } from '@app/constants/hotkeys';
import type { CommandWithInfo } from '@core/hotkey/getCommands';
import { activeScope } from '@core/hotkey/state';
import { activateClosestDOMScope } from '@core/hotkey/utils';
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
  /** Whether the composer is sending, when `dismiss` keeps nothing. */
  setComposerSending: (sending: boolean) => void;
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
  const [isOpen, setOpenState] = createControlledOpenSignal(false, {
    id: 'command',
  });
  // Decides what an opening shows before the menu mounts and reads it.
  const setIsOpen = ((
    next: boolean | ((prev: boolean) => boolean),
    returnFocus?: boolean
  ) => {
    const wasOpen = untrack(isOpen);
    const opens = typeof next === 'function' ? next(wasOpen) : next;
    if (opens && !wasOpen) untrack(beginOpening);
    return setOpenState(opens, returnFocus);
  }) as typeof setOpenState;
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
  let kept: KeptCommandDraft | undefined;
  let composerDraft: Draft | undefined;
  let composerSending = false;
  // Whether this opening shows `kept`, decided once as it opens.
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
    if (restored) kept = undefined;
    setIsOpen(false, options?.returnFocus ?? true);
  }

  function dismiss() {
    const text = query();
    if (composerSending) {
      // A draft on its way is no longer one to bring back.
      if (restored) kept = undefined;
    } else if (text.trim() && !isInCommandScope() && !isEntityActionMode()) {
      kept = {
        query: text,
        composer: composerDraft && {
          ...composerDraft,
          submissionId: undefined,
        },
      };
    } else if (restored) {
      // The kept draft was emptied by hand. An opening for actions or a
      // command that never showed it leaves it for the next one.
      kept = undefined;
    }
    setIsOpen(false, true);
  }

  // An opening of its own (All, no command scope or entity actions) shows
  // the kept draft; one for something else starts empty and leaves it.
  function beginOpening() {
    if (activeScope() === COMMAND_MENU_CATEGORY_SCOPE) {
      activateClosestDOMScope();
    }
    restored =
      kept !== undefined &&
      !isInCommandScope() &&
      !isEntityActionMode() &&
      categoryFilter() === 'all';
    setQuery(restored && kept ? kept.query : '');
  }

  // Only while its text is the one kept: a menu that mounts again in the
  // same opening (back from the composer) shows what is typed now.
  function restoringDraft() {
    if (!restored || !kept || query() !== kept.query) return undefined;
    return kept;
  }

  function setComposerDraft(draft: Draft | undefined) {
    composerDraft = draft;
  }

  function setComposerSending(sending: boolean) {
    composerSending = sending;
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
    setIsOpen(true);
  }

  function onMenuClose() {
    setHint(undefined);
    // Opening clears the query too late for a menu that mounts reading it, and
    // the previous search's results would briefly reappear.
    clearQuery();
    composerDraft = undefined;
    composerSending = false;
    restored = false;
    // Each opening starts on All, as Raycast, Linear and Slack do; a category
    // shortcut sets its category after this, just before it opens the menu.
    resetCategoryFilter();
    clearCommandScopeCommands();
    clearEntityActionEntities();
  }

  // The query was set as the menu opened (`beginOpening`); this runs again
  // whenever the menu's open effect does, so it must not touch it.
  function onMenuOpen() {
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
    setComposerSending,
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
