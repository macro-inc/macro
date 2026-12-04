import type { AgentSessionEntity } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  type ConversationFacts,
  EMPTY_CONVERSATION_FILTERS,
} from '../core/conversation-filters';
import { createConversationList } from './conversation-list';

const ownerId = 'macro|me@example.com';

function session(
  id: string,
  minute: number,
  extra: Partial<AgentSessionEntity> = {}
): AgentSessionEntity {
  return {
    type: 'agent_session',
    id,
    name: id,
    ownerId,
    botId: 'cursor',
    harness: 'cursor',
    status: 'acp_ready',
    updatedAt: new Date(Date.UTC(2026, 10, 30, 10, minute)).toISOString(),
    ...extra,
  };
}

function desktopList(
  rows: AgentSessionEntity[],
  options: {
    waiting?: string[];
    favorites?: () => ReadonlySet<string>;
    hasNextPage?: boolean;
  } = {}
) {
  const waiting = new Set(options.waiting);
  const onLoadMore = vi.fn();
  const factsOf = (row: AgentSessionEntity): ConversationFacts => ({
    mode: 'code',
    agentId: row.botId,
    state: waiting.has(row.id) ? 'waiting' : 'dormant',
    unread: false,
    pullRequest: row.pullRequestState ?? null,
  });
  const { list, dispose } = createRoot((dispose) => ({
    dispose,
    list: createConversationList({
      conversations: () => rows,
      archived: () => [],
      filters: () => EMPTY_CONVERSATION_FILTERS,
      sort: () => 'updated',
      factsOf,
      hasNextPage: () => options.hasNextPage ?? false,
      loading: () => false,
      loadingNextPage: () => false,
      error: () => false,
      onLoadMore,
      fill: () => 'conversations',
      favorites: options.favorites,
      openPullRequestOwnerId: () => ownerId,
    }),
  }));
  const ids = () => ({
    waiting: list.waiting().map((row) => row.id),
    favorites: list.favorites().map((row) => row.id),
    openPullRequests: list.openPullRequests().map((row) => row.id),
    conversations: list.conversations().map((row) => row.id),
  });
  return { ids, onLoadMore, dispose };
}

describe('createConversationList desktop partition', () => {
  it('orders Waiting on you, Favorites, Open PRs, then Conversations, newest first', () => {
    const { ids, dispose } = desktopList(
      [
        session('plain-old', 1),
        session('favorite-old', 2),
        session('pr', 3, { pullRequestState: 'open' }),
        session('waiting-favorite', 4),
        session('favorite-new', 5),
        session('plain-new', 6),
        session('waiting', 7),
      ],
      {
        waiting: ['waiting', 'waiting-favorite'],
        favorites: () =>
          new Set([
            'agent_session:favorite-old',
            'agent_session:favorite-new',
            'agent_session:waiting-favorite',
          ]),
      }
    );
    expect(ids()).toEqual({
      waiting: ['waiting', 'waiting-favorite'],
      favorites: ['favorite-new', 'favorite-old'],
      openPullRequests: ['pr'],
      conversations: ['plain-new', 'plain-old'],
    });
    dispose();
  });

  it('keeps a favorite with an open pull request in Favorites', () => {
    const { ids, dispose } = desktopList(
      [session('both', 1, { pullRequestState: 'draft' })],
      { favorites: () => new Set(['agent_session:both']) }
    );
    expect(ids().favorites).toEqual(['both']);
    expect(ids().openPullRequests).toEqual([]);
    dispose();
  });

  it('matches the favorite identity by entity type as well as id', () => {
    const { ids, dispose } = desktopList([session('same-id', 1)], {
      favorites: () => new Set(['chat:same-id']),
    });
    expect(ids().favorites).toEqual([]);
    expect(ids().conversations).toEqual(['same-id']);
    dispose();
  });

  it('moves a session as soon as it is favorited or unfavorited', () => {
    const [favorites, setFavorites] = createSignal<ReadonlySet<string>>(
      new Set()
    );
    const { ids, dispose } = desktopList([session('a', 1), session('b', 2)], {
      favorites,
    });
    expect(ids().conversations).toEqual(['b', 'a']);
    setFavorites(new Set(['agent_session:a']));
    expect(ids().favorites).toEqual(['a']);
    expect(ids().conversations).toEqual(['b']);
    setFavorites(new Set<string>());
    expect(ids().favorites).toEqual([]);
    expect(ids().conversations).toEqual(['b', 'a']);
    dispose();
  });

  it('fills pages from unpinned Conversations only', () => {
    const rows = Array.from({ length: 25 }, (_, index) =>
      session(`row-${index}`, index)
    );
    const favorites = new Set(
      rows.slice(0, 10).map((row) => `agent_session:${row.id}`)
    );
    const pinned = desktopList(rows, {
      favorites: () => favorites,
      hasNextPage: true,
    });
    expect(pinned.ids().conversations).toHaveLength(15);
    expect(pinned.onLoadMore).toHaveBeenCalled();
    pinned.dispose();

    const unpinned = desktopList(rows, { hasNextPage: true });
    expect(unpinned.onLoadMore).not.toHaveBeenCalled();
    unpinned.dispose();
  });
});
