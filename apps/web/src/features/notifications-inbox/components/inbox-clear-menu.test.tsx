/** @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { InboxCategory } from '../core/inbox-filters';
import { InboxClearMenu } from './inbox-clear-menu';

afterEach(cleanup);

const open = (filteredKinds: InboxCategory[], unreadOnly = false) => {
  const onClear = vi.fn();
  render(() => (
    <InboxClearMenu
      unreadOnly={unreadOnly}
      filteredKinds={filteredKinds}
      onClear={onClear}
    />
  ));
  const trigger = screen.getByRole('button', { name: 'Clear notifications' });
  fireEvent.keyDown(trigger, { key: 'Enter' });
  return { onClear };
};

const items = () =>
  screen.getAllByRole('menuitem').map((item) => item.textContent);
const groups = () =>
  screen
    .getAllByRole('group')
    .map(
      (group) =>
        document.getElementById(group.getAttribute('aria-labelledby') ?? '')
          ?.textContent ?? ''
    );

describe('InboxClearMenu', () => {
  it('keeps its plain choices and every kind with no filter on', () => {
    open([]);

    expect(groups()).toEqual(['', 'Clear by kind']);
    expect(items()).toEqual([
      'Clear today',
      'Clear all',
      'Mentions',
      'Replies',
      'Messages',
      'Comments',
      'Email',
      'Tasks',
      'Pull requests',
      'Calendar',
      'Access requests',
      'Agents',
      'Team',
    ]);
  });

  it('names the one filtered kind and leaves out Clear by kind', () => {
    const { onClear } = open(['mentions']);

    expect(groups()).toEqual(['Filtered to Mentions']);
    expect(items()).toEqual(['Clear today’s filtered', 'Clear all filtered']);

    const clearAll = screen.getByRole('menuitem', {
      name: 'Clear all filtered',
    });
    clearAll.focus();
    fireEvent.keyDown(clearAll, { key: 'Enter' });
    expect(onClear).toHaveBeenCalledWith({ kind: 'all' });
  });

  it('names several filtered kinds in menu order and offers each', () => {
    open(['email', 'mentions'], true);

    expect(groups()).toEqual([
      'Filtered to Mentions and Email',
      'Clear unread by kind',
    ]);
    expect(items()).toEqual([
      'Clear today’s filtered unread',
      'Clear all filtered unread',
      'Mentions',
      'Email',
    ]);
  });

  it('counts the kinds past the first two once more than three are filtered', () => {
    open(['mentions', 'replies', 'messages', 'email', 'tasks', 'agents']);

    expect(groups()[0]).toBe('Filtered to Mentions, Replies, and 4 more');
  });
});
