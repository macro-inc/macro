import {
  COMMAND_MENU_CATEGORY_LEADER_KEY,
  COMMAND_MENU_CATEGORY_SCOPE,
} from '@app/constants/hotkeys';
import {
  getActiveCommandsFromScope,
  getShortcutSheet,
} from '@core/hotkey/getCommands';
import {
  activeScope,
  hotkeyScopeTree,
  setActiveScope,
} from '@core/hotkey/state';
import { getCommandsForHotkey } from '@core/hotkey/utils';
import type { EntityData } from '@entity';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { registerCommandMenuCategoryHotkeys } from './category-hotkeys';
import { CommandState } from './state';

describe('command menu hint', () => {
  it('lasts until the menu closes', () => {
    const run = vi.fn();
    CommandState.setHint({
      message: 'Did you mean to open the design palette?',
      shortcut: '⌘P',
      matches: (e) => e.metaKey && e.code === 'KeyP',
      run,
    });
    CommandState.onMenuOpen();
    expect(CommandState.hint()?.shortcut).toBe('⌘P');
    CommandState.onMenuClose();
    expect(CommandState.hint()).toBeUndefined();
    expect(run).not.toHaveBeenCalled();
  });
});

describe('command menu query', () => {
  it('does not carry a closed search into the next opening', () => {
    CommandState.onMenuOpen();
    CommandState.setQuery('kappelhoff');
    CommandState.onMenuClose();
    expect(CommandState.query()).toBe('');
  });
});

/** One opening of the menu, as `CommandMenu` runs its hooks around it. */
function opening(setUp?: () => void) {
  setUp?.();
  CommandState.open();
  CommandState.onMenuOpen();
}

function dismissing() {
  CommandState.dismiss();
  CommandState.onMenuClose();
}

/** A row acted on: its handler closes the menu, then empties the query. */
function acting() {
  CommandState.close();
  CommandState.onMenuClose();
  CommandState.setQuery('');
}

describe('command menu kept draft', () => {
  afterEach(() => {
    // An opening that shows a kept draft and is emptied forgets it.
    opening();
    CommandState.setQuery('');
    dismissing();
  });

  it('brings a dismissed search back, then drops it once acted on', () => {
    opening();
    CommandState.setQuery('launch plan');
    dismissing();

    opening();
    expect(CommandState.query()).toBe('launch plan');
    expect(CommandState.restoringDraft()?.query).toBe('launch plan');

    acting();
    opening();
    expect(CommandState.query()).toBe('');
  });

  it('keeps a dismissed search through openings for something else that act on a row', () => {
    opening();
    CommandState.setQuery('launch plan');
    dismissing();

    opening(() => CommandState.setCategoryFilter('people'));
    expect(CommandState.query()).toBe('');
    expect(CommandState.restoringDraft()).toBeUndefined();
    acting();

    CommandState.openForEntityAction([
      { type: 'email', id: 'thread-1', name: 'Budget' } as EntityData,
    ]);
    CommandState.onMenuOpen();
    expect(CommandState.query()).toBe('');
    acting();

    opening();
    expect(CommandState.query()).toBe('launch plan');
  });

  it('drops a kept search changed and acted on while the menu reran its opening', () => {
    opening();
    CommandState.setQuery('Scope');
    dismissing();
    opening();
    CommandState.setQuery('Atlas');
    // The menu's open effect runs again when the split behind it changes.
    CommandState.onMenuOpen();
    expect(CommandState.query()).toBe('Atlas');
    acting();

    opening();
    expect(CommandState.query()).toBe('');
  });

  it('forgets a kept search emptied by hand', () => {
    opening();
    CommandState.setQuery('launch plan');
    dismissing();
    opening();
    CommandState.setQuery('');
    dismissing();

    opening();
    expect(CommandState.query()).toBe('');
  });

  it('keeps nothing closed while the composer sends it', () => {
    opening();
    CommandState.setQuery('email Bob the budget');
    CommandState.setComposerSending(true);
    dismissing();

    opening();
    expect(CommandState.query()).toBe('');
  });

  it('keeps what a toggle closed, as Escape does', () => {
    opening();
    CommandState.setQuery('launch plan');
    CommandState.toggle();
    CommandState.onMenuClose();

    opening();
    expect(CommandState.query()).toBe('launch plan');
  });
});

describe('command menu category', () => {
  it('opens on All again after another category was chosen', () => {
    CommandState.onMenuOpen();
    CommandState.setCategoryFilter('commands');
    CommandState.onMenuClose();
    CommandState.onMenuOpen();
    expect(CommandState.categoryFilter()).toBe('all');
  });

  it('keeps a category a shortcut chose just before opening', () => {
    CommandState.onMenuClose();
    CommandState.setCategoryFilter('people');
    CommandState.onMenuOpen();
    expect(CommandState.categoryFilter()).toBe('people');
  });

  it('keeps category tab shortcuts out of Cmd+K while keeping them runnable and on the shortcut sheet', () => {
    const dispose = createRoot((cleanup) => {
      registerCommandMenuCategoryHotkeys();
      return cleanup;
    });

    try {
      const capturedCommands = getActiveCommandsFromScope('global', {
        sortByScopeLevel: false,
        hideShadowedCommands: false,
        hideCommandsWithoutHotkeys: false,
        ignoreInputFocused: true,
      });
      const surfacedNested = capturedCommands.flatMap((command) =>
        command.surfaceNestedCommands && command.activateCommandScopeId
          ? getActiveCommandsFromScope(command.activateCommandScopeId, {
              sortByScopeLevel: false,
              hideShadowedCommands: false,
              hideCommandsWithoutHotkeys: false,
              limitToCurrentScope: true,
              ignoreInputFocused: true,
            })
          : []
      );
      const listedDescriptions = [...capturedCommands, ...surfacedNested].map(
        (command) =>
          typeof command.description === 'function'
            ? command.description()
            : command.description
      );

      expect(listedDescriptions).not.toContain('Open category');
      expect(listedDescriptions).not.toContain('Open Tasks');
      expect(listedDescriptions).not.toContain('Open Agents');
      expect(listedDescriptions).not.toContain('Open All');
      expect(listedDescriptions).not.toContain('Open Command');
      expect(listedDescriptions).not.toContain('Open Files');
      expect(listedDescriptions).not.toContain('Open Channels');
      expect(listedDescriptions).not.toContain('Open People');

      const sheet = getShortcutSheet('global');
      expect(sheet.app).toContainEqual({
        description: 'Open Tasks',
        bindings: [['o', 't']],
      });
      expect(sheet.app).toContainEqual({
        description: 'Open Agents',
        bindings: [['o', 'a']],
      });
      expect(sheet.app).toContainEqual({
        description: 'Open Files',
        bindings: [['o', 'f']],
      });
      expect(sheet.app).toContainEqual({
        description: 'Open All',
        bindings: [['o', 'l']],
      });
      expect(sheet.app.map((entry) => entry.description)).not.toContain(
        'Open category'
      );

      const globalScope = hotkeyScopeTree.get('global');
      const categoryScope = hotkeyScopeTree.get(COMMAND_MENU_CATEGORY_SCOPE);
      if (!globalScope || !categoryScope) {
        throw new Error('Expected global and category scopes to be registered');
      }

      const leaders = getCommandsForHotkey(
        globalScope,
        COMMAND_MENU_CATEGORY_LEADER_KEY
      );
      expect(
        leaders.some(
          (command) =>
            command.activateCommandScopeId === COMMAND_MENU_CATEGORY_SCOPE
        )
      ).toBe(true);

      const openTasks = getCommandsForHotkey(categoryScope, 't')[0];
      expect(openTasks).toBeDefined();
      CommandState.close();
      CommandState.onMenuClose();
      openTasks?.keyDownHandler?.();
      expect(CommandState.isOpen()).toBe(true);
      expect(CommandState.categoryFilter()).toBe('tasks');

      // Opening Cmd+K while the `o` leader scope is active exits it first so
      // category commands never leak into the menu from any Cmd+K handler.
      CommandState.close();
      CommandState.onMenuClose();
      setActiveScope(COMMAND_MENU_CATEGORY_SCOPE);
      CommandState.toggle();
      expect(activeScope()).not.toBe(COMMAND_MENU_CATEGORY_SCOPE);
    } finally {
      CommandState.close();
      CommandState.onMenuClose();
      setActiveScope('global');
      dispose();
    }
  });
});

describe('command menu focus', () => {
  function focusButton(name: string) {
    const button = document.createElement('button');
    button.textContent = name;
    document.body.append(button);
    button.focus();
    return button;
  }
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    document.body.replaceChildren();
  });

  it('returns focus to where it was before the menu opened', async () => {
    const before = focusButton('before');
    CommandState.open();
    focusButton('destination');
    CommandState.close();
    await vi.runAllTimersAsync();
    expect(document.activeElement).toBe(before);
  });

  it('leaves focus where a result put it when asked to', async () => {
    focusButton('before');
    CommandState.open();
    const destination = focusButton('destination');
    CommandState.close({ returnFocus: false });
    await vi.runAllTimersAsync();
    expect(document.activeElement).toBe(destination);
  });
});
