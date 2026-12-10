import type { AgentSessionEntity, ChatEntity } from '@entity';
import { describe, expect, it } from 'vitest';
import type { AgentKind } from './agent-kind';
import {
  type AgentConversationEntity,
  botUsage,
  conversationMode,
  partitionArchived,
  selectRecentAgentConversations,
} from './recent-conversations';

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
    archivedBy: null,
    botId: 'bot-chat',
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

const KINDS: Record<string, AgentKind> = {
  'bot-chat': 'agent',
  'bot-coder': 'coder',
};
const kindOf = (botId: string | undefined) =>
  (botId && KINDS[botId]) || 'agent';

describe('selectRecentAgentConversations', () => {
  it('searches the visible fallback title for each conversation type', () => {
    const unnamedSession = session('session', { name: '' });
    const unnamedChat = chat('chat', { name: '' });
    const rows = [unnamedSession, unnamedChat];

    expect(selectRecentAgentConversations(rows, OWNER, 'conversation')).toEqual(
      [unnamedSession]
    );
    expect(selectRecentAgentConversations(rows, OWNER, 'chat')).toEqual([
      unnamedChat,
    ]);
  });

  it('sorts search results by creation when requested without changing ownership', () => {
    const first = session('first', {
      createdAt: '2026-09-15T06:00:00Z',
      updatedAt: '2026-09-15T12:00:00Z',
    });
    const second = chat('second', {
      createdAt: '2026-09-15T09:00:00Z',
      updatedAt: '2026-09-15T08:00:00Z',
    });
    expect(
      selectRecentAgentConversations([first, second], OWNER, '', 'created')
    ).toEqual([second, first]);
    expect(
      selectRecentAgentConversations([first, second], OWNER, 'first', 'created')
    ).toEqual([first]);
  });

  it('keeps only the owner’s conversations, newest first, matching the search', () => {
    const mine = session('a', { updatedAt: '2026-09-15T08:00:00Z' });
    const newer = chat('b', { updatedAt: '2026-09-15T11:00:00Z' });
    const theirs = session('c', { ownerId: 'macro|other@example.com' });

    expect(
      selectRecentAgentConversations([mine, theirs, newer], OWNER, '')
    ).toEqual([newer, mine]);
    expect(
      selectRecentAgentConversations([mine, newer], OWNER, 'chat b')
    ).toEqual([newer]);
    expect(selectRecentAgentConversations([mine], undefined, '')).toEqual([]);
  });
});

describe('mixed conversation navigation', () => {
  it('uses the saved session harness when the bot configuration has changed', () => {
    expect(
      conversationMode(session('code', { harness: 'cursor' }), kindOf)
    ).toBe('code');
    expect(
      conversationMode(
        session('chat', { harness: 'in-memory', botId: 'bot-coder' }),
        kindOf
      )
    ).toBe('chat');
  });
  it("opens a macrod resident's session as a chat, and a machine coder's as code", () => {
    const roster = (kind: 'agent' | 'coder' | undefined) => () => kind;
    const onMachine = session('m', { harness: 'macrod', botId: 'bot-m' });
    expect(conversationMode(onMachine, roster('agent'))).toBe('chat');
    expect(conversationMode(onMachine, roster('coder'))).toBe('code');
    expect(conversationMode(onMachine, roster(undefined))).toBe('code');
  });

  it('resolves each conversation mode independently of the new composer', () => {
    expect(
      conversationMode(session('code', { botId: 'bot-coder' }), kindOf)
    ).toBe('code');
    expect(conversationMode(session('agent'), kindOf)).toBe('chat');
    expect(conversationMode(chat('plain'), kindOf)).toBe('chat');
    expect(
      conversationMode(session('unknown', { botId: 'unknown' }), kindOf)
    ).toBe('chat');
  });

  it('prefers the bot on the row over the stored bot id', () => {
    expect(
      conversationMode(
        session('x', {
          botId: 'bot-chat',
          bot: { id: 'bot-coder', name: 'Code agent' },
        }),
        kindOf
      )
    ).toBe('code');
  });

  it('splits archived sessions out of the active list', () => {
    const rows: AgentConversationEntity[] = [
      session('code', { botId: 'bot-coder' }),
      chat('chat'),
      session('ended', {
        botId: 'bot-coder',
        status: 'disconnected',
        archivedBy: 'runtime_closed',
      }),
      session('agent'),
    ];
    expect(partitionArchived(rows)).toEqual({
      conversations: [rows[0], rows[1], rows[3]],
      archived: [rows[2]],
    });
    expect(partitionArchived([])).toEqual({
      conversations: [],
      archived: [],
    });
  });
});

describe('botUsage', () => {
  it('counts sessions per bot and keeps the newest timestamp', () => {
    const usage = botUsage([
      session('a', { botId: 'bot-coder', updatedAt: '2026-09-15T10:00:00Z' }),
      session('b', { botId: 'bot-coder', updatedAt: '2026-09-14T10:00:00Z' }),
      session('c', {
        botId: 'bot-chat',
        updatedAt: null,
        createdAt: '2026-09-01T00:00:00Z',
      }),
      chat('d'),
    ]);
    expect(usage.get('bot-coder')).toEqual({
      sessions: 2,
      lastUsedAt: Date.parse('2026-09-15T10:00:00Z'),
    });
    expect(usage.get('bot-chat')).toEqual({
      sessions: 1,
      lastUsedAt: Date.parse('2026-09-01T00:00:00Z'),
    });
    expect(usage.has('d')).toBe(false);
  });
});
