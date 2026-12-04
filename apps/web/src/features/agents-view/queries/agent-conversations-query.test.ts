import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it, vi } from 'vitest';
import { agentConversationsSoupInput } from './agent-conversations-query';
import { sessionCodeSoupInput } from './session-code-details';

vi.mock('@queries/soup/items', () => ({ useSoupItemsQuery: vi.fn() }));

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
