import { findTextPattern } from '@core/component/find-highlights';
import { describe, expect, it } from 'vitest';
import {
  type ChannelFindCandidate,
  type ChannelFindCriteria,
  channelFindHit,
  compareChannelFindHits,
  matchLoadedChannelMessages,
  mergeChannelFindHits,
} from './channel-find-matches';

// Time-ordered ids, as UUIDv7s are: a later message sorts higher.
const id = (n: number) =>
  `0190000${String(n).padStart(2, '0')}-0000-7000-8000-000000000000`;
const ALICE = 'macro|alice@example.com';
const BOB = 'macro|bob@example.com';
const DOC = 'doc-roadmap';

type Extra = Partial<
  Pick<
    ChannelFindCandidate,
    'senderName' | 'mentionIds' | 'attachmentIds' | 'threadId'
  >
>;

const message = (
  n: number,
  text: string,
  sender = ALICE,
  extra: Extra = {}
): ChannelFindCandidate => ({
  messageId: id(n),
  senderId: sender,
  senderName: sender === ALICE ? 'Alice Moss' : 'Bob Reed',
  text,
  mentionIds: [],
  attachmentIds: [],
  ...extra,
});
const reply = (
  n: number,
  thread: number,
  text: string,
  sender = ALICE,
  extra: Extra = {}
) => message(n, text, sender, { threadId: id(thread), ...extra });

const match = (
  candidates: ChannelFindCandidate[],
  words: string,
  criteria: Partial<ChannelFindCriteria> = {}
) =>
  matchLoadedChannelMessages(candidates, {
    pattern: findTextPattern(words),
    senderIds: [],
    ...criteria,
  }).map((hit) => (hit.loadedOnly ? `${hit.messageId}*` : hit.messageId));

describe('compareChannelFindHits', () => {
  it('orders newest thread first, and a thread newest reply first with its root last', () => {
    const hits = [
      channelFindHit(id(1), undefined),
      channelFindHit(id(3), id(1)),
      channelFindHit(id(2), undefined),
      channelFindHit(id(4), id(1)),
    ].sort(compareChannelFindHits);
    expect(hits.map((hit) => hit.messageId)).toEqual([
      id(2),
      id(4),
      id(3),
      id(1),
    ]);
  });

  it('reads a root the search names as its own thread as a root', () => {
    expect(channelFindHit(id(1), id(1))).toEqual({ messageId: id(1) });
  });
});

describe('matchLoadedChannelMessages', () => {
  const messages = [
    message(1, 'The budget is due'),
    reply(2, 1, 'Budgeting tips'),
    message(3, 'A report on spend'),
    message(4, 'no match here', BOB),
    reply(5, 3, 'budget review', BOB),
  ];

  it('matches the start of a word, ignoring case, in channel and thread order', () => {
    expect(match(messages, 'budget')).toEqual([id(5), id(2), id(1)]);
  });

  it('does not match inside a word, as the channel search does not', () => {
    expect(match(messages, 'port')).toEqual([]);
    expect(match(messages, 'report')).toEqual([id(3)]);
  });

  it('matches several words as a phrase', () => {
    expect(match(messages, 'budget is')).toEqual([id(1)]);
    expect(match(messages, 'is budget')).toEqual([]);
  });

  it('keeps only the senders from: names', () => {
    expect(match(messages, 'budget', { senderIds: [BOB] })).toEqual([id(5)]);
    expect(match(messages, '', { senderIds: [BOB] })).toEqual([id(4), id(5)]);
  });

  it('finds nothing without words or senders, and lists a message once', () => {
    expect(match(messages, '')).toEqual([]);
    expect(
      match([...messages, message(1, 'The budget is due')], 'budget')
    ).toEqual([id(5), id(2), id(1)]);
  });

  it('matches the sender’s name the row shows, searchable while they are a member', () => {
    expect(match(messages, 'reed', { people: [BOB] })).toEqual([id(4), id(5)]);
    // A former member's name is only in the loaded rows.
    expect(match(messages, 'reed')).toEqual([`${id(4)}*`, `${id(5)}*`]);
  });

  it('matches the names on mention chips: the body keeps them, and a mention of a named member', () => {
    const mentioning = [
      message(6, 'thanks Bob Reed'),
      message(7, 'ping', ALICE, { mentionIds: [BOB] }),
      message(8, 'unrelated'),
    ];
    expect(
      match(mentioning, 'reed', { people: [BOB], mentionsSearchable: true })
    ).toEqual([id(7), id(6)]);
    // Before the server can list mentions, a mention is found in loaded rows.
    expect(match(mentioning, 'reed', { people: [BOB] })).toEqual([
      `${id(7)}*`,
      id(6),
    ]);
  });

  it('matches anything else the row rendered, found in loaded messages only', () => {
    const rendered = [
      message(13, 'shipped', ALICE, {}),
      message(14, 'later', ALICE, {}),
    ];
    rendered[0] = {
      ...rendered[0],
      rendered: 'Alice Moss 6:42 AM shipped Today',
    };
    expect(match(rendered, '6:42')).toEqual([`${id(13)}*`]);
    expect(match(rendered, 'shipped')).toEqual([id(13)]);
  });

  it('matches items by the names their chips and attachments show', () => {
    const items = [
      message(9, 'see this', ALICE, { mentionIds: [DOC] }),
      message(10, 'attached', ALICE, { attachmentIds: [DOC] }),
      message(11, 'Roadmap draft'),
      message(12, 'nothing'),
    ];
    expect(
      match(items, 'roadmap', { entityIds: [DOC], mentionsSearchable: true })
    ).toEqual([id(11), `${id(10)}*`, id(9)]);
  });
});

describe('mergeChannelFindHits', () => {
  const hit = (n: number, thread?: number) =>
    channelFindHit(id(n), thread === undefined ? undefined : id(thread));
  const loaded = (n: number) => ({ ...hit(n), loadedOnly: true as const });
  const ids = (hits: { messageId: string }[]) => hits.map((h) => h.messageId);

  it('shows the loaded matches alone until a search answers', () => {
    expect(mergeChannelFindHits([hit(9), loaded(8)], [])).toEqual({
      hits: [hit(9), loaded(8)],
      count: 2,
      loadedOnly: 1,
    });
  });

  it('merges older search hits after the loaded ones, each message once', () => {
    const merged = mergeChannelFindHits(
      [hit(9), hit(8)],
      [
        {
          hits: [hit(9), hit(8), hit(4), hit(3, 2)],
          total: 40,
          complete: false,
        },
      ]
    );
    expect(ids(merged.hits)).toEqual([id(9), id(8), id(4), id(3)]);
    expect(merged.count).toBe(40);
  });

  it('counts a loaded match the search has not indexed yet', () => {
    const merged = mergeChannelFindHits(
      [hit(10), hit(9)],
      [{ hits: [hit(9), hit(4)], total: 30, complete: false }]
    );
    expect(merged.hits[0]).toEqual(hit(10));
    expect(merged.count).toBe(31);
  });

  it('leaves a loaded match past the search’s last page to a later page', () => {
    const merged = mergeChannelFindHits(
      [hit(9), hit(2)],
      [{ hits: [hit(9), hit(4)], total: 30, complete: false }]
    );
    expect(ids(merged.hits)).toEqual([id(9), id(4)]);
    expect(merged.count).toBe(30);
  });

  it('counts every hit once all pages are read', () => {
    const merged = mergeChannelFindHits(
      [hit(9), hit(2)],
      [{ hits: [hit(9), hit(4)], total: 2, complete: true }]
    );
    expect(merged.count).toBe(3);
  });

  it('merges the searches for words, senders and mentions, up to the newest unread frontier', () => {
    const merged = mergeChannelFindHits(
      [hit(12)],
      [
        // Words: every page read.
        { hits: [hit(12), hit(3)], total: 2, complete: true },
        // A member's messages: more past message 7.
        { hits: [hit(11), hit(7)], total: 5, complete: false },
        // Mentions of a named item.
        { hits: [hit(12), hit(5)], total: 2, complete: true },
      ]
    );
    // Messages 5 and 3 wait for the senders' next page, which may list
    // something between 7 and them.
    expect(ids(merged.hits)).toEqual([id(12), id(11), id(7)]);
    // Five listed, three more on the senders' later pages.
    expect(merged.count).toBe(5 + 3);
    expect(merged.loadedOnly).toBe(0);
  });

  it('keeps a match already listed when a later search moves the frontier', () => {
    const local = [hit(12), hit(10), hit(2)];
    // A senders search answers late, its last hit newer than message 2.
    const merged = mergeChannelFindHits(
      local,
      [{ hits: [hit(11), hit(9)], total: 9, complete: false }],
      (messageId) => messageId === id(2)
    );
    expect(ids(merged.hits)).toEqual([id(12), id(11), id(10), id(9), id(2)]);
  });

  it('counts the loaded matches no search can find as loaded only', () => {
    const merged = mergeChannelFindHits(
      [hit(12), loaded(10), loaded(2)],
      [{ hits: [hit(12), hit(8)], total: 9, complete: false }]
    );
    // Message 2 is past the frontier but no page will list it.
    expect(ids(merged.hits)).toEqual([id(12), id(10), id(8)]);
    expect(merged.count).toBe(9 + 2);
    expect(merged.loadedOnly).toBe(2);
  });
});
