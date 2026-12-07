import { describe, expect, it } from 'vitest';
import type { Recipient } from './recipients';
import {
  searchDraftText,
  searchHeldIn,
  searchNeedsWord,
  unresolvedSearchPeople,
} from './search';

const JULIA: Recipient = {
  id: 'macro|julia@example.com',
  label: 'Julia Jones',
  email: 'julia@example.com',
  kind: 'user',
};
const SALES: Recipient = {
  id: 'sales-channel',
  label: 'sales',
  kind: 'channel',
};

const lookups = {
  people: [JULIA],
  channels: [SALES],
  inboxes: [],
  names: {
    userId: 'macro|viewer@example.com',
    tag: () => undefined,
    channel: (id: string) => (id === SALES.id ? SALES.label : undefined),
    inbox: () => undefined,
  },
};

const filters = (value: object) =>
  JSON.stringify({
    type: 'channels',
    channels: { in: [], from: [] },
    ...value,
  });

const taskFilters = (task: object) =>
  JSON.stringify({
    type: 'task',
    task: { status: [], priority: [], assignees: [], createdBy: [], ...task },
  });

describe('searchDraftText', () => {
  it('writes the extracted filters as operators before the words', () => {
    const draft = searchDraftText(
      {
        query: 'budget',
        searchFilters: filters({
          channels: { in: ['sales'], from: ['Julia Jones'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    expect(draft.text).toBe(
      'type:channel in:#sales from:julia@example.com budget'
    );
    // The channel stays bound to the id picked.
    expect(draft.bindings).toEqual([
      { token: 'in:#sales', channelIds: ['sales-channel'] },
    ]);
    expect(draft.unresolved).toEqual([]);
  });

  it('writes a document author and a task assigned to the viewer as Search reads them', () => {
    const task = { status: [], priority: [], assignees: [], createdBy: [] };
    const doc = searchDraftText(
      {
        query: 'frogs',
        searchFilters: JSON.stringify({
          type: 'document-or-file',
          task: { ...task, createdBy: ['Julia Jones'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    expect(doc.text).toBe('type:doc author:julia@example.com frogs');
    expect(doc.unresolved).toEqual([]);
    const mine = searchDraftText(
      {
        query: '',
        searchFilters: JSON.stringify({
          type: 'task',
          task: { ...task, assignees: ['me'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    expect(mine.text).toBe('type:task assignee:me');
    expect(mine.unresolved).toEqual([]);
    const viewer: Recipient = {
      id: lookups.names.userId,
      label: 'Vi Ewer',
      email: 'viewer@example.com',
      kind: 'user',
    };
    const myDocs = searchDraftText(
      {
        query: 'Scope',
        searchFilters: JSON.stringify({
          type: 'document-or-file',
          task: { ...task, createdBy: ['my'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    expect(myDocs.text).toBe('type:doc author:me Scope');
    const twice = searchDraftText(
      {
        query: '',
        searchFilters: JSON.stringify({
          type: 'task',
          task: { ...task, assignees: ['me', 'Vi Ewer'] },
        }),
        searchBindings: '',
      },
      { ...lookups, people: [JULIA, viewer] }
    );
    expect(twice.text).toBe('type:task assignee:me');
  });

  it('writes a name no one was matched to as typed, binding nothing to it', () => {
    const draft = searchDraftText(
      {
        query: 'budget',
        searchFilters: filters({
          channels: { in: ['launch'], from: ['Pat', 'Pat Lee'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    // A spaced name is quoted, so an edit still reads it as one name.
    expect(draft.text).toBe(
      'type:channel in:#launch from:Pat OR from:"Pat Lee" budget'
    );
    expect(draft.bindings).toEqual([]);
    // A person or channel the model named that no one was matched to holds
    // the search until the person picks one.
    expect(draft.unresolved).toEqual(['launch', 'Pat', 'Pat Lee']);
    // Typed into the field, the same names search by name.
    expect(unresolvedSearchPeople(draft.text)).toEqual([]);
  });

  it('holds a name the extracted words type where someone is needed', () => {
    const draft = searchDraftText(
      {
        query: 'from:Pat budget',
        searchFilters: filters({}),
        searchBindings: '',
      },
      lookups
    );
    expect(draft.text).toBe('type:channel from:Pat budget');
    expect(draft.unresolved).toEqual(['Pat']);
  });

  it('holds a name the extracted words leave out with a minus, until an edit changes it', () => {
    const extracted = searchDraftText(
      {
        query: '-from:Pat budget',
        searchFilters: filters({}),
        searchBindings: '',
      },
      lookups
    );
    expect(extracted.text).toBe('type:channel -from:Pat budget');
    expect(extracted.unresolved).toEqual(['Pat']);
    expect(extracted.held).toEqual(['-from:Pat']);
    const edited = (query: string) =>
      searchDraftText(
        {
          query,
          searchFilters: '',
          searchBindings: '',
          searchHeld: JSON.stringify(searchHeldIn(query, extracted.held)),
        },
        lookups
      ).unresolved;
    expect(edited('type:channel -from:Pat budget plan')).toEqual(['Pat']);
    expect(edited('type:channel from:Pat budget')).toEqual([]);
  });

  it('holds a sender the reader reads beside task operators', () => {
    const draft = searchDraftText(
      {
        query: 'assignee:me from:Pat budget',
        searchFilters: '',
        searchBindings: '',
        searchHeld: JSON.stringify(['from:Pat']),
      },
      lookups
    );
    expect(draft.held).toEqual(['from:Pat']);
  });

  it('holds a person the model extracted whom the directory matches to no one or several', () => {
    const ambiguous = [JULIA, { ...JULIA, id: 'macro|jules@example.com' }];
    for (const [people, field] of [
      [[], 'assignees'],
      [ambiguous, 'assignees'],
      [[], 'createdBy'],
      [ambiguous, 'createdBy'],
    ] as const) {
      const draft = searchDraftText(
        {
          query: 'budget',
          searchFilters: taskFilters({ [field]: ['Julia'] }),
          searchBindings: '',
        },
        { ...lookups, people: [...people] }
      );
      expect(draft.unresolved, `${field}, ${people.length} matched`).toEqual([
        'Julia',
      ]);
    }
    const one = searchDraftText(
      {
        query: 'budget',
        searchFilters: taskFilters({ assignees: ['Julia'] }),
        searchBindings: '',
      },
      lookups
    );
    expect(one.text).toBe('type:task assignee:julia@example.com budget');
    expect(one.unresolved).toEqual([]);
  });

  it('searches a name typed into the field by name', () => {
    const draft = searchDraftText(
      {
        query: 'type:task assignee:Julia budget',
        searchFilters: '',
        searchBindings: '',
      },
      { ...lookups, people: [] }
    );
    expect(draft.unresolved).toEqual([]);
  });

  it('keeps holding a person the model extracted through an edit that leaves them as they were', () => {
    const extracted = searchDraftText(
      {
        query: 'budget',
        searchFilters: filters({
          channels: { in: [], from: ['Pat', 'Pat Lee'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    expect(extracted.held).toEqual(['from:Pat', 'from:Pat Lee']);
    const edited = (query: string) =>
      searchDraftText(
        {
          query,
          searchFilters: '',
          searchBindings: '',
          searchHeld: JSON.stringify(searchHeldIn(query, extracted.held)),
        },
        lookups
      );
    // A word added beside them leaves both as the model wrote them.
    expect(
      edited('type:channel from:Pat OR from:"Pat Lee" budget plan').unresolved
    ).toEqual(['Pat', 'Pat Lee']);
    // Changing one makes it the person's own, searched by name.
    const changed = edited(
      'type:channel from:Patricia OR from:"Pat Lee" budget'
    );
    expect(changed.unresolved).toEqual(['Pat Lee']);
    expect(changed.held).toEqual(['from:Pat Lee']);
    expect(
      edited('type:channel from:pat@example.com budget').unresolved
    ).toEqual([]);
  });

  it('keeps holding an address the model extracted that the directory doesn’t know', () => {
    const extracted = searchDraftText(
      {
        query: 'budget',
        searchFilters: taskFilters({ assignees: ['pat@example.com'] }),
        searchBindings: '',
      },
      lookups
    );
    expect(extracted.unresolved).toEqual(['pat@example.com']);
    expect(extracted.held).toEqual(['assignee:pat@example.com']);
    const edited = (query: string) =>
      searchDraftText(
        {
          query,
          searchFilters: '',
          searchBindings: '',
          searchHeld: JSON.stringify(searchHeldIn(query, extracted.held)),
        },
        lookups
      );
    expect(
      edited('type:task assignee:pat@example.com budget plan').unresolved
    ).toEqual(['pat@example.com']);
    // An address typed in its place is the person's own.
    expect(
      edited('type:task assignee:ana@example.com budget plan').unresolved
    ).toEqual([]);
  });

  it('holds no person for a channel nothing matched that shares their address', () => {
    const extracted = searchDraftText(
      {
        query: 'budget',
        searchFilters: filters({
          channels: { in: ['julia@example.com'], from: ['Julia Jones'] },
        }),
        searchBindings: '',
      },
      lookups
    );
    expect(extracted.text).toBe(
      'type:channel in:#julia@example.com from:julia@example.com budget'
    );
    expect(extracted.unresolved).toEqual(['julia@example.com']);
    expect(extracted.held).toEqual([]);
    const query = 'type:channel from:julia@example.com budget';
    expect(
      searchDraftText(
        {
          query,
          searchFilters: '',
          searchBindings: '',
          searchHeld: JSON.stringify(searchHeldIn(query, extracted.held)),
        },
        lookups
      ).unresolved
    ).toEqual([]);
  });

  it('holds a sender the model wrote with no type:, which the search reads as a sender', () => {
    for (const query of ['from:Pat budget', 'in:#sales from:Pat budget']) {
      const draft = searchDraftText(
        {
          query,
          searchFilters: JSON.stringify({ type: 'all' }),
          searchBindings: '',
        },
        lookups
      );
      expect(draft.unresolved, query).toEqual(['Pat']);
    }
  });

  it('reads an edited field as the whole search, with the bindings it kept', () => {
    const draft = searchDraftText(
      {
        query: 'in:#sales budget plan',
        searchFilters: '',
        searchBindings: JSON.stringify([
          { token: 'in:#sales', channelIds: ['sales-channel'] },
        ]),
      },
      lookups
    );
    expect(draft).toEqual({
      text: 'in:#sales budget plan',
      bindings: [{ token: 'in:#sales', channelIds: ['sales-channel'] }],
      unresolved: [],
      held: [],
    });
  });
});

describe('unresolvedSearchPeople', () => {
  it('finds addresses still being typed, and lets names through', () => {
    // A name names the people it names, as the search resolves it.
    expect(unresolvedSearchPeople('type:channel from:pat budget')).toEqual([]);
    expect(unresolvedSearchPeople('assignee:pat author:"Pat Lee"')).toEqual([]);
    expect(unresolvedSearchPeople('from:pat budget')).toEqual([]);
    expect(unresolvedSearchPeople('in:#sales from:pat')).toEqual([]);
    // With no type:, from: names a sender as the search reads it, unless
    // another operator leaves channels and calls out, where it is Mail's.
    expect(unresolvedSearchPeople('from:pat@ budget')).toEqual(['pat@']);
    expect(unresolvedSearchPeople('assignee:me from:pat@')).toEqual([]);
    // A half-typed address names no one yet.
    expect(unresolvedSearchPeople('type:task assignee:pat@ budget')).toEqual([
      'pat@',
    ]);
    expect(
      unresolvedSearchPeople('type:channel from:me assignee:ana@example.com')
    ).toEqual([]);
  });

  it('reads type: by every name it takes', () => {
    expect(unresolvedSearchPeople('type:channels from:pat@ budget')).toEqual([
      'pat@',
    ]);
    expect(unresolvedSearchPeople('type:Calls from:pat@')).toEqual(['pat@']);
    expect(
      unresolvedSearchPeople('type:channels type:mail from:pat@'),
      "mail reads it as Mail's from:"
    ).toEqual([]);
  });

  it('holds a person a minus leaves out as the operator without it', () => {
    expect(unresolvedSearchPeople('-from:pat@ budget')).toEqual(['pat@']);
    expect(unresolvedSearchPeople('-FROM:pat@ budget')).toEqual(['pat@']);
    expect(unresolvedSearchPeople('-author:pat@ budget')).toEqual(['pat@']);
    expect(unresolvedSearchPeople('type:task -assignee:pat@')).toEqual([
      'pat@',
    ]);
    expect(unresolvedSearchPeople('-author:pat budget')).toEqual([]);
    expect(
      unresolvedSearchPeople('type:email -from:pat@'),
      "mail reads it as Mail's -from:"
    ).toEqual([]);
    expect(
      unresolvedSearchPeople('type:task -from:pat@'),
      "tasks read it as Mail's -from:"
    ).toEqual([]);
    expect(
      unresolvedSearchPeople('--from:pat@ budget'),
      'a doubled minus is part of the word'
    ).toEqual([]);
  });
});

describe('searchNeedsWord', () => {
  it('sends a sender alone to the service, which lists what they sent', () => {
    expect(searchNeedsWord('type:channel from:julia@example.com')).toBe(false);
    expect(searchNeedsWord('type:channel from:julia@example.com budget')).toBe(
      false
    );
    expect(searchNeedsWord('type:call from:me')).toBe(false);
    expect(searchNeedsWord('type:channel -from:me')).toBe(false);
    expect(searchNeedsWord('type:task assignee:me')).toBe(false);
  });

  it('takes operators that share no kind of item without a word', () => {
    expect(searchNeedsWord('type:task from:me')).toBe(false);
    expect(searchNeedsWord('from:me assignee:me')).toBe(false);
  });
});
