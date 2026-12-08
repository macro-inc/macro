import type { PendingInteraction } from '@service-agent-fold/generated/types';
import type { AgentUpdates } from '@service-cognition/generated/tools/types';
import { describe, expect, it } from 'vitest';
import {
  blockedSessions,
  chatAboutPrompt,
  eligibleSessions,
  selectAgentUpdates,
  sessionsOf,
  stalledSinceOf,
  type UpdateSession,
} from './agent-update';

const now = new Date('2026-10-30T12:00:00Z').getTime();
const mine: UpdateSession = {
  id: 'mine',
  name: 'Fix build',
  ownerId: 'me',
  botId: 'bot',
  harness: 'cursor',
  turnState: 'blocked',
  updatedAt: new Date(now - 3 * 60_000).toISOString(),
};

describe('agent updates selection', () => {
  it('keeps only owned, live coding sessions and acquires only blocked ones', () => {
    const eligible = eligibleSessions(
      [
        mine,
        { ...mine, id: 'other', ownerId: 'someone' },
        { ...mine, id: 'archived', archivedBy: 'user' },
        { ...mine, id: 'chat', harness: 'in-memory' },
        { ...mine, id: 'running', turnState: 'running' },
      ],
      'me'
    );
    expect(eligible.map((session) => session.id)).toEqual(['mine', 'running']);
    expect(blockedSessions(eligible).map((session) => session.id)).toEqual([
      'mine',
    ]);
  });

  it('makes one card per pending request and sorts newer sessions first', () => {
    const pending: PendingInteraction[] = [
      {
        kind: 'permission',
        requestId: 1,
        turn: 2,
        toolCall: 'tool',
        options: [{ id: 'yes', name: 'Allow', kind: 'allow_once' }],
      },
      {
        kind: 'elicitation',
        requestId: 2,
        turn: 2,
        toolCall: null,
        message: 'Which branch?',
        request: { kind: 'unrecognized', mode: 'test', raw: null },
      },
      {
        kind: 'tool_approval',
        approvalId: 'approval',
        turn: 2,
        serverSlug: 'linear',
        serverName: 'Linear',
        toolName: 'search',
        requestedBy: null,
      },
    ];
    const updates = selectAgentUpdates(
      [
        mine,
        {
          ...mine,
          id: 'newer',
          updatedAt: new Date(now - 60_000).toISOString(),
        },
      ],
      new Map([
        ['mine', pending],
        ['newer', pending.slice(0, 1)],
      ]),
      new Map(),
      new Map(),
      now
    );
    expect(updates).toHaveLength(4);
    expect(updates[0]?.sessionId).toBe('newer');
    expect(updates.map((update) => update.summary)).toContain('Has a question');
    const question = updates.find(
      (update) => update.summary === 'Has a question'
    );
    expect(question && chatAboutPrompt(question)).toBe(
      'is waiting on me (has a question). Help me decide how to answer.'
    );
    expect(updates.map((update) => update.summary)).toContain(
      'Wants to use search from Linear'
    );
  });

  it('shows a running session as stalled only when the server reports it', () => {
    const running = (id: string, minutesAgo: number): UpdateSession => ({
      ...mine,
      id,
      turnState: 'running',
      updatedAt: new Date(now - minutesAgo * 60_000).toISOString(),
    });
    const updates = selectAgentUpdates(
      [
        // The row is old, but the agent is streaming: the server omits it.
        running('streaming', 45),
        running('fresh', 20),
        running('stalled', 30),
        // The session changed after the server's report was taken.
        running('resumed', 1),
      ],
      new Map(),
      new Map(),
      new Map([
        ['fresh', now - 20 * 60_000],
        ['stalled', now - 23 * 60_000],
        ['resumed', now - 40 * 60_000],
      ]),
      now
    );
    expect(updates.map((update) => update.sessionId)).toEqual(['stalled']);
    expect(updates[0]?.summary).toBe('No activity for 23 minutes');
    expect(chatAboutPrompt(updates[0]!)).toBe(
      'has had no activity for 23 minutes. Check what it is doing and whether it is stuck.'
    );
  });

  it('keeps requests with a reused request id distinct across turns', () => {
    const updates = selectAgentUpdates(
      [mine],
      new Map([
        [
          'mine',
          [
            {
              kind: 'permission',
              requestId: 1,
              turn: 1,
              toolCall: 'first',
              options: [],
            },
            {
              kind: 'permission',
              requestId: 1,
              turn: 2,
              toolCall: 'second',
              options: [],
            },
          ],
        ],
      ]),
      new Map(),
      new Map(),
      now
    );
    expect(new Set(updates.map((update) => update.id)).size).toBe(2);
  });
});

describe('sessionsOf', () => {
  it('opens each waiting session once and keeps stalled sessions static', () => {
    const updates: AgentUpdates = {
      truncated: false,
      items: [
        {
          sessionId: 'a',
          sessionName: 'Signing',
          harness: 'opencode',
          kind: 'permission',
          summary: 'Signing wants to run codesign',
          since: '2026-10-30T20:00:00Z',
          options: ['Allow'],
        },
        {
          sessionId: 'a',
          sessionName: 'Signing',
          harness: 'opencode',
          kind: 'elicitation',
          summary: 'Signing asks which certificate',
          since: '2026-10-30T20:01:00Z',
          options: [],
        },
        {
          sessionId: 'b',
          sessionName: 'PDF zoom',
          harness: 'cursor',
          kind: 'stalled',
          summary: 'No activity for 23 minutes',
          since: '2026-10-30T19:40:00Z',
          options: [],
        },
      ],
    };
    const sessions = sessionsOf(updates, 'me');
    expect(sessions.map((session) => [session.id, session.turnState])).toEqual([
      ['a', 'blocked'],
      ['b', 'running'],
    ]);
    expect(sessions.every((session) => session.ownerId === 'me')).toBe(true);
  });

  it('reads stall times from the stalled items only', () => {
    const updates: AgentUpdates = {
      truncated: false,
      items: [
        {
          sessionId: 'a',
          sessionName: 'Signing',
          harness: 'opencode',
          kind: 'elicitation',
          summary: 'Which certificate?',
          since: '2026-10-30T20:01:00Z',
          options: [],
        },
        {
          sessionId: 'b',
          sessionName: 'PDF zoom',
          harness: 'cursor',
          kind: 'stalled',
          summary: 'No activity for over 20 minutes',
          since: '2026-10-30T19:40:00Z',
          options: [],
        },
      ],
    };
    expect([...stalledSinceOf(updates)]).toEqual([
      ['b', new Date('2026-10-30T19:40:00Z').getTime()],
    ]);
  });

  it('shows nothing before the user is known', () => {
    const updates: AgentUpdates = { truncated: false, items: [] };
    expect(sessionsOf(updates, undefined)).toEqual([]);
  });
});
