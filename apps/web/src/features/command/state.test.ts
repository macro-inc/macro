import type { EntityData } from '@entity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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
