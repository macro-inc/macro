import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { AgentConversationEntity } from '../../core/recent-conversations';
import { ArchivedConversations } from './archived-conversations';

const menuLists = vi.hoisted(
  () => [] as { restoreFocus?: (entityId?: string) => unknown }[]
);

vi.mock('@app/features/soup', () => ({
  MaybeSoupEntityActionDrawerManager: (props: { children: unknown }) =>
    props.children,
}));
vi.mock('@app/observability/flow', () => ({ usePending: vi.fn() }));
vi.mock('@app/features/soup/SoupEntityActionsDropdown', () => ({
  SoupEntityActionsDropdown: () => null,
}));
vi.mock(
  '../shared/conversation-context-menu/conversation-context-menu',
  () => ({
    ConversationContextMenu: (props: {
      list: { restoreFocus?: (entityId?: string) => unknown };
      children: unknown;
    }) => {
      menuLists.push(props.list);
      return props.children;
    },
  })
);

afterEach(cleanup);

const renderArchived = (initial: AgentConversationEntity[] = []) => {
  const [conversations, setConversations] = createSignal(initial);
  render(() => (
    <ArchivedConversations
      conversations={conversations()}
      ownerId="me"
      sort="updated"
      loading={false}
      error={false}
      loadingNextPage={false}
      hasNextPage={false}
      onLoadMore={vi.fn()}
      onRetry={vi.fn()}
      modeForConversation={() => 'chat'}
      onOpenConversation={vi.fn()}
      actions={{
        openPullRequest: vi.fn(),
        openBranch: vi.fn(),
        copyBranch: async () => true,
        unarchive: async () => true,
      }}
    />
  ));
  return { setConversations };
};

it('keeps one Archived heading inside the list content padding', () => {
  renderArchived();
  const list = screen.getByRole('region', { name: 'Archived' });
  const heading = screen.getByRole('heading', { name: 'Archived', level: 1 });
  expect(heading.closest('header')?.parentElement).toBe(list);
  expect(list.classList.contains('px-6')).toBe(true);
  expect(screen.getAllByRole('heading', { name: 'Archived' })).toHaveLength(1);
  expect(
    screen.getByRole('searchbox', { name: 'Search archived' })
  ).toBeTruthy();
  expect(screen.getByText('No archived conversations.')).toBeTruthy();
});

it('gives the row its menu came from the keyboard back after a dialog closes', () => {
  renderArchived([
    { type: 'chat', id: 'spruce', name: 'Spruce plan', ownerId: 'me' },
    { type: 'chat', id: 'birch', name: 'Birch notes', ownerId: 'me' },
  ]);

  menuLists.at(-1)?.restoreFocus?.('birch');

  expect(document.activeElement).toBe(
    screen.getByRole('button', { name: 'Birch notes' })
  );
});

it('falls back to the first row when the row the menu came from is gone', () => {
  renderArchived([
    { type: 'chat', id: 'spruce', name: 'Spruce plan', ownerId: 'me' },
    { type: 'chat', id: 'birch', name: 'Birch notes', ownerId: 'me' },
  ]);
  const [first] = screen
    .getAllByRole('button')
    .filter((button) => button.closest('[data-agent-session-row]'));

  menuLists.at(-1)?.restoreFocus?.('deleted');

  expect(document.activeElement).toBe(first);
});

it('keeps the keyboard on the list once its last row is gone', () => {
  const { setConversations } = renderArchived([
    { type: 'chat', id: 'spruce', name: 'Spruce plan', ownerId: 'me' },
  ]);
  const list = menuLists.at(-1);

  setConversations([]);
  list?.restoreFocus?.('spruce');

  expect(document.activeElement).toBe(
    screen.getByRole('region', { name: 'Archived' })
  );
});
