import type { AgentSessionEntity, ChatEntity } from '@entity';
import { describe, expect, it } from 'vitest';
import {
  activeFilterCount,
  type ConversationFacts,
  conversationAgentOptions,
  conversationFacts,
  conversationMatchesFilters,
  EMPTY_CONVERSATION_FILTERS,
  groupConversations,
  keepUnchangedAgentOptions,
} from './conversation-filters';
import { MACRO_PERSONA_ID } from './roster';

const reviewFix: ConversationFacts = {
  mode: 'code',
  agentId: 'coder-bot',
  state: 'waiting',
  unread: true,
  pullRequest: 'open',
};
const hiringPlan: ConversationFacts = {
  mode: 'chat',
  agentId: 'macro',
  state: 'working',
  unread: false,
  pullRequest: null,
};
const kanbanDrag: ConversationFacts = {
  mode: 'code',
  agentId: 'cursor-bot',
  state: 'dormant',
  unread: false,
  pullRequest: null,
};

describe('conversationMatchesFilters', () => {
  it('keeps everything when nothing is selected', () => {
    expect(
      [reviewFix, hiringPlan, kanbanDrag].map((facts) =>
        conversationMatchesFilters(facts, EMPTY_CONVERSATION_FILTERS)
      )
    ).toEqual([true, true, true]);
  });

  it('ORs values inside a category and ANDs across categories', () => {
    const filters = {
      ...EMPTY_CONVERSATION_FILTERS,
      type: ['code' as const],
      status: ['waiting' as const, 'idle' as const],
    };
    expect(conversationMatchesFilters(reviewFix, filters)).toBe(true);
    expect(conversationMatchesFilters(kanbanDrag, filters)).toBe(true);
    expect(conversationMatchesFilters(hiringPlan, filters)).toBe(false);
  });

  it('treats unread as a status a conversation has alongside its turn', () => {
    const filters = {
      ...EMPTY_CONVERSATION_FILTERS,
      status: ['unread' as const],
    };
    expect(conversationMatchesFilters(reviewFix, filters)).toBe(true);
    expect(conversationMatchesFilters(hiringPlan, filters)).toBe(false);
  });

  it('counts a starting session as working', () => {
    const filters = {
      ...EMPTY_CONVERSATION_FILTERS,
      status: ['working' as const],
    };
    expect(
      conversationMatchesFilters({ ...kanbanDrag, state: 'starting' }, filters)
    ).toBe(true);
  });

  it('keeps only the selected agents’ conversations', () => {
    const filters = {
      ...EMPTY_CONVERSATION_FILTERS,
      agent: ['coder-bot', 'macro'],
    };
    expect(
      [reviewFix, hiringPlan, kanbanDrag].map((facts) =>
        conversationMatchesFilters(facts, filters)
      )
    ).toEqual([true, true, false]);
    expect(activeFilterCount(filters)).toBe(2);
  });

  it('only offers "no pull request" for code conversations', () => {
    const filters = {
      ...EMPTY_CONVERSATION_FILTERS,
      pullRequest: ['none' as const],
    };
    expect(conversationMatchesFilters(kanbanDrag, filters)).toBe(true);
    expect(conversationMatchesFilters(hiringPlan, filters)).toBe(false);
    expect(conversationMatchesFilters(reviewFix, filters)).toBe(false);
  });
});

describe('groupConversations', () => {
  const items = [
    { id: 'kanban', facts: kanbanDrag },
    { id: 'review', facts: reviewFix },
    { id: 'hiring', facts: hiringPlan },
  ];

  it('returns one unlabeled group when grouping is off', () => {
    expect(groupConversations(items, (item) => item.facts, 'none')).toEqual([
      { id: 'all', label: undefined, counted: false, items },
    ]);
  });

  it('puts conversations waiting on you first when grouping by status', () => {
    expect(
      groupConversations(items, (item) => item.facts, 'status').map((group) => [
        group.label,
        group.counted,
        group.items.map((item) => item.id),
      ])
    ).toEqual([
      ['Needs you', true, ['review']],
      ['Working', true, ['hiring']],
      // Recent grows with every loaded page, so it carries no count.
      ['Recent', false, ['kanban']],
    ]);
  });

  it('drops empty groups and keeps the incoming order inside a group', () => {
    const idle = { ...hiringPlan, state: 'dormant' as const };
    expect(
      groupConversations(
        [...items, { id: 'idle', facts: idle }],
        (item) => item.facts,
        'status'
      ).map((group) => [group.label, group.items.map((item) => item.id)])
    ).toEqual([
      ['Needs you', ['review']],
      ['Working', ['hiring']],
      ['Recent', ['kanban', 'idle']],
    ]);
  });

  it('keeps the Needs you heading when it is the only group', () => {
    const waiting = [{ id: 'review', facts: reviewFix }];
    expect(
      groupConversations(waiting, (item) => item.facts, 'status').map(
        (group) => group.label
      )
    ).toEqual(['Needs you']);
  });

  it('leaves a list that is all Recent without a heading', () => {
    const idleOnly = [
      { id: 'kanban', facts: kanbanDrag },
      { id: 'idle', facts: { ...hiringPlan, state: 'dormant' as const } },
    ];
    expect(
      groupConversations(idleOnly, (item) => item.facts, 'status')
    ).toEqual([
      { id: 'all', label: undefined, counted: false, items: idleOnly },
    ]);
  });
});

const OWNER = 'macro|me@example.com';

function session(
  id: string,
  overrides: Partial<AgentSessionEntity> = {}
): AgentSessionEntity {
  return {
    type: 'agent_session',
    id,
    name: `Session ${id}`,
    ownerId: OWNER,
    botId: 'gab-codex',
    status: 'acp_ready',
    updatedAt: '2026-09-15T10:00:00Z',
    ...overrides,
  };
}

function chat(id: string, overrides: Partial<ChatEntity> = {}): ChatEntity {
  return {
    type: 'chat',
    id,
    name: `Chat ${id}`,
    ownerId: OWNER,
    updatedAt: '2026-09-15T09:00:00Z',
    ...overrides,
  };
}

describe('conversationFacts', () => {
  it('names the agent a session ran as, without the principal prefix', () => {
    expect(
      conversationFacts(session('a', { botId: 'bot|gab-codex' }), 'code', false)
        .agentId
    ).toBe('gab-codex');
    expect(
      conversationFacts(
        session('b', {
          botId: 'stale',
          bot: { id: 'gab-codex', name: 'gab codex' },
        }),
        'code',
        false
      ).agentId
    ).toBe('gab-codex');
  });

  it('counts plain chats as Macro’s', () => {
    expect(conversationFacts(chat('c'), 'chat', false).agentId).toBe(
      MACRO_PERSONA_ID
    );
  });
});

describe('conversationAgentOptions', () => {
  const roster = [
    { id: MACRO_PERSONA_ID, name: 'Macro' },
    { id: 'cursor', botId: 'cursor', name: 'Cursor' },
    { id: 'gab-codex', botId: 'gab-codex', name: 'gab codex' },
  ];

  it('lists agents with conversations, most recent first, then the rest of the roster', () => {
    const options = conversationAgentOptions(
      [
        chat('old', { updatedAt: '2026-09-01T00:00:00Z' }),
        session('new', { updatedAt: '2026-09-20T00:00:00Z' }),
      ],
      roster,
      []
    );
    expect(options.map((option) => [option.id, option.name])).toEqual([
      ['gab-codex', 'gab codex'],
      [MACRO_PERSONA_ID, 'Macro'],
      ['cursor', 'Cursor'],
    ]);
  });

  it('names an agent the roster lacks from its sessions', () => {
    const options = conversationAgentOptions(
      [
        session('a', {
          botId: 'private-bot',
          bot: { id: 'private-bot', name: 'Teammate bot', avatarUrl: 'x.png' },
        }),
      ],
      [],
      []
    );
    expect(options).toEqual([
      {
        id: 'private-bot',
        botId: 'private-bot',
        name: 'Teammate bot',
        avatarUrl: 'x.png',
      },
    ]);
  });

  it('keeps a selected agent nothing lists, so it can be cleared', () => {
    expect(
      conversationAgentOptions([], [], ['removed-bot']).map(
        (option) => option.id
      )
    ).toEqual(['removed-bot']);
  });

  it('lists only agents with conversations when asked to leave the roster out', () => {
    expect(
      conversationAgentOptions([session('a')], roster, ['cursor'], {
        listRoster: false,
      }).map((option) => [option.id, option.name])
    ).toEqual([
      ['gab-codex', 'gab codex'],
      ['cursor', 'Cursor'],
    ]);
  });
});

describe('keepUnchangedAgentOptions', () => {
  it('keeps unchanged options, and the whole list when nothing changed', () => {
    const first = [
      { id: 'a', name: 'A' },
      { id: 'b', name: 'B' },
    ];
    expect(
      keepUnchangedAgentOptions(first, [
        { id: 'a', name: 'A' },
        { id: 'b', name: 'B' },
      ])
    ).toBe(first);
    const next = keepUnchangedAgentOptions(first, [
      { id: 'b', name: 'B' },
      { id: 'a', name: 'A renamed' },
    ]);
    expect(next[0]).toBe(first[1]);
    expect(next[1]).not.toBe(first[0]);
    expect(next[1]?.name).toBe('A renamed');
  });
});
