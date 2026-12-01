import { describe, expect, it } from 'vitest';
import { readChannelFindQuery } from './channel-find-query';

const VIEWER = 'macro|viewer@example.com';
const read = (text: string) => readChannelFindQuery(text, VIEWER);

describe('readChannelFindQuery', () => {
  it('searches the words typed, as before', () => {
    expect(read('budget plan')).toEqual({
      kind: 'search',
      words: 'budget plan',
      senderIds: [],
    });
    expect(read('')).toEqual({ kind: 'nothing' });
  });

  it('keeps the messages from: names, with or without words beside it', () => {
    expect(read('from:me')).toEqual({
      kind: 'search',
      words: '',
      senderIds: [VIEWER],
    });
    expect(read('from:ana@example.com budget')).toEqual({
      kind: 'search',
      words: 'budget',
      senderIds: ['macro|ana@example.com'],
    });
    expect(read('type:channel "from:me" budget')).toEqual({
      kind: 'search',
      words: 'budget',
      senderIds: [VIEWER],
    });
  });

  it('reads OR as either sender and two from: as both', () => {
    expect(read('from:ana@example.com OR from:me')).toEqual({
      kind: 'search',
      words: '',
      senderIds: ['macro|ana@example.com', VIEWER],
    });
    expect(read('from:ana@example.com from:me')).toEqual({ kind: 'nothing' });
    expect(read('from:me from:me launch')).toEqual({
      kind: 'search',
      words: 'launch',
      senderIds: [VIEWER],
    });
  });

  it('matches nothing for an operator one channel can’t apply', () => {
    for (const text of [
      'status:completed budget',
      'status:missed',
      'tag:finance',
      'assignee:me budget',
      'type:doc from:me',
      'in:#general budget',
    ]) {
      expect(read(text)).toEqual({ kind: 'nothing' });
    }
  });

  it('leaves Mail’s operators as words, as the Search view reads them', () => {
    // A person's name names no one here yet: find in a channel reads people
    // by address or `me`.
    expect(read('from:ana budget')).toEqual({ kind: 'nothing' });
    expect(read('subject:launch')).toEqual({
      kind: 'search',
      words: 'subject:launch',
      senderIds: [],
    });
  });

  it('waits for an operator still being typed', () => {
    expect(read('from:')).toEqual({ kind: 'nothing' });
    expect(read('budget from:')).toEqual({
      kind: 'search',
      words: 'budget',
      senderIds: [],
    });
  });
});
