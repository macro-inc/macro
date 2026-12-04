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
