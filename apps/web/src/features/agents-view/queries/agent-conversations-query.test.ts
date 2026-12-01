import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import type { SoupAstItemsQueryArgs } from '@queries/soup/items';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentConversationEntity } from '../core/recent-conversations';
import { agentConversationsQuery } from './agent-conversations-query';
import {
  createFavoriteConversationsSource,
  favoriteConversationsQuery,
} from './favorite-conversations';

const hydration = vi.hoisted(() => ({
  queries: [] as Array<() => SoupAstItemsQueryArgs>,
  entities: [] as AgentConversationEntity[],
  fetchError: null as Error | null,
}));
vi.mock('@queries/soup/items', () => ({
  useSoupAstItemsQuery: (args: () => SoupAstItemsQueryArgs) => {
    hydration.queries.push(args);
    return {
      isPending: false,
      get data() {
        return { entities: hydration.entities };
      },
      error: undefined,
      get fetchError() {
        return hydration.fetchError;
      },
      refetch: vi.fn(async () => {
        hydration.fetchError = null;
      }),
    };
  },
}));
beforeEach(() => {
  hydration.queries = [];
  hydration.entities = [];
  hydration.fetchError = null;
});

const OWNER = 'macro|dana@example.com';

describe('agentConversationsQuery', () => {
  it('lists the owner’s chats and sessions without unlisted ones', () => {
    const { body } = agentConversationsQuery(OWNER, {
      showUnlistedRuns: false,
    });

    expect(body.cf).toEqual({ l: { o: OWNER } });
    expect(body.asf).toEqual({
      '&': [
        { l: 'inc' },
        { '&': [{ l: { o: OWNER } }, { '!': { l: { vis: 'unlisted' } } }] },
      ],
    });
    // Every other entity type is pinned to an id that cannot exist.
    expect(body.df).toEqual({
      l: { id: '00000000-0000-0000-0000-000000000000' },
    });
  });

  it('sends the selected ordering to the paged query', () => {
    expect(
      agentConversationsQuery(OWNER, { showUnlistedRuns: false }).params
        .sort_method
    ).toBe('updated_at');
    expect(
      agentConversationsQuery(OWNER, {
        showUnlistedRuns: false,
        sort: 'created',
      }).params.sort_method
    ).toBe('created_at');
  });

  it('keeps unlisted sessions when asked to', () => {
    const { body } = agentConversationsQuery(OWNER, { showUnlistedRuns: true });

    expect(body.asf).toEqual({ '&': [{ l: 'inc' }, { l: { o: OWNER } }] });
  });

  it('translates the unlisted exclusion for GraphQL', () => {
    const input = makeGraphqlSoupInput(
      agentConversationsQuery(OWNER, { showUnlistedRuns: false })
    );

    expect(input.initial?.filters?.agentSessionFilter).toEqual({
      and: {
        left: { literal: { include: true } },
        right: {
          and: {
            left: { literal: { owner: OWNER } },
            right: { not: { literal: { visibility: 'UNLISTED' } } },
          },
        },
      },
    });
  });
});

describe('favorite conversation hydration', () => {
  const favorites: Favorite[] = [
    {
      entityType: 'chat',
      entityId: 'chat-id',
      sortOrder: 1,
      createdAt: '2026-11-01T00:00:00Z',
    },
    {
      entityType: 'agent_session',
      entityId: 'session-id',
      sortOrder: 2,
      createdAt: '2026-11-01T00:00:00Z',
    },
  ];

  it('keeps exact IDs as the indexed narrowing condition', () => {
    const input = makeGraphqlSoupInput(favoriteConversationsQuery(favorites));
    expect(input.initial?.limit).toBe(20);
    expect(input.initial?.filters?.chatFilter).toEqual({
      literal: { chatId: 'chat-id' },
    });
    expect(input.initial?.filters?.agentSessionFilter).toEqual({
      and: {
        left: { literal: { include: true } },
        right: { literal: { id: 'session-id' } },
      },
    });
    expect(input.initial?.filters?.documentFilter).toEqual({
      literal: { id: '00000000-0000-0000-0000-000000000000' },
    });
  });

  it('excludes a missing entity type instead of scanning its history', () => {
    const input = makeGraphqlSoupInput(
      favoriteConversationsQuery([favorites[0]])
    );
    expect(input.initial?.filters?.agentSessionFilter).toEqual({
      literal: { id: '00000000-0000-0000-0000-000000000000' },
    });
    const empty = makeGraphqlSoupInput(favoriteConversationsQuery([]));
    expect(empty.initial?.filters?.chatFilter).toEqual({
      literal: { chatId: '00000000-0000-0000-0000-000000000000' },
    });
  });

  it('keeps cached rows and reports failed replacement reads until retry succeeds', async () => {
    hydration.entities = [
      { type: 'chat', id: 'cached', name: 'Cached work', ownerId: OWNER },
    ];
    const { source, dispose } = createRoot((dispose) => ({
      source: createFavoriteConversationsSource(
        () => favorites,
        () => OWNER
      ),
      dispose,
    }));
    try {
      expect(source.entities()).toEqual(hydration.entities);
      hydration.fetchError = new Error('Replacement read failed');
      expect(source.error()).toBe(true);
      expect(source.entities()).toEqual(hydration.entities);
      await source.retry();
      expect(source.error()).toBe(false);
    } finally {
      dispose();
    }
  });

  it('batches saved identities, retains observers on reorder, and retires them on account changes', () => {
    createRoot((dispose) => {
      const [owner, setOwner] = createSignal<string | undefined>(OWNER);
      const [saved, setSaved] = createSignal<Favorite[]>([]);
      const source = createFavoriteConversationsSource(saved, owner);
      expect(source.entities()).toEqual([]);
      expect(hydration.queries).toHaveLength(0);
      const many: Favorite[] = Array.from({ length: 41 }, (_, index) => ({
        ...favorites[0],
        entityId: `chat-${index}`,
        sortOrder: index,
      }));
      setSaved(many);
      source.entities();
      expect(hydration.queries).toHaveLength(3);
      const queries = hydration.queries.map((args) => args());
      expect(queries.every((query) => query.params.limit === 20)).toBe(true);
      setSaved(many.toReversed());
      source.entities();
      expect(hydration.queries).toHaveLength(3);
      expect(hydration.queries.map((args) => args())).toEqual(queries);
      setOwner('other-owner');
      source.entities();
      expect(hydration.queries).toHaveLength(6);
      setOwner(undefined);
      expect(source.entities()).toEqual([]);
      dispose();
    });
  });
});
