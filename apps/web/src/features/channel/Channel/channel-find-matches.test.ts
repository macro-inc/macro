import { findTextPattern } from '@core/component/find-highlights';
import { describe, expect, it } from 'vitest';
import {
  type ChannelFindCandidate,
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

const root = (
  n: number,
  text: string,
  sender = ALICE
): ChannelFindCandidate => ({
  messageId: id(n),
  senderId: sender,
  text,
});
const reply = (
  n: number,
  thread: number,
  text: string,
  sender = ALICE
): ChannelFindCandidate => ({
  messageId: id(n),
  threadId: id(thread),
  senderId: sender,
  text,
});

const match = (
  candidates: ChannelFindCandidate[],
  words: string,
  senderIds: string[] = []
) =>
  matchLoadedChannelMessages(candidates, {
    pattern: findTextPattern(words),
    senderIds,
  }).map((hit) => hit.messageId);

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
    root(1, 'The budget is due'),
    reply(2, 1, 'Budgeting tips'),
    root(3, 'A report on spend'),
    root(4, 'no match here', BOB),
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
    expect(match(messages, 'budget', [BOB.toLowerCase()])).toEqual([id(5)]);
    expect(match(messages, '', [BOB.toLowerCase()])).toEqual([id(4), id(5)]);
  });

  it('finds nothing without words or senders, and lists a message once', () => {
    expect(match(messages, '')).toEqual([]);
    expect(
      match([...messages, root(1, 'The budget is due')], 'budget')
    ).toEqual([id(5), id(2), id(1)]);
  });
});

describe('mergeChannelFindHits', () => {
  const hit = (n: number, thread?: number) =>
    channelFindHit(id(n), thread === undefined ? undefined : id(thread));

  it('shows the loaded matches alone until the search answers', () => {
    expect(mergeChannelFindHits([hit(9), hit(8)], undefined)).toEqual({
      hits: [hit(9), hit(8)],
      count: 2,
    });
  });

  it('merges older search hits after the loaded ones, each message once', () => {
    const merged = mergeChannelFindHits([hit(9), hit(8)], {
      hits: [hit(9), hit(8), hit(4), hit(3, 2)],
      total: 40,
      complete: false,
    });
    expect(merged.hits.map((h) => h.messageId)).toEqual([
      id(9),
      id(8),
      id(4),
      id(3),
    ]);
    expect(merged.count).toBe(40);
  });

  it('counts a loaded match the search has not indexed yet', () => {
    const merged = mergeChannelFindHits([hit(10), hit(9)], {
      hits: [hit(9), hit(4)],
      total: 30,
      complete: false,
    });
    expect(merged.hits[0]).toEqual(hit(10));
    expect(merged.count).toBe(31);
  });

  it('leaves a loaded match past the search’s last page to a later page', () => {
    const merged = mergeChannelFindHits([hit(9), hit(2)], {
      hits: [hit(9), hit(4)],
      total: 30,
      complete: false,
    });
    expect(merged.hits.map((h) => h.messageId)).toEqual([id(9), id(4), id(2)]);
    expect(merged.count).toBe(30);
  });

  it('counts every hit once all pages are read', () => {
    const merged = mergeChannelFindHits([hit(9), hit(2)], {
      hits: [hit(9), hit(4)],
      total: 2,
      complete: true,
    });
    expect(merged.count).toBe(3);
  });
});
