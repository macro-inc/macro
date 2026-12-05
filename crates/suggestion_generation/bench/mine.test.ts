import { describe, expect, test } from 'bun:test';
import {
  keyAgrees,
  type MinedRule,
  mailOf,
  namesOwn,
  ownTerms,
  scoreRule,
  threadOf,
  unique,
} from './mine';
import type { InboxMessage, MailStream, Persona } from './personas';

const at = (day: number) => new Date(Date.UTC(2026, 10, day, 9)).toISOString();

const received = (
  stream: string,
  from: string,
  subject: string,
  day: number,
  labels = ['INBOX']
): InboxMessage => ({
  from: { name: from.split('@')[0], email: from },
  to: ['ana@acme.example'],
  cc: [],
  date: at(day),
  subject,
  labels,
  snippet: '',
  stream,
});

const stream = (
  id: string,
  does: MailStream['does'],
  extra: Partial<MailStream> = {}
): MailStream => ({
  id,
  kind: 'work',
  name: id,
  senders: [],
  count: 0,
  cadence: '',
  what: '',
  action: '',
  does,
  labels: [],
  examples: [],
  ...extra,
});

function persona(): Persona {
  return {
    name: 'ana',
    seat: 1,
    heldout: false,
    dir: '',
    workspace: { scenario: 't', description: '', users: {} },
    inbox: {
      owner: { name: 'Ana', email: 'ana@acme.example' },
      persona: 'test',
      timezone: 'UTC',
      messages: [
        received('quotes', 'buyer@client.example', 'Quote 1', 1),
        received('quotes', 'buyer@client.example', 'Quote 2', 2),
        received('repairs', 'buyer@client.example', 'Repair 1', 3, [
          'INBOX',
          'Repairs',
        ]),
        received('news', 'news@letters.example', 'Weekly', 4, [
          'INBOX',
          'Reading',
        ]),
      ],
      sent: [
        {
          ...received('quotes', 'ana@acme.example', 'Re: Quote 1', 1),
          to: ['buyer@client.example'],
          kind: 'reply',
        },
        {
          ...received('repairs', 'ana@acme.example', 'Fwd: Repair 1', 3),
          to: ['shop@acme.example'],
          kind: 'forward',
        },
      ],
    },
    streamsTruth: {
      streams: [
        stream('quotes', 'answers'),
        stream('repairs', 'forwards', {
          to: ['Shop@acme.example'],
          labels: ['Repairs'],
        }),
        stream('news', 'nothing', { kind: 'noise', labels: ['Reading'] }),
      ],
    },
    routinesTruth: {
      needs: [
        {
          id: 'answer-quotes',
          what: '',
          evidence: [],
          catalog: [],
          surfaces: [],
          streams: ['quotes'],
        },
        {
          id: 'file-reading',
          what: '',
          evidence: [],
          catalog: ['inbox'],
          surfaces: [],
          streams: ['news'],
        },
      ],
      decoys: [],
      fine: [],
      misfit: [],
    },
  };
}

const rule = (
  kind: MinedRule['kind'],
  knobs: Record<string, unknown>,
  fired: [string, string, number][]
): MinedRule => ({
  kind,
  title: '',
  reason: '',
  senders: [],
  names: [],
  knobs,
  fires: fired.length,
  agreed: fired.length,
  examples: [],
  fired: fired.map(([from, subject, day]) => ({ from, subject, at: at(day) })),
});

describe('mail as the mining reads it', () => {
  test('threads a reply or forward with the message it answers', () => {
    expect(threadOf('Re: Fwd:  RE[2]: Quote 1 ')).toBe('quote 1');
    expect(threadOf('Fw: AW: Repair')).toBe('repair');
    expect(threadOf('Rebate offer')).toBe('rebate offer');
  });

  test('reads received and sent mail into one inbox, with recipients and copies', () => {
    const mail = mailOf(persona());
    expect(mail).toHaveLength(6);
    expect(new Set(mail.map((message) => message.inbox))).toEqual(
      new Set(['ana@acme.example'])
    );
    expect(
      mail.find((message) => message.subject === 'Fwd: Repair 1')?.thread
    ).toBe('repair 1');
  });
});

describe('scoring a mined rule against the streams key', () => {
  test('a forward agrees only when it goes where the person forwards, in any case', () => {
    const repairs = persona().streamsTruth!.streams[1];
    expect(
      keyAgrees(
        { kind: 'forward', knobs: { forwardTo: 'shop@acme.example' } },
        repairs
      )
    ).toBe(true);
    expect(
      keyAgrees(
        { kind: 'forward', knobs: { forwardTo: 'other@acme.example' } },
        repairs
      )
    ).toBe(false);
    expect(
      keyAgrees({ kind: 'reply', knobs: {} }, stream('old', undefined))
    ).toBeUndefined();
  });

  test('a reply rule on mixed mail agrees on the stream answered and meets a need only when most fires are in it', () => {
    const answered = scoreRule(
      rule('reply', {}, [
        ['buyer@client.example', 'Quote 1', 1],
        ['buyer@client.example', 'Quote 2', 2],
        ['buyer@client.example', 'Repair 1', 3],
      ]),
      persona()
    );
    expect(answered).toEqual({
      fires: 3,
      keyed: 3,
      keyAgreed: 2,
      needs: ['answer-quotes'],
    });

    const mostlyRepairs = scoreRule(
      rule('reply', {}, [
        ['buyer@client.example', 'Quote 1', 1],
        ['buyer@client.example', 'Repair 1', 3],
        ['buyer@client.example', 'Repair 1', 3],
      ]),
      persona()
    );
    expect(mostlyRepairs.needs).toEqual([]);
  });

  test('a label rule meets a catalog need of its kind', () => {
    const score = scoreRule(
      rule('label', { label: 'Reading' }, [
        ['news@letters.example', 'Weekly', 4],
      ]),
      persona()
    );
    expect(score).toEqual({
      fires: 1,
      keyed: 1,
      keyAgreed: 1,
      needs: ['file-reading'],
    });
  });
});

describe('specificity', () => {
  test("names the person's own labels, senders and destinations, never system labels or their own address", () => {
    const terms = ownTerms(persona());
    expect(terms.has('repairs')).toBe(true);
    expect(terms.has('client.example')).toBe(true);
    expect(terms.has('shop@acme.example')).toBe(true);
    expect(terms.has('inbox')).toBe(false);
    expect(terms.has('ana@acme.example')).toBe(false);
    expect(
      namesOwn({ senders: 'client.example', label: 'Repairs' }, terms)
    ).toBe(true);
    expect(namesOwn({ style: 'short and friendly' }, terms)).toBe(false);
  });

  test('a card is unique when no other person has one that reads the same', () => {
    const cards = [
      { person: 'ana', signature: 'inbox\n{}' },
      { person: 'bo', signature: 'inbox\n{}' },
      { person: 'ana', signature: 'label\n{"label":"Repairs"}' },
    ];
    expect(unique(cards)).toEqual([cards[2]]);
  });
});
