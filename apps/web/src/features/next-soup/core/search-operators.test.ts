import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { EntityData } from '@entity';
import { describe, expect, it } from 'vitest';
import type { SearchIndexId } from './search-filters';
import {
  asSearched,
  isUnfinishedSearchOperator,
  leavesOutName,
  leavesOutRow,
  readSearchOperators,
  SEARCH_OPERATOR_TYPES,
  type SearchOperatorKnownNames,
  type SearchOperatorScope,
  type SearchOperatorType,
  searchBindingsIn,
  searchedWords,
  searchOperatorIndexes,
  searchOperatorPersonNames,
  searchOperatorSpans,
  searchOperatorsApart,
  searchQueryParts,
  searchTypeToken,
  splitOperatorTerms,
  splitSearchTerms,
  withOrsBetween,
} from './search-operators';

type TypedQuery = {
  typed: string;
  operators: number;
  /** The kinds the query reaches, by the names `type:` gives them. */
  kinds?: SearchOperatorType[];
  /** The words left to search for. */
  terms?: string[];
};

// The search service's tests read the same cases, so the field reads exactly
// the operators the service reads.
const repositoryRoot = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../../../../..'
);
const TYPED_QUERIES: TypedQuery[] = JSON.parse(
  readFileSync(
    resolve(
      repositoryRoot,
      'crates/search/search_service/inbound/src/api/search/search_operators/typed_operators.json'
    ),
    'utf8'
  )
);

/** The Search view's type for each kind `type:` names. */
const TYPE_INDEX: Record<SearchOperatorType, SearchIndexId> = {
  task: 'task',
  doc: 'document-or-file',
  email: 'email',
  channel: 'channels',
  call: 'calls',
  folder: 'folders',
  agent: 'agent',
  calendar: 'calendar',
};

const read = (query: string, reachesChannels = true) =>
  readSearchOperators(splitOperatorTerms(query), reachesChannels);

describe('readSearchOperators', () => {
  it.each(TYPED_QUERIES)(
    '$typed: $operators',
    ({ typed, operators, kinds, terms }) => {
      const query = read(typed);
      expect(query.operators).toBe(operators);
      if (kinds)
        expect(searchOperatorIndexes(query)).toEqual(
          SEARCH_OPERATOR_TYPES.filter((type) => kinds.includes(type)).map(
            (type) => TYPE_INDEX[type]
          )
        );
      if (terms) expect(query.terms.map(asSearched)).toEqual(terms);
    }
  );

  it('leaves the words around operators in order, dropping every OR', () => {
    expect(read('launch type:task OR notes tag:a OR').terms).toEqual([
      'launch',
      'notes',
    ]);
    expect(read('tea OR coffee').terms).toEqual(['tea', 'coffee']);
    expect(read('or').terms).toEqual(['or']);
  });

  it('joins values with OR and keeps repeated operators apart', () => {
    const joined = read('tag:finance OR tag:legal');
    expect(joined.groups).toHaveLength(1);
    expect(joined.groups[0]?.values).toEqual([
      { kind: 'name', name: 'finance' },
      { kind: 'name', name: 'legal' },
    ]);
    expect(read('tag:finance tag:legal').groups).toHaveLength(2);
  });

  it('reads a person as me or the user an address names', () => {
    expect(read('assignee:me').groups[0]?.values).toEqual([
      { kind: 'person', person: { me: true } },
    ]);
    expect(read('author:Ana@Example.com').groups[0]?.values).toEqual([
      {
        kind: 'person',
        person: { me: false, userId: 'macro|ana@example.com' },
      },
    ]);
  });

  it('reads from: as who sent it on every kind with a sender', () => {
    const sender = read('from:Ana@Example.com in:#launch test');
    expect(sender.groups.map((group) => group.name)).toEqual(['from', 'in']);
    expect(sender.terms).toEqual(['test']);
    expect(searchOperatorIndexes(read('from:me launch'))).toEqual([
      'email',
      'channels',
      'calls',
      'calendar',
    ]);
    expect(searchOperatorIndexes(sender)).toEqual(['channels', 'calls']);
    expect(
      searchOperatorIndexes(read('from:me OR from:bo@example.com launch')),
      'mail from either of two senders by address'
    ).toEqual(['email', 'channels', 'calls', 'calendar']);
    expect(
      searchOperatorIndexes(read('from:ana OR from:me launch')),
      'mail meets a name by its text, one sender each'
    ).toEqual(['channels', 'calls', 'calendar']);
    const eitherMail = read('type:email from:bo@example.com OR from:me launch');
    expect(eitherMail.groups.map((group) => group.name)).toEqual([
      'type',
      'from',
    ]);
    expect(eitherMail.terms).toEqual(['launch']);
    expect(searchOperatorIndexes(eitherMail)).toEqual(['email']);
    expect(
      read('type:email from:ana OR from:me launch').terms,
      'Mail’s operators read each sender'
    ).toEqual(['from:ana', 'from:me', 'launch']);
    expect(
      read('from:ana launch').terms,
      'a name names the people it names'
    ).not.toContain('from:ana');
    expect(read('type:email from:me launch').terms).toContain('from:me');
    expect(read('type:email -from:me launch').terms).toContain('-from:me');
    expect(read('from:me launch', false).terms).toContain('from:me');
  });

  it('reads from: and author: beside a calendar type as the event’s organizer', () => {
    for (const typed of [
      'type:calendar from:me',
      'type:meeting from:ana@example.com',
      'author:me type:event',
      'type:events author:ana',
    ]) {
      const query = read(typed);
      expect(query.operators, typed).toBe(2);
      expect(query.terms, typed).toEqual([]);
      expect(searchOperatorIndexes(query), typed).toEqual(['calendar']);
    }
    expect(
      searchOperatorIndexes(read('type:meeting OR type:task author:me')),
      'a creator on tasks, an organizer on events'
    ).toEqual(['task', 'calendar']);
    expect(
      searchOperatorIndexes(read('author:me launch')),
      'with no type, author: still means a task’s creator'
    ).toEqual(['task']);
    expect(read('type:calendar in:launch', false).terms).toEqual(['in:launch']);
    expect(read('type:calendar from:me', false).terms).toEqual(['from:me']);
  });

  it('reads in: without a # as the channel and the Mail label of that name', () => {
    const named = read('in:Roadmap test');
    expect(named.groups[0]?.values).toEqual([
      { kind: 'channel-or-label', name: 'Roadmap' },
    ]);
    expect(searchOperatorIndexes(named)).toEqual([
      'email',
      'channels',
      'calls',
    ]);
    for (const view of ['in:inbox', 'in:sent', 'in:focus'])
      expect(read(`${view} lunch`).terms, view).toContain(view);
    expect(read('in:travel lunch', false).terms).toContain('in:travel');
    expect(read('type:email in:travel lunch').terms).toContain('in:travel');
  });

  it('leaves in:# to Mail where the search or its other operators reach no channel', () => {
    expect(read('in:#travel lunch', false).terms).toContain('in:#travel');
    expect(read('type:email in:#travel lunch').terms).toContain('in:#travel');
    expect(read('inbox:ana@example.com in:#travel').terms).toContain(
      'in:#travel'
    );
    expect(read('in:#launch notes').terms).toEqual(['notes']);
  });
});

describe('splitSearchTerms', () => {
  it('splits by whitespace outside quotes and drops the quotes', () => {
    expect(
      splitSearchTerms('tag:"team offsite"  in:#“q3 launch” notes')
    ).toEqual(['tag:team offsite', 'in:#q3 launch', 'notes']);
  });
});

describe('splitOperatorTerms', () => {
  it.each([
    ['cloudflare "OR" webhook', ['cloudflare', '"OR"', 'webhook']],
    ['cloudflare “or” webhook', ['cloudflare', '"or"', 'webhook']],
    ['tea OR coffee', ['tea', 'OR', 'coffee']],
    ['"tea or coffee"', ['"tea or coffee"']],
    ['"orange"', ['"orange"']],
    ['launch "from:me"', ['launch', '"from:me"']],
    ['launch “from:me”', ['launch', '"from:me"']],
    ['"type:doc" launch', ['"type:doc"', 'launch']],
    ['launch "-plan"', ['launch', '"-plan"']],
    ['from:"Ana Lima"', ['from:Ana Lima']],
    ['-"team lunch"', ['-team lunch']],
  ])('keeps a term typed in quotes quoted in %s', (text, terms) => {
    expect(splitOperatorTerms(text)).toEqual(terms);
  });

  it('leaves every other reader the word without its quotes', () => {
    expect(splitSearchTerms('cloudflare "OR" webhook')).toEqual([
      'cloudflare',
      'OR',
      'webhook',
    ]);
  });
});

describe('withOrsBetween', () => {
  it.each([
    [
      ['more', 'or', 'less'],
      ['more', 'less'],
      ['more', 'or', 'less'],
    ],
    [
      ['from:me', 'sooner', 'OR', 'later'],
      ['sooner', 'later'],
      ['sooner', 'OR', 'later'],
    ],
    [
      ['tea', 'from:me', 'OR', 'from:ana', 'coffee'],
      ['tea', 'coffee'],
      ['tea', 'coffee'],
    ],
    [['or', 'tea', 'or'], ['tea'], ['tea']],
    [['launch'], ['launc'], ['launc']],
    [
      ['more', '-', 'or', 'less'],
      ['more', 'less'],
      ['more', 'or', 'less'],
    ],
    [
      ['tea', 'OR', '"OR"'],
      ['tea', 'OR'],
      ['tea', 'OR', 'OR'],
    ],
    [
      ['OR', '"OR"', 'tea'],
      ['OR', 'tea'],
      ['OR', 'tea'],
    ],
  ])(
    'puts back into %j, read as %j, the ORs between words: %j',
    (typed, terms, words) => {
      expect(withOrsBetween(typed, terms)).toEqual(words);
    }
  );
});

describe('searchedWords', () => {
  it.each([
    ['type:email -from:pat@example.com OR -from:me workers', ['workers']],
    ['type:email from:ana or from:me workers', ['workers']],
    ['is:unread in:inbox -label:travel workers', ['workers']],
    ['jsmith OR pat', ['jsmith', 'pat']],
    ['label:travel or label:receipts workers', ['workers']],
    ['or', ['or']],
    ['OR -draft', ['OR']],
    ['-label:travel OR -label:receipts', []],
    ['workers & pages - notes', ['workers', 'pages', 'notes']],
    ['workers -draft "and pages"', ['workers', 'and pages']],
    ['cloudflare "OR" webhook', ['cloudflare', 'OR', 'webhook']],
    ['"or" surgery', ['or', 'surgery']],
    ['type:doc “OR”', ['OR']],
  ])('reads %s as looking for %j', (query, words) => {
    expect(searchedWords(query)).toEqual(words);
  });
});

describe('searchOperatorsApart', () => {
  it.each([
    ['from:me assignee:me', ['from:me', 'assignee:me']],
    ['-from:me -assignee:me budget', ['-from:me', '-assignee:me']],
    [
      'status:open from:ana@example.com',
      ['status:open', 'from:ana@example.com'],
    ],
    ['assignee:me in:#launch', ['assignee:me', 'in:#launch']],
    ['type:task status:missed', ['type:task', 'status:missed']],
    ['type:task from:me', ['type:task', 'from:me']],
    ['type:calendar in:launch', ['type:calendar', 'in:launch']],
    ['type:doc -from:me launch', ['type:doc', '-from:me']],
  ])('names the two operators of %s that share no kind', (query, apart) => {
    expect(searchOperatorsApart(read(query))).toEqual(apart);
  });

  it.each([
    [
      'status:open OR status:missed from:me author:me',
      ['status:open OR status:missed from:me', 'author:me'],
    ],
    [
      'type:task OR type:call from:me author:me',
      ['type:task OR type:call from:me', 'author:me'],
    ],
    [
      'tag:finance status:open OR status:missed from:me author:me',
      ['status:open OR status:missed from:me', 'author:me'],
    ],
    [
      'author:me tag:x from:me status:open OR status:missed',
      ['author:me from:me', 'status:open OR status:missed'],
    ],
  ])(
    'names the operator of %s that leaves the others no kind',
    (query, apart) => {
      expect(searchOperatorsApart(read(query))).toEqual(apart);
    }
  );

  it.each([
    'from:me author:me',
    '-from:me -author:me',
    'author:me',
    'from:me tag:finance',
    'type:email from:me',
  ])('names none while %s finds some kind', (query) => {
    expect(searchOperatorsApart(read(query))).toBeUndefined();
  });
});

describe('searchOperatorIndexes', () => {
  it('names the types the operators leave', () => {
    expect(searchOperatorIndexes(read('status:in_progress launch'))).toEqual([
      'task',
    ]);
    expect(searchOperatorIndexes(read('type:doc author:me launch'))).toEqual([
      'document-or-file',
    ]);
    expect(
      searchOperatorIndexes(read('type:channel OR type:call from:me launch'))
    ).toEqual(['channels', 'calls']);
    expect(searchOperatorIndexes(read('tag:finance launch'))).not.toContain(
      'channels'
    );
    expect(
      searchOperatorIndexes(read('type:task type:email')),
      'an item has one type, so repeated types are alternatives'
    ).toEqual(['task', 'email']);
  });
});

describe('a term typed in quotes', () => {
  it('is text to find, never drawn or read as an operator', () => {
    for (const text of [
      'launch "from:me"',
      'launch “from:me”',
      '"type:doc" launch',
      '"tag:finance" launch',
    ]) {
      const parts = searchQueryParts(text);

      expect(searchOperatorSpans(text), text).toEqual([]);
      expect(parts.read.operators, text).toBe(0);
      expect(parts.serviceText, text).toBe(text);
    }
    expect(searchOperatorSpans('"plan" plan')).toEqual([]);
    expect(searchOperatorSpans('type:doc "is:unread" is:unread')).toEqual([
      { start: 0, end: 8 },
    ]);
    expect(
      searchQueryParts('launch status:in "progress"').serviceText,
      'a quoted word continues no status'
    ).toBe('launch "progress"');
    expect(searchQueryParts('"type:doc" launch').read.terms).toEqual([
      'type:doc',
      'launch',
    ]);
    expect(searchedWords('launch "from:me"')).toEqual(['launch', 'from:me']);
  });

  it('leaves nothing out after a quoted minus', () => {
    const beside = searchQueryParts('launch "-plan"');

    expect(beside.leftOutWords).toEqual([]);
    expect(beside.read.terms).toEqual(['launch', '-plan']);

    const alone = searchQueryParts('"-plan"');

    expect(alone.waitsForWord).toBe(false);
    expect(alone.serviceText).toBe('"-plan"');
    expect(searchedWords('"-plan"')).toEqual(['-plan']);
  });

  it('keeps an operator’s quoted value and a quoted phrase a minus leaves out', () => {
    expect(searchOperatorSpans('from:"Ana Lima" launch')).toEqual([
      { start: 0, end: 15 },
    ]);
    expect(searchQueryParts('launch -"team lunch"').leftOutWords).toEqual([
      'team lunch',
    ]);
  });
});

describe('a quoted OR', () => {
  it('is sent and matched in names as the word, never drawn', () => {
    const text = 'cloudflare "OR" webhook';
    const parts = searchQueryParts(text);

    expect(parts.read.terms).toEqual(['cloudflare', 'OR', 'webhook']);
    expect(parts.serviceText).toBe(text);
    expect(parts.nameServiceText).toBe(text);
    expect(searchOperatorSpans(text)).toEqual([]);
  });

  it('leaves out of names only the OR that joins', () => {
    expect(searchQueryParts('tea OR coffee "OR"').nameServiceText).toBe(
      'tea coffee "OR"'
    );
  });

  it('joins no two operators', () => {
    const parts = searchQueryParts('tag:finance "OR" tag:legal');

    expect(parts.read.groups.map((group) => group.terms)).toEqual([
      ['tag:finance'],
      ['tag:legal'],
    ]);
    expect(parts.read.terms).toEqual(['OR']);
  });
});

describe('searchQueryParts', () => {
  it('sends the service the query once it has a word, holding back half-typed operators', () => {
    expect(searchQueryParts('launch status:').serviceText).toBe('launch');
    expect(searchQueryParts('launch type:ta').serviceText).toBe('launch');
    expect(searchQueryParts('"q3 plan" tag:finance').serviceText).toBe(
      '"q3 plan" tag:finance'
    );
  });

  it('sends nothing when only operators are left, for the view to list', () => {
    const parts = searchQueryParts('assignee:me status:in_progress');
    expect(parts.serviceText).toBe('');
    expect(parts.read.operators).toBe(2);
  });

  it('sends a sender or an in: name alone: the mail it reaches, and a sender’s messages and calls', () => {
    expect(searchQueryParts('from:me').serviceText).toBe('from:me');
    expect(searchQueryParts('in:travel').serviceText).toBe('in:travel');
    expect(searchQueryParts('in:travel').channelNamesAlone).toEqual(['travel']);
    expect(
      searchQueryParts('from:me in:travel').channelNamesAlone,
      'a sender keeps it to mail'
    ).toEqual([]);
    expect(searchQueryParts('type:channel from:me').serviceText).toBe(
      'type:channel from:me'
    );
    expect(searchQueryParts('from:me in:#launch').serviceText).toBe(
      'from:me in:#launch'
    );
    const leftOut = searchQueryParts(
      'type:email -from:ana@example.com OR -from:me'
    );
    expect(
      leftOut.serviceText,
      'mail from neither of two left-out senders'
    ).toBe('type:email -from:ana@example.com OR -from:me');
    expect(leftOut.read.terms).toEqual([]);
    expect(
      searchQueryParts('from:me -draft').waitsForWord,
      'mail is searched by a sender and minus words alone'
    ).toBe(false);
    expect(searchQueryParts('in:#launch -draft').waitsForWord).toBe(true);
    expect(
      searchQueryParts('type:channel from:me -draft').waitsForWord,
      'a sender lists their messages beside minus words too'
    ).toBe(false);
  });

  it('sends an organizer alone: the events they organized', () => {
    for (const text of [
      'type:calendar from:me',
      'type:meeting from:ana@example.com',
      'author:me type:event',
      'type:meeting OR type:email from:me',
    ]) {
      expect(searchQueryParts(text).serviceText, text).toBe(text);
    }
    expect(
      searchQueryParts('type:calendar author:me -standup').waitsForWord,
      'an organizer lists their events beside minus words too'
    ).toBe(false);
    expect(
      searchQueryParts('type:meeting OR type:task author:me').serviceText,
      'a creator alone lists no task, so it waits for a word'
    ).toBe('');
  });

  it('reads a minus before from:, author: or assignee: as leaving out who it names', () => {
    const leftOut = read('-from:me launch');
    expect(leftOut.terms).toEqual(['launch']);
    expect(leftOut.groups).toEqual([
      {
        name: 'from',
        values: [{ kind: 'person', person: { me: true } }],
        terms: ['-from:me'],
        typed: 1,
        exclude: true,
      },
    ]);
    expect(searchOperatorIndexes(leftOut)).toEqual([
      'email',
      'channels',
      'calls',
      'calendar',
    ]);
    expect(
      read('-FROM:me').groups[0]?.exclude,
      'in any case, as the service reads it'
    ).toBe(true);
    expect(
      searchOperatorIndexes(
        read('-from:ana@example.com OR -from:bo@example.com')
      ),
      'mail leaves out each of two senders, as Mail does'
    ).toEqual(['email', 'channels', 'calls', 'calendar']);
    const mixed = read('from:ana@example.com OR -from:bo@example.com');
    expect(
      mixed.groups.map((group) => [group.terms, !!group.exclude]),
      'OR joins no sender to one a minus leaves out'
    ).toEqual([
      [['from:ana@example.com'], false],
      [['-from:bo@example.com'], true],
    ]);
    expect(mixed.terms).toEqual([]);
    expect(searchOperatorIndexes(read('-author:me type:doc'))).toEqual([
      'document-or-file',
    ]);
    expect(searchOperatorIndexes(read('-assignee:me'))).toEqual(['task']);
    for (const typed of [
      '-tag:finance',
      '-status:open',
      '-type:task',
      '--from:me',
    ])
      expect(read(typed).terms, typed).toEqual([typed]);
  });

  it('sends a minus sender or organizer alone, which lists everyone else’s', () => {
    for (const text of [
      '-from:me',
      '-from:me type:calendar',
      'type:channel -from:me',
      'type:call -from:me',
      '-author:me type:event',
    ]) {
      const parts = searchQueryParts(text);
      expect(parts.serviceText, text).toBe(text);
      expect(parts.waitsForWord, text).toBe(false);
    }
    for (const text of ['-author:me type:doc', '-assignee:me type:task']) {
      const parts = searchQueryParts(text);
      expect(parts.serviceText, `${text}: the view lists it`).toBe('');
      expect(parts.waitsForWord, text).toBe(false);
    }
  });

  it('leaves a minus operator still being typed out of the search', () => {
    expect(isUnfinishedSearchOperator('-from:')).toBe(true);
    expect(isUnfinishedSearchOperator('-assignee:ana@')).toBe(true);
    expect(isUnfinishedSearchOperator('-from:me')).toBe(false);
    expect(isUnfinishedSearchOperator('-tag:')).toBe(false);
    expect(searchQueryParts('launch -from:').serviceText).toBe('launch');
  });

  it('needs a word with a letter or digit, as the service drops the rest', () => {
    expect(searchQueryParts('assignee:me -').serviceText).toBe('');
    expect(searchQueryParts('tag:finance 🎉').serviceText).toBe('');
    expect(searchQueryParts('status:in_progress &').serviceText).toBe('');
    expect(searchQueryParts('status:in_progress & launch').serviceText).toBe(
      'status:in_progress & launch'
    );
  });

  it('leaves out the words a minus names and waits for a word beside them', () => {
    const beside = searchQueryParts('budget -draft -"team lunch"');
    expect(beside.serviceText).toBe('budget -draft -"team lunch"');
    expect(beside.nameText).toBe('budget');
    expect(beside.leftOutWords).toEqual(['draft', 'team lunch']);
    expect(beside.waitsForWord).toBe(false);

    expect(searchQueryParts('-draft').waitsForWord).toBe(true);
    expect(searchQueryParts('-draft').nameText).toBe('');
    expect(searchQueryParts('type:doc -draft').waitsForWord).toBe(true);
    // Mail's search runs on the words it leaves out alone.
    expect(searchQueryParts('type:email -draft').waitsForWord).toBe(false);
    expect(searchQueryParts('from:ana -draft').waitsForWord).toBe(false);

    const words = searchQueryParts('e-mail --force');
    expect(words.leftOutWords).toEqual([]);
    expect(words.nameText).toBe('e-mail --force');
    expect(words.waitsForWord).toBe(false);
  });

  it('leaves out a name holding a word a minus names, ignoring case', () => {
    expect(leavesOutName('Budget Draft v2', ['draft'])).toBe(true);
    expect(leavesOutName('Q3 redrafts', ['DRAFT'])).toBe(true);
    expect(leavesOutName('Budget plan', ['draft'])).toBe(false);
    expect(leavesOutName('Budget plan', [])).toBe(false);
  });

  it("leaves out a channel by another member's address a minus word holds", () => {
    const viewer = 'macro|viewer@example.com';
    const channel = (participantIds: string[]): EntityData => ({
      type: 'channel',
      id: 'launch',
      name: 'Launch',
      channelType: 'public',
      participantIds,
      ownerId: viewer,
    });
    const withAna = channel([viewer, 'macro|ana@example.com']);
    expect(leavesOutRow(withAna, ['ana@example.com'], viewer)).toBe(true);
    expect(leavesOutRow(withAna, ['ben@'], viewer)).toBe(false);
    expect(leavesOutRow(withAna, ['viewer@'], viewer)).toBe(false);
    expect(leavesOutRow(withAna, ['launch'], viewer)).toBe(true);
    expect(
      leavesOutRow(channel(['macro|ana@example.com']), ['ana@'], viewer)
    ).toBe(false);
  });

  it('sends bound tokens with the request by id, not in the service’s text', () => {
    const bindings = [
      { token: 'tag:🔥', tags: [{ propertyId: 'tags-1', optionId: 'fire-1' }] },
      { token: 'in:#"Ana Lima"', channelIds: ['dm-ana'] },
    ];
    const parts = searchQueryParts(
      'type:channel in:#"Ana Lima" budget',
      bindings
    );
    expect(parts.serviceText).toBe('type:channel budget');
    expect(parts.bound.groups.map((group) => group.terms)).toEqual([
      ['in:#Ana Lima'],
    ]);

    const alone = searchQueryParts('tag:🔥', bindings);
    expect(alone.serviceText).toBe('');
    expect(alone.read.operators).toBe(1);

    // An `OR` left beside a bound token isn't a word to the service.
    expect(searchQueryParts('budget tag:🔥 OR', bindings).serviceText).toBe(
      'budget'
    );
    expect(searchQueryParts('budget OR tag:🔥', bindings).serviceText).toBe(
      'budget'
    );
    expect(searchQueryParts('OR -draft tag:🔥', bindings).serviceText).toBe(
      '-draft'
    );
    expect(searchQueryParts('OR -draft', bindings).serviceText).toBe(
      'OR -draft'
    );
    const inbox = [{ token: 'inbox:work@example.com', inboxIds: ['inbox-1'] }];
    expect(
      searchQueryParts('OR -draft - inbox:work@example.com', inbox).serviceText
    ).toBe('-draft -');
    expect(
      searchQueryParts('from:me OR from:ana budget tag:🔥', bindings)
        .serviceText
    ).toBe('from:me OR from:ana budget');

    // Edited, a token is read as typed.
    expect(searchQueryParts('in:#"Ana Lim" budget', bindings).serviceText).toBe(
      'in:#"Ana Lim" budget'
    );
  });

  it('leaves bound tags the request can’t hold as one group to the service by name', () => {
    const tag = (name: string) => ({
      token: `tag:${name}`,
      tags: [{ propertyId: 'tags-1', optionId: `${name}-1` }],
    });
    const bindings = [tag('🦋'), tag('legal'), tag('q3')];
    // Two tags that must both hold: one group, sent by id.
    const both = searchQueryParts('budget tag:🦋 tag:legal', bindings);
    expect(both.serviceText).toBe('budget');
    expect(both.bound.groups).toHaveLength(2);
    // An OR group beside another tag: the service reads them as typed.
    const mixed = searchQueryParts(
      'budget tag:🦋 OR tag:legal tag:q3',
      bindings
    );
    expect(mixed.serviceText).toBe('budget tag:🦋 OR tag:legal tag:q3');
    // A word's own OR stays with its words.
    expect(
      searchQueryParts('black OR white tag:🦋 OR tag:legal', bindings)
        .serviceText
    ).toBe('black OR white');
    expect(mixed.bound.groups).toEqual([]);
    // Other bound tokens still go by id.
    const channel = { token: 'in:#launch', channelIds: ['launch-1'] };
    const withChannel = searchQueryParts(
      'budget tag:🦋 OR tag:legal tag:q3 in:#launch',
      [...bindings, channel]
    );
    expect(withChannel.serviceText).toBe('budget tag:🦋 OR tag:legal tag:q3');
    expect(withChannel.bound.groups.map((group) => group.name)).toEqual(['in']);
    // Two same-named tags picked from different tag sets are alternatives.
    const twoLegal = [
      tag('legal'),
      {
        token: 'tag:legal',
        tags: [{ propertyId: 'tags-2', optionId: 'legal-2' }],
      },
      tag('q3'),
    ];
    const sameName = searchQueryParts('budget tag:legal tag:q3', twoLegal);
    expect(sameName.serviceText).toBe('budget tag:legal tag:q3');
    expect(sameName.bound.groups).toEqual([]);
  });

  it('reads Mail’s operators as words where email isn’t searched', () => {
    expect(searchQueryParts('type:task newer_than:2 roadmap').serviceText).toBe(
      'type:task newer_than:2 roadmap'
    );
    expect(searchQueryParts('newer_than:2 roadmap').serviceText).toBe(
      'roadmap'
    );
    expect(searchQueryParts('type:task subject:roadmap').nameText).toBe(
      'subject:roadmap'
    );
  });

  it('reads two bindings of one token as the ids of both', () => {
    const parts = searchQueryParts('tag:work', [
      {
        token: 'tag:work',
        tags: [{ propertyId: 'set-1', optionId: 'work-1' }],
      },
      {
        token: 'tag:work',
        tags: [{ propertyId: 'set-2', optionId: 'work-2' }],
      },
    ]);
    expect(parts.read.groups[0]?.values).toEqual([
      {
        kind: 'tags',
        tags: [
          { propertyId: 'set-1', optionId: 'work-1' },
          { propertyId: 'set-2', optionId: 'work-2' },
        ],
      },
    ]);
  });

  it('keeps only the bindings whose token is still in the text', () => {
    const bindings = [
      { token: 'tag:🔥', tags: [{ propertyId: 'tags-1', optionId: 'fire-1' }] },
      { token: 'in:#"Ana Lima"', channelIds: ['dm-ana'] },
    ];
    expect(searchBindingsIn('in:#"Ana Lima" budget', bindings)).toEqual([
      bindings[1],
    ]);
    expect(searchBindingsIn('', bindings)).toEqual([]);
  });

  it('keeps email operators for the service, which reads them alone', () => {
    expect(searchQueryParts('is:unread').serviceText).toBe('is:unread');
  });

  it('matches names with the words beside type: alone', () => {
    expect(searchQueryParts('type:task launch').nameText).toBe('launch');
    expect(searchQueryParts('status:in_progress launch').nameText).toBe('');
    expect(searchQueryParts('subject:lunch notes').nameText).toBe('');
  });
});

describe('OR beside a repeated operator', () => {
  const groups = (text: string) =>
    readSearchOperators(splitSearchTerms(text), true).groups.map((group) => [
      group.name,
      group.values.length,
    ]);

  it('reads the operators beside it as typed', () => {
    expect(groups('type:task tag:a type:doc OR tag:b budget')).toEqual([
      ['type', 2],
      ['tag', 1],
      ['tag', 1],
    ]);
    expect(groups('type:task tag:a type:doc OR type:email budget')).toEqual([
      ['type', 3],
      ['tag', 1],
    ]);
    expect(
      readSearchOperators(
        splitSearchTerms('type:task budget OR type:doc'),
        true
      ).terms
    ).toEqual(['budget']);
  });
});

describe('status names in the field', () => {
  const status = (text: string) =>
    searchQueryParts(text).read.groups.flatMap((group) =>
      group.name === 'status' ? group.values : []
    );

  it.each([
    ['status:in progress budget', 'in_progress'],
    ['status:In Review budget', 'in_review'],
    ['status:not started budget', 'not_started'],
  ])('reads %s across its words', (text, id) => {
    expect(status(text)).toEqual([{ kind: 'task-status', status: id }]);
    expect(searchQueryParts(text).read.terms).toEqual(['budget']);
    expect(
      searchOperatorSpans(text, []).map(({ start, end }) =>
        text.slice(start, end)
      )
    ).toEqual([text.slice(0, text.lastIndexOf(' '))]);
  });

  it.each([
    ['status:to do budget', ['unstarted']],
    ['status:done budget', ['completed']],
    ['status:open budget', ['backlog', 'unstarted', 'started', 'in_review']],
  ] as const)('retains semantic category intent for %s', (text, categories) => {
    expect(status(text)).toEqual(
      categories.map((category) => ({ kind: 'task-status-category', category }))
    );
    expect(searchQueryParts(text).read.terms).toEqual(['budget']);
  });

  it('leaves out a status still being typed', () => {
    expect(searchQueryParts('status:in').read.operators).toBe(0);
    expect(searchQueryParts('budget status:in').serviceText).toBe('budget');
  });

  it('reads a name only a plain object holds as words', () => {
    for (const text of ['status:constructor x', 'status:__proto__ x']) {
      expect(searchQueryParts(text).read.terms).toHaveLength(2);
    }
  });
});

describe('isUnfinishedSearchOperator', () => {
  it.each([
    ['status:', true],
    ['type:ta', true],
    ['in:#', true],
    ['assignee:ana@', true],
    ['author:an', false],
    ['inbox:ana@', true],
    ['assignee:me', false],
    ['assignee:ana@example', true],
    ['from:ana', false],
    ['tag:fin', false],
    ['type:tasks', false],
    ['type:docu', true],
    ['status:ope', true],
    ['launch', false],
  ])('%s: %s', (term, unfinished) => {
    expect(isUnfinishedSearchOperator(term)).toBe(unfinished);
  });
});

describe('searchOperatorSpans', () => {
  const drawn = (text: string) =>
    searchOperatorSpans(text).map(({ start, end }) => text.slice(start, end));

  it('marks whole operators, the service’s and Mail’s', () => {
    expect(drawn('launch type:task tag:"q3 plan"')).toEqual([
      'type:task',
      'tag:"q3 plan"',
    ]);
    expect(drawn('launch is:unread from:ana')).toEqual([
      'is:unread',
      'from:ana',
    ]);
    expect(drawn('tag:finance OR tag:legal')).toEqual([
      'tag:finance',
      'tag:legal',
    ]);
  });

  it('draws a bound token as an operator', () => {
    // A tag named with ASCII punctuation alone reads as a word when typed.
    const bindings = [
      { token: 'tag:--', tags: [{ propertyId: 'tags-1', optionId: 'dash-1' }] },
    ];
    expect(
      searchOperatorSpans('launch tag:--', bindings).map(({ start, end }) =>
        'launch tag:--'.slice(start, end)
      )
    ).toEqual(['tag:--']);
    expect(drawn('launch tag:--')).toEqual([]);
  });

  it('reads a tag or channel named by an emoji alone', () => {
    expect(drawn('launch tag:🔥 in:#🚀')).toEqual(['tag:🔥', 'in:#🚀']);
    expect(drawn('launch tag:- in:#-')).toEqual([]);
  });

  it('draws an operator the rest of the query lets it be', () => {
    expect(drawn('type:channel from:me roadmap')).toEqual([
      'type:channel',
      'from:me',
    ]);
  });

  it('draws from: and author: beside a calendar type', () => {
    expect(drawn('type:meeting from:me')).toEqual(['type:meeting', 'from:me']);
    expect(drawn('author:me type:event standup')).toEqual([
      'author:me',
      'type:event',
    ]);
    expect(drawn('-from:me type:calendar')).toEqual([
      '-from:me',
      'type:calendar',
    ]);
    expect(drawn('-FROM:me sync')).toEqual(['-FROM:me']);
    expect(drawn('-author:me type:doc')).toEqual(['-author:me', 'type:doc']);
    expect(drawn('-assignee:ana@example.com type:task')).toEqual([
      '-assignee:ana@example.com',
      'type:task',
    ]);
    expect(drawn('-tag:finance -status:open launch')).toEqual([]);
  });

  it('leaves Mail’s operators plain where email isn’t searched', () => {
    expect(drawn('type:task is:unread')).toEqual(['type:task']);
  });

  it('leaves words, invalid values and half-typed operators plain', () => {
    expect(drawn('type:tsk status: assignee:ana@ launch')).toEqual([]);
  });

  it('draws the names type: takes beside its kinds, and file types', () => {
    expect(drawn('type:tasks type:PDFs launch')).toEqual([
      'type:tasks',
      'type:PDFs',
    ]);
  });
});

describe('a field that searches channel messages only', () => {
  const CHANNELS: SearchOperatorScope = {
    kinds: ['channel'],
    operators: ['from'],
  };
  const drawn = (text: string, scope?: SearchOperatorScope) =>
    searchOperatorSpans(text, [], scope).map(({ start, end }) =>
      text.slice(start, end)
    );

  it('reads from: as their sender, as the Search view does', () => {
    const scoped = readSearchOperators(
      splitSearchTerms('from:me launch'),
      true,
      [],
      CHANNELS
    );
    expect(scoped.groups.map((group) => group.name)).toEqual(['from']);
    expect(scoped.terms).toEqual(['launch']);
    const minus = readSearchOperators(
      splitSearchTerms('-from:me launch'),
      true,
      [],
      CHANNELS
    );
    expect(minus.groups, 'find in a channel leaves out no sender').toEqual([]);
    expect(minus.terms).toEqual(['-from:me', 'launch']);
    expect(drawn('-from:me launch', CHANNELS)).toEqual([]);
    expect(read('type:channel from:me launch').groups).toHaveLength(2);
    expect(read('from:me launch').groups.map((group) => group.name)).toEqual([
      'from',
    ]);
  });

  it('searches only channels, reading an operator it can’t apply as a word', () => {
    const parts = (text: string) => searchQueryParts(text, [], CHANNELS).read;
    expect(searchOperatorIndexes(parts('launch'))).toEqual(['channels']);
    expect(searchOperatorIndexes(parts('type:channel from:me'))).toEqual([
      'channels',
    ]);
    for (const text of ['status:completed launch', 'type:doc', 'tag:finance']) {
      expect(searchOperatorIndexes(parts(text))).toEqual(['channels']);
      expect(parts(text).groups).toEqual([]);
      expect(drawn(text, CHANNELS)).toEqual([]);
    }
    expect(drawn('type:channel from:me status:done', CHANNELS)).toEqual([
      'type:channel',
      'from:me',
    ]);
  });

  it('draws a person by address and a bare name as the Search view does', () => {
    expect(drawn('from:ana@example.com launch', CHANNELS)).toEqual([
      'from:ana@example.com',
    ]);
    expect(drawn('"from:me" launch', CHANNELS)).toEqual([]);
    expect(drawn('from:ana launch', CHANNELS)).toEqual(['from:ana']);
    expect(drawn('type:channel from:ana launch')).toEqual([
      'type:channel',
      'from:ana',
    ]);
    expect(drawn('from:ana launch')).toEqual(['from:ana']);
  });
});

describe('a tag or channel named across words', () => {
  const KNOWN: SearchOperatorKnownNames = (operator, name) =>
    operator === 'tag'
      ? ['big man', 'q3 plan', 'q3 plan review'].includes(name.toLowerCase())
      : name.toLowerCase() === 'gab test3';
  const drawn = (text: string) =>
    searchOperatorSpans(text, [], undefined, KNOWN).map(({ start, end }) =>
      text.slice(start, end)
    );

  it('reads a known name whole, draws it whole and sends it quoted', () => {
    const parts = searchQueryParts('tag:big man budget', [], undefined, KNOWN);
    expect(parts.read.groups[0]?.values).toEqual([
      { kind: 'name', name: 'big man' },
    ]);
    expect(parts.read.terms).toEqual(['budget']);
    expect(parts.serviceText).toBe('tag:"big man" budget');
    expect(drawn('tag:big man budget')).toEqual(['tag:big man']);
    expect(
      searchQueryParts('in:#Gab Test3 launch', [], undefined, KNOWN).serviceText
    ).toBe('in:#"Gab Test3" launch');
  });

  it('takes the longest name it knows', () => {
    expect(
      searchQueryParts('tag:q3 plan review notes', [], undefined, KNOWN).read
        .groups[0]?.values
    ).toEqual([{ kind: 'name', name: 'q3 plan review' }]);
  });

  it('reads as typed a name it does not know, or knows only through the lookup still loading', () => {
    const parts = searchQueryParts('tag:big boat', [], undefined, KNOWN);
    expect(parts.read.terms).toEqual(['boat']);
    expect(searchQueryParts('tag:big man').read.terms).toEqual(['man']);
  });

  it('joins no OR', () => {
    const known: SearchOperatorKnownNames = (operator, name) =>
      operator === 'tag' && ['sales or', 'sales'].includes(name.toLowerCase());
    const parts = searchQueryParts(
      'tag:Sales OR tag:Legal budget',
      [],
      undefined,
      known
    );
    expect(parts.read.groups).toHaveLength(1);
    expect(parts.read.groups[0]?.values).toHaveLength(2);
  });

  it('joins no token picked by id', () => {
    const bindings = [
      { token: 'tag:big', tags: [{ propertyId: 'tags-1', optionId: 'big-1' }] },
    ];
    const parts = searchQueryParts('tag:big man', bindings, undefined, KNOWN);
    expect(parts.bound.groups[0]?.values).toEqual([
      { kind: 'tags', tags: [{ propertyId: 'tags-1', optionId: 'big-1' }] },
    ]);
    expect(parts.read.terms).toEqual(['man']);
  });

  it('joins no quoted word, operator or in: without a #', () => {
    expect(
      searchQueryParts('tag:big "man"', [], undefined, KNOWN).read.terms
    ).toEqual(['man']);
    expect(
      searchQueryParts('tag:q3 tag:plan', [], undefined, KNOWN).read.groups
    ).toHaveLength(2);
    expect(
      searchQueryParts('in:gab test3', [], undefined, KNOWN).read.terms
    ).toEqual(['test3']);
  });
});

describe('searchOperatorPersonNames', () => {
  it('lists the people operators alone name by name, each once, as many as the service resolves', () => {
    expect(
      searchOperatorPersonNames(
        'assignee:Ana assignee:me author:"Bo Chen" assignee:ana@example.com assignee:ANA'
      )
    ).toEqual(['ana', 'bo chen']);
    expect(
      searchOperatorPersonNames(
        'assignee:a OR assignee:b OR assignee:c OR assignee:d OR assignee:e OR assignee:f'
      )
    ).toEqual(['a', 'b', 'c', 'd', 'e']);
  });

  it('asks about none for a sender alone, which the service lists', () => {
    expect(searchOperatorPersonNames('from:ana')).toEqual([]);
    expect(searchOperatorPersonNames('type:channel from:ana')).toEqual([]);
  });

  it('asks about none beside a word, which the service resolves itself', () => {
    expect(searchOperatorPersonNames('assignee:ana budget')).toEqual([]);
    expect(
      searchOperatorPersonNames('assignee:ana from:me'),
      'operators that share no kind of item list nothing'
    ).toEqual([]);
    expect(searchOperatorPersonNames('type:task from:ana')).toEqual([]);
  });

  it('reads a tag named across words whole, as the filters do', () => {
    const known = (operator: 'tag' | 'in', name: string) =>
      operator === 'tag' && name.toLowerCase() === 'team offsite';
    expect(
      searchOperatorPersonNames('assignee:ana tag:team offsite', known)
    ).toEqual(['ana']);
    expect(searchOperatorPersonNames('assignee:ana tag:team offsite')).toEqual(
      []
    );
  });
});

describe('searchTypeToken', () => {
  it('names each Search type by the type: token that reads back as it', () => {
    const types: SearchIndexId[] = [
      'document-or-file',
      'task',
      'email',
      'channels',
      'calls',
      'folders',
      'agent',
      'calendar',
    ];
    for (const type of types) {
      const token = searchTypeToken(type);
      expect(token).toBeDefined();
      expect(searchOperatorIndexes(read(`${token} launch`))).toEqual([type]);
    }
    expect(searchTypeToken('document-or-file')).toBe('type:doc');
    // Two of them read as alternatives, as typed search reads them.
    expect(
      searchOperatorIndexes(read('type:doc type:task launch')).sort()
    ).toEqual(['document-or-file', 'task']);
  });
});
