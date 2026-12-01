import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentConversationEntity } from '../core/recent-conversations';
import { agentConversationsSoupInput } from './agent-conversations-query';
import {
  createFavoriteConversationsSource,
  favoriteConversationsQuery,
} from './favorite-conversations';
import { sessionCodeSoupInput } from './session-code-details';

const hydration = vi.hoisted(() => ({
  queries: [] as Array<() => SoupInitialInput>,
  entities: [] as AgentConversationEntity[],
  fetchError: null as Error | null,
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (args: () => SoupInitialInput) => {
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

const OWNER = 'macro|viewer@example.com';
const NIL = '00000000-0000-0000-0000-000000000000';

describe('agentConversationsSoupInput', () => {
  it('lists the owner’s chats and sessions without unlisted ones', () => {
    const { filters } = agentConversationsSoupInput(OWNER, {
      showUnlistedRuns: false,
    });

    expect(filters?.chatFilter).toEqual({ literal: { owner: OWNER } });
    expect(filters?.agentSessionFilter).toEqual({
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
    // Every other entity type is pinned to an id that cannot exist.
    expect(filters?.documentFilter).toEqual({ literal: { id: NIL } });
  });

  it('sends the selected ordering to the paged query', () => {
    expect(
      agentConversationsSoupInput(OWNER, { showUnlistedRuns: false }).sortMethod
    ).toBe('UPDATED_AT');
    expect(
      agentConversationsSoupInput(OWNER, {
        showUnlistedRuns: false,
        sort: 'created',
      }).sortMethod
    ).toBe('CREATED_AT');
  });

  it('keeps unlisted sessions when asked to', () => {
    const { filters } = agentConversationsSoupInput(OWNER, {
      showUnlistedRuns: true,
    });

    expect(filters?.agentSessionFilter).toEqual({
      and: {
        left: { literal: { include: true } },
        right: { literal: { owner: OWNER } },
      },
    });
  });

  it.each(
    (['default', 'updated', 'created'] as const).flatMap((sort) =>
      (['listed', 'unlisted'] as const).map((runs) => [sort, runs] as const)
    )
  )(
    'sends the first page and input key the %s %s list sent before',
    (sort, runs) => {
      expect(
        firstPageRecord(
          agentConversationsSoupInput(OWNER, {
            showUnlistedRuns: runs === 'unlisted',
            sort: sort === 'default' ? undefined : sort,
          })
        )
      ).toEqual(recordedFirstPage(`agents.conversations.${sort}.${runs}`));
    }
  );
});

describe('sessionCodeSoupInput', () => {
  it('sends the first page and input key the session read sent before', () => {
    expect(
      firstPageRecord(sessionCodeSoupInput(recordedIds('14', 1)[0], OWNER))
    ).toEqual(recordedFirstPage('agents.session-code'));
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
    const input = favoriteConversationsQuery(favorites);
    expect(input.limit).toBe(20);
    expect(input.filters?.chatFilter).toEqual({
      literal: { chatId: 'chat-id' },
    });
    expect(input.filters?.agentSessionFilter).toEqual({
      and: {
        left: { literal: { include: true } },
        right: { literal: { id: 'session-id' } },
      },
    });
    expect(input.filters?.documentFilter).toEqual({
      literal: { id: '00000000-0000-0000-0000-000000000000' },
    });
  });

  it('excludes a missing entity type instead of scanning its history', () => {
    const input = favoriteConversationsQuery([favorites[0]]);
    expect(input.filters?.agentSessionFilter).toEqual({
      literal: { id: '00000000-0000-0000-0000-000000000000' },
    });
    const empty = favoriteConversationsQuery([]);
    expect(empty.filters?.chatFilter).toEqual({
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
      expect(queries.every((query) => query.limit === 20)).toBe(true);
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
