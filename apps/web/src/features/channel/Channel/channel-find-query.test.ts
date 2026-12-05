import { describe, expect, it } from 'vitest';
import {
  type ChannelFindPeople,
  channelFindPersonNames,
  channelMembersTyped,
  readChannelFindQuery,
} from './channel-find-query';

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

  it('keeps an OR between words, as the phrase it finds holds it', () => {
    expect(read('more or less')).toEqual({
      kind: 'search',
      words: 'more or less',
      senderIds: [],
    });
    expect(read('from:me sooner or later')).toEqual({
      kind: 'search',
      words: 'sooner or later',
      senderIds: [VIEWER],
    });
  });

  it('finds an OR typed in quotes as a word, with an OR beside it only between words', () => {
    expect(read('tea OR "OR"')).toEqual({
      kind: 'search',
      words: 'tea OR OR',
      senderIds: [],
    });
    expect(read('OR "OR" tea')).toEqual({
      kind: 'search',
      words: 'OR tea',
      senderIds: [],
    });
    expect(read('from:me tea OR "OR" coffee')).toEqual({
      kind: 'search',
      words: 'tea OR OR coffee',
      senderIds: [VIEWER],
    });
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
      words: 'from:me budget',
      senderIds: [],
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

  it('reads an operator one channel can’t apply as words, as it draws it', () => {
    for (const text of [
      'status:completed budget',
      'status:missed',
      'tag:finance',
      'assignee:me budget',
      'in:#general budget',
      '-from:me budget',
    ]) {
      expect(read(text)).toEqual({
        kind: 'search',
        words: text,
        senderIds: [],
      });
    }
    expect(read('type:doc from:me')).toEqual({
      kind: 'search',
      words: 'type:doc',
      senderIds: [VIEWER],
    });
  });

  it('leaves Mail’s operators as words, as the Search view reads them', () => {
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

describe('a sender named by name', () => {
  const MEMBERS = [
    { id: 'macro|Pine@example.com', name: 'Pine Martin' },
    { id: 'macro|zed@example.com', name: 'Zed Pinecone' },
    { id: VIEWER, name: 'Viewer' },
  ];
  const people = (
    named: Record<string, string[]>,
    members: readonly { id: string; name: string }[] = MEMBERS
  ): ChannelFindPeople => ({
    named: (name) => named[name],
    members: () => members,
  });
  const PINE = {
    pine: ['macro|pine@example.com', 'macro|pinero@example.com'],
  };

  it('keeps the messages of everyone the name names, members by any word of their name', () => {
    expect(
      readChannelFindQuery('from:pine budget', VIEWER, people(PINE))
    ).toEqual({
      kind: 'search',
      words: 'budget',
      senderIds: [
        'macro|pine@example.com',
        'macro|pinero@example.com',
        'macro|zed@example.com',
      ],
    });
    expect(
      readChannelFindQuery('from:pine OR from:me', VIEWER, people(PINE))
    ).toEqual({
      kind: 'search',
      words: '',
      senderIds: [
        'macro|pine@example.com',
        'macro|pinero@example.com',
        'macro|zed@example.com',
        VIEWER,
      ],
    });
  });

  it('finds a member the directory’s answer stops before', () => {
    expect(
      readChannelFindQuery('from:zed', VIEWER, people({ zed: [] }))
    ).toEqual({
      kind: 'search',
      words: '',
      senderIds: ['macro|zed@example.com'],
    });
  });

  it('waits for the name’s answer, not for the members', () => {
    expect(readChannelFindQuery('from:pine', VIEWER, people({}))).toEqual({
      kind: 'waiting',
    });
    expect(readChannelFindQuery('from:pine', VIEWER, people(PINE, []))).toEqual(
      {
        kind: 'search',
        words: '',
        senderIds: ['macro|pine@example.com', 'macro|pinero@example.com'],
      }
    );
  });

  it('matches nothing for a name that names no one', () => {
    expect(
      readChannelFindQuery('from:qux', VIEWER, people({ qux: [] }))
    ).toEqual({ kind: 'nothing' });
    expect(read('from:pine budget')).toEqual({ kind: 'nothing' });
  });

  it('finds nothing past five names, as the Search view', () => {
    const six = 'from:a OR from:b OR from:c OR from:d OR from:e OR from:pine';
    expect(readChannelFindQuery(six, VIEWER, people(PINE))).toEqual({
      kind: 'nothing',
    });
  });

  it('looks up only the names after from:', () => {
    expect(channelFindPersonNames('from:Pine OR from:me launch')).toEqual([
      'pine',
    ]);
    expect(channelFindPersonNames('assignee:pine launch')).toEqual([]);
  });
});

describe('channelMembersTyped', () => {
  const MEMBERS = [
    { id: 'macro|ana@example.com', email: 'ana@example.com', name: 'Ana Lima' },
    { id: 'macro|bo@example.com', email: 'bo@example.com', name: 'Bo Chen' },
    { id: 'macro|lin@example.com', email: 'lin@example.com', name: '' },
  ];
  const emails = (typed: string, viewerId?: string) =>
    channelMembersTyped(MEMBERS, typed, viewerId).map((person) => person.email);

  it('offers the members whose name or address starts with what is typed', () => {
    expect(emails('')).toEqual([
      'ana@example.com',
      'bo@example.com',
      'lin@example.com',
    ]);
    expect(emails('lim')).toEqual(['ana@example.com']);
    expect(emails('LIN')).toEqual(['lin@example.com']);
    expect(emails('zed')).toEqual([]);
  });

  it('offers only addresses that start with an address being typed', () => {
    expect(emails('ana@')).toEqual(['ana@example.com']);
    expect(emails('lima@')).toEqual([]);
    expect(emails('ana@ex')).toEqual(['ana@example.com']);
  });

  it('leaves out the viewer while me offers them, and offers them by name otherwise', () => {
    expect(emails('', 'macro|BO@example.com')).toEqual([
      'ana@example.com',
      'lin@example.com',
    ]);
    expect(emails('b', 'macro|BO@example.com')).toEqual(['bo@example.com']);
    expect(emails('chen', 'macro|BO@example.com')).toEqual(['bo@example.com']);
    expect(emails('l', 'macro|BO@example.com')).toEqual([
      'ana@example.com',
      'lin@example.com',
    ]);
    const mia = {
      id: 'macro|mia@example.com',
      email: 'mia@example.com',
      name: 'Mia Park',
    };
    const offered = (typed: string) =>
      channelMembersTyped([...MEMBERS, mia], typed, mia.id).map(
        (person) => person.email
      );
    expect(offered('m')).toEqual([]);
    expect(offered('mi')).toEqual(['mia@example.com']);
    expect(offered('park')).toEqual(['mia@example.com']);
  });
});
