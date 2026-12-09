import { expect, it } from 'vitest';
import {
  buildContactContextFacts,
  type ContextChannel,
  EMPTY_PERSON_FACTS,
  equalPersonFacts,
  MAX_SMALL_DM_PARTICIPANTS,
  stripPolicy9PersonFacts,
} from './context-facts';

const SELF = 'macro|self@example.com';
const PEER = 'macro|peer@example.com';

function dm(
  id: string,
  userIds: string[],
  fields: Partial<ContextChannel> = {}
): ContextChannel {
  const updatedAt = fields.updatedAt ?? '2026-01-02T00:00:00Z';
  return {
    id,
    name: 'Peer',
    channelType: 'direct_message',
    updatedAt,
    viewedAt: null,
    participants: userIds.map((userId) => ({ userId })),
    botParticipants: [],
    latestMessage: { createdAt: updatedAt },
    ...fields,
  };
}

it('credits every participant of a small group DM by latest message while keeping viewed-first one-to-one command targets', () => {
  const other = 'macro|other@example.com';
  const result = buildContactContextFacts({
    viewer: SELF,
    // Ordered newest-first like `inDirectoryOrder`: the older 1:1 DM must not
    // overwrite the newer group-DM interaction timestamp.
    channels: [
      dm('00000000-0000-4000-8000-000000000002', [SELF, PEER, other], {
        name: 'Group',
        updatedAt: '2026-01-10T00:00:00Z',
        latestMessage: { createdAt: '2026-01-04T00:00:00Z' },
      }),
      dm('00000000-0000-4000-8000-000000000001', [SELF, PEER], {
        name: 'Peer label',
        viewedAt: '2026-01-05T00:00:00Z',
        latestMessage: { createdAt: '2026-01-02T00:00:00Z' },
      }),
    ],
    links: [
      { email_address: 'PEER@example.com', is_primary: false },
      { email_address: 'self@example.com', is_primary: true },
    ],
  });
  expect(result.size).toBe(2);
  expect(result.get(PEER)).toEqual({
    lastInteractionMs: Date.parse('2026-01-04T00:00:00Z'),
    macroFrecencyMs: Date.parse('2026-01-04T00:00:00Z'),
    secondaryInbox: true,
    directMessage: {
      id: '00000000-0000-4000-8000-000000000001',
      name: 'Peer label',
      timestampMs: Date.parse('2026-01-05T00:00:00Z'),
    },
  });
  expect(result.get(other)).toEqual({
    lastInteractionMs: Date.parse('2026-01-04T00:00:00Z'),
    macroFrecencyMs: Date.parse('2026-01-04T00:00:00Z'),
    secondaryInbox: false,
    directMessage: null,
  });
});

it('falls back to the latest message time for a messaged DM never viewed', () => {
  const result = buildContactContextFacts({
    viewer: SELF,
    channels: [
      dm('00000000-0000-4000-8000-000000000001', [SELF, PEER], {
        updatedAt: '2026-01-09T00:00:00Z',
        latestMessage: { createdAt: '2026-01-02T00:00:00Z' },
      }),
    ],
    links: [],
  });
  expect(result.get(PEER)?.directMessage?.timestampMs).toBe(
    Date.parse('2026-01-02T00:00:00Z')
  );
});

it('does not count empty or deleted-only DMs as interaction, and skips group DMs above 8 participants', () => {
  const emptyOneOnOnePeer = 'macro|empty.peer@example.com';
  const emptyGroupPeer = 'macro|empty.group@example.com';
  const deletedPeer = 'macro|deleted.peer@example.com';
  const largeGroupPeers = Array.from(
    { length: MAX_SMALL_DM_PARTICIPANTS },
    (_, i) => `macro|crowd${i}@example.com`
  );
  const result = buildContactContextFacts({
    viewer: SELF,
    links: [],
    channels: [
      dm('00000000-0000-4000-8000-000000000010', [SELF, emptyOneOnOnePeer], {
        updatedAt: '2026-02-01T00:00:00Z',
        latestMessage: null,
      }),
      dm(
        '00000000-0000-4000-8000-000000000011',
        [SELF, emptyGroupPeer, 'macro|empty.group2@example.com'],
        {
          updatedAt: '2026-02-01T00:00:00Z',
          latestMessage: null,
        }
      ),
      dm('00000000-0000-4000-8000-000000000012', [SELF, deletedPeer], {
        updatedAt: '2026-02-01T00:00:00Z',
        latestMessage: {
          createdAt: '2026-01-15T00:00:00Z',
          deletedAt: '2026-01-16T00:00:00Z',
        },
      }),
      dm('00000000-0000-4000-8000-000000000013', [SELF, ...largeGroupPeers], {
        latestMessage: { createdAt: '2026-02-01T00:00:00Z' },
      }),
    ],
  });
  // Empty 1:1 DMs keep their command-substitution channel ID with timestampMs 0
  // and null interaction so auto-created DMs never promote strangers or quiet contacts.
  expect(result.get(emptyOneOnOnePeer)).toEqual({
    lastInteractionMs: null,
    secondaryInbox: false,
    directMessage: {
      id: '00000000-0000-4000-8000-000000000010',
      name: 'Peer',
      timestampMs: 0,
    },
  });
  expect(result.get(deletedPeer)?.lastInteractionMs).toBeNull();
  expect(result.get(deletedPeer)?.macroFrecencyMs).toBeUndefined();
  expect(result.get(deletedPeer)?.directMessage?.timestampMs).toBe(0);
  expect(result.has(emptyGroupPeer)).toBe(false);
  for (const crowdPeer of largeGroupPeers) {
    expect(result.has(crowdPeer)).toBe(false);
  }
});

it('never targets a DM a bot is also in', () => {
  const result = buildContactContextFacts({
    viewer: SELF,
    channels: [
      dm('00000000-0000-4000-8000-000000000001', [SELF, PEER], {
        botParticipants: [{ botId: 'bot-1' }],
      }),
    ],
    links: [],
  });
  expect(result.get(PEER)).toEqual({
    lastInteractionMs: Date.parse('2026-01-02T00:00:00Z'),
    macroFrecencyMs: Date.parse('2026-01-02T00:00:00Z'),
    directMessage: null,
    secondaryInbox: false,
  });
});

it('excludes the viewer case-insensitively from peers and command targets', () => {
  const result = buildContactContextFacts({
    viewer: 'MACRO|SELF@example.com',
    links: [],
    channels: [
      dm('00000000-0000-4000-8000-000000000001', [
        'macro|SELF@example.com',
        'MACRO|PEER@example.com',
      ]),
    ],
  });
  expect([...result.keys()]).toEqual([PEER]);
  expect(result.get(PEER)?.directMessage?.id).toBe(
    '00000000-0000-4000-8000-000000000001'
  );
});

it('ignores malformed peers and oversized labels without losing valid activity or other rows', () => {
  const result = buildContactContextFacts({
    viewer: SELF,
    links: [],
    channels: [
      dm('00000000-0000-4000-8000-000000000001', [PEER], {
        name: 'é'.repeat(2049),
        updatedAt: '1970-01-01T00:00:00Z',
      }),
      dm('00000000-0000-4000-8000-000000000002', ['not-a-user'], {
        name: 'Bad',
        updatedAt: 'not-a-date',
      }),
    ],
  });
  expect(result.size).toBe(1);
  expect(result.get(PEER)).toEqual({
    lastInteractionMs: 0,
    directMessage: null,
    secondaryInbox: false,
  });
});

it('skips channels other than DMs', () => {
  const result = buildContactContextFacts({
    viewer: SELF,
    links: [],
    channels: [
      dm('00000000-0000-4000-8000-000000000001', [SELF, PEER], {
        channelType: 'private',
      }),
    ],
  });
  expect(result.size).toBe(0);
});

it('merges emailScores into emailFrecencyMs without polluting DM timestamps and strips cleanly for older hosts', () => {
  const result = buildContactContextFacts({
    viewer: SELF,
    links: [],
    channels: [
      dm('00000000-0000-4000-8000-000000000001', [SELF, PEER], {
        updatedAt: '2026-01-02T00:00:00Z',
      }),
    ],
    emailScores: [
      { userId: PEER, frecencyMs: 1_796_000_000_000 },
      { userId: 'MACRO|FREQ@example.com', frecencyMs: 1_796_500_000_123.7 },
      { userId: 'macro|freq@example.com', frecencyMs: 1_795_000_000_000 },
      { userId: 'macro|zero@example.com', frecencyMs: 0 },
      { userId: 'not-a-user', frecencyMs: 1_796_000_000_000 },
    ],
  });
  expect(result.get(PEER)).toMatchObject({
    lastInteractionMs: Date.parse('2026-01-02T00:00:00Z'),
    macroFrecencyMs: Date.parse('2026-01-02T00:00:00Z'),
    emailFrecencyMs: 1_796_000_000_000,
  });
  const freq = result.get('macro|freq@example.com');
  expect(freq).toEqual({
    ...EMPTY_PERSON_FACTS,
    emailFrecencyMs: 1_796_500_000_123,
  });
  expect(result.has('macro|zero@example.com')).toBe(false);
  expect(equalPersonFacts(freq, EMPTY_PERSON_FACTS)).toBe(false);
  expect(
    equalPersonFacts(
      { ...EMPTY_PERSON_FACTS, macroFrecencyMs: 100 },
      EMPTY_PERSON_FACTS
    )
  ).toBe(false);
  const stripped = stripPolicy9PersonFacts(result.get(PEER)!);
  expect('emailFrecencyMs' in stripped).toBe(false);
  expect('macroFrecencyMs' in stripped).toBe(false);
  expect(stripped.lastInteractionMs).toBe(Date.parse('2026-01-02T00:00:00Z'));
});
