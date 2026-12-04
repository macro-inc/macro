import type * as FeatureFlags from '@core/constant/featureFlags';
import type { EntityData } from '@entity';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { entityMatchesQuery } from '../filters/query-filters';

const flags = vi.hoisted(() => ({ calendarSearch: true }));

vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof FeatureFlags>()),
  isCalendarSearchUiEnabled: () => flags.calendarSearch,
}));

import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '../../property/identifiers';
import { buildDocumentTypeQuery } from '../filters/configs/document-type-query';
import {
  bothGraphqlFilterTrees,
  compileGraphqlFilterTrees,
  graphqlFiltersFromTrees,
  NIL_UUID,
  type Query,
  queryStateFrom,
} from '../filters/filter-store';
import { getViewPreset } from '../sidebar/soup-filter-presets';
import {
  NO_SEARCH_OPERATOR_NAMES,
  type SearchOperatorLookup,
  searchFiltersOperatorText,
  searchNameMatchIndexes,
  searchOperatorFilters,
  searchOperatorQuery,
  searchOperatorTagFilterTrees,
  searchResultIndexes,
  searchServiceText,
  withSearchOperatorQuery,
} from './search-operator-filters';
import {
  readSearchOperators,
  SEARCH_OPERATOR_TYPES,
  type SearchOperatorBinding,
  searchQueryParts,
  splitSearchTerms,
} from './search-operators';
import { searchIndexesFilters } from './search-query';

type Pair = { left: unknown; right: unknown };

/** Whether an item holding the tag options `held` meets a tag filter tree. */
function holdsTags(tree: unknown, held: string[]): boolean {
  const node = tree as {
    and?: Pair;
    or?: Pair;
    literal?: { value: { selectOption: string } };
  };
  if (node.and)
    return holdsTags(node.and.left, held) && holdsTags(node.and.right, held);
  if (node.or)
    return holdsTags(node.or.left, held) || holdsTags(node.or.right, held);
  return (
    node.literal !== undefined && held.includes(node.literal.value.selectOption)
  );
}

const LOOKUP: SearchOperatorLookup = {
  userId: 'macro|Me@Example.com',
  tags: (name) =>
    (
      ({
        finance: [{ propertyId: 'tags-1', optionId: 'finance-1' }],
        legal: [{ propertyId: 'tags-1', optionId: 'legal-1' }],
        q3: [{ propertyId: 'tags-1', optionId: 'q3-1' }],
      }) as Record<string, { propertyId: string; optionId: string }[]>
    )[name.toLowerCase()] ?? [],
  inboxes: (address) => (address === 'ana@example.com' ? ['link-ana'] : []),
  channels: (name) =>
    name.toLowerCase() === 'launch' ? ['channel-launch'] : [],
};

const compile = (query: string, bindings: SearchOperatorBinding[] = []) =>
  searchOperatorFilters(
    readSearchOperators(splitSearchTerms(query), true, bindings),
    LOOKUP
  );

/** The feed request a query's filters compile to. */
const feedOf = (query: Query) =>
  compileGraphqlFilterTrees(queryStateFrom(query));

/** The Search view's own filters, as its preset sets them. */
const searchPreset = () =>
  queryStateFrom(getViewPreset('search')?.filters ?? {});

/** Whether a target's tree holds the NIL id outside a `not`, which shuts it;
 * an excluded NIL id leaves the target open. */
const pinned = (tree: unknown, negated = false): boolean => {
  if (!tree || typeof tree !== 'object') return false;
  const node = tree as { op?: string; operand?: unknown; expr?: unknown };
  if (node.op === 'not') return pinned(node.operand, !negated);
  if (node.op === 'leaf')
    return !negated && JSON.stringify(node.expr).includes(NIL_UUID);
  return Object.values(node).some((child) => pinned(child, negated));
};

it('keeps semantic status aliases category-aware while canonical tokens stay exact', () => {
  const id = '00000000-0000-0000-0000-000000000081';
  const categories = new Map([[id, 'completed' as const]]);
  const filters = searchOperatorFilters(
    readSearchOperators(splitSearchTerms('status:done'), true),
    {
      ...LOOKUP,
      taskStatusCategories: categories,
    }
  );
  expect(filters.state.task.status).toContain(id);
  const query = searchOperatorQuery(filters);
  expect(query.taskStatusCategories).toEqual({ include: ['completed'] });
  const exact = searchOperatorFilters(
    readSearchOperators(splitSearchTerms('status:completed'), true),
    { ...LOOKUP, taskStatusCategories: categories }
  );
  expect(exact.state.task.status).toEqual([
    PROPERTY_OPTION_IDS.STATUS.COMPLETED,
  ]);
  const mixed = searchOperatorFilters(
    readSearchOperators(
      splitSearchTerms('status:in_progress OR status:done'),
      true
    ),
    { ...LOOKUP, taskStatusCategories: categories }
  );
  expect(mixed.state.task.status).toEqual(
    expect.arrayContaining([PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS, id])
  );
  const repeated = searchOperatorFilters(
    readSearchOperators(splitSearchTerms('status:done status:completed'), true),
    { ...LOOKUP, taskStatusCategories: categories }
  );
  expect(repeated.state.task.status).toEqual([
    PROPERTY_OPTION_IDS.STATUS.COMPLETED,
    id,
  ]);
  expect(
    JSON.stringify(compileGraphqlFilterTrees(queryStateFrom(query), categories))
  ).toContain(id);
});

it.each([
  ['backlog', PROPERTY_OPTION_IDS.STATUS.BACKLOG],
  ['duplicate', PROPERTY_OPTION_IDS.STATUS.DUPLICATE],
])(
  'keeps %s as an exact status filter without activating category full-text search',
  (status, id) => {
    const filters = compile(`status:${status}`);
    expect(filters.state.task.status).toEqual([id]);
    const query = searchOperatorQuery(filters);
    expect(query.taskStatusCategories).toBeUndefined();
    expect(query.include?.properties).toEqual([
      {
        propertyId: SYSTEM_PROPERTY_IDS.STATUS,
        type: 'select',
        value: id,
      },
    ]);
  }
);

it('intersects a semantic status operator with a saved exact status', () => {
  const status = {
    propertyId: SYSTEM_PROPERTY_IDS.STATUS,
    type: 'select' as const,
    value: 'custom-finished',
  };
  const state = queryStateFrom({ include: { properties: [status] } });
  const combined = withSearchOperatorQuery(
    state,
    searchOperatorQuery(compile('status:done'))
  );

  expect(combined.include.properties).toEqual([status]);
  expect(combined.taskStatusCategories).toEqual({
    include: ['completed'],
    exclude: [],
  });
  expect(state.include.properties).toEqual([status]);
});

it('retains an exact status when semantic status and priority operators combine', () => {
  const status = {
    propertyId: SYSTEM_PROPERTY_IDS.STATUS,
    type: 'select' as const,
    value: 'custom-finished',
  };
  const state = queryStateFrom({ include: { properties: [status] } });
  const combined = withSearchOperatorQuery(
    state,
    searchOperatorQuery(compile('status:done priority:low'))
  );

  expect(combined.include.properties).toEqual(expect.arrayContaining([status]));
  expect(combined.taskStatusCategories?.include).toEqual(['completed']);
});

it('lets an explicit status operator replace a stored exact-status view condition', () => {
  const state = queryStateFrom({
    include: {
      properties: [
        {
          propertyId: '00000001-0000-0000-0000-000000000002',
          type: 'select',
          value: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
        },
      ],
    },
    taskStatusCategories: { include: ['completed'] },
  });
  const combined = withSearchOperatorQuery(
    state,
    searchOperatorQuery(compile('status:in-progress'))
  );
  expect(
    combined.include.properties?.map((property) => property.value)
  ).toEqual([PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]);
  expect(combined.taskStatusCategories?.include).toBeUndefined();
});

it('admits only the exact operator status while retaining the view owner filter', () => {
  const state = queryStateFrom({
    include: {
      subType: ['task'],
      documentOwnerId: ['owner'],
      properties: [
        {
          propertyId: SYSTEM_PROPERTY_IDS.STATUS,
          type: 'select',
          value: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
        },
      ],
    },
    taskStatusCategories: { include: ['completed'] },
  });
  const effective = withSearchOperatorQuery(
    state,
    searchOperatorQuery(compile('status:in-progress'))
  );
  const task = {
    type: 'document',
    id: 'task',
    name: 'task',
    fileType: 'md',
    ownerId: 'owner',
    subType: { type: 'task' },
    properties: [
      {
        definition: { id: SYSTEM_PROPERTY_IDS.STATUS },
        value: {
          type: 'SelectOption',
          value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
        },
      },
    ],
  } as EntityData;

  expect(entityMatchesQuery(task, state)).toBe(false);
  expect(entityMatchesQuery(task, effective)).toBe(true);
  expect(entityMatchesQuery({ ...task, ownerId: 'other' }, effective)).toBe(
    false
  );
  expect(effective.taskStatusCategories?.include).toBeUndefined();
});
describe('searchOperatorQuery', () => {
  afterEach(() => {
    flags.calendarSearch = true;
  });

  it('lists calendar events for type:calendar alone, and only them', () => {
    const feed = feedOf(searchOperatorQuery(compile('type:calendar')));
    expect(pinned(feed.calf)).toBe(false);
    for (const target of ['df', 'ef', 'cf', 'pf', 'chanf', 'callf'] as const)
      expect(pinned(feed[target])).toBe(true);

    // Beside another type, both stay open and the rest stay shut.
    const both = feedOf(
      searchOperatorQuery(compile('type:calendar OR type:task'))
    );
    expect(pinned(both.calf)).toBe(false);
    expect(pinned(both.df)).toBe(false);
    expect(pinned(both.chanf)).toBe(true);

    // Naming every type names calendar too.
    const every = feedOf(
      searchOperatorQuery(
        compile(
          SEARCH_OPERATOR_TYPES.map((type) => `type:${type}`).join(' OR ')
        )
      )
    );
    expect(pinned(every.calf)).toBe(false);

    // The Search view's own filters give way.
    const view = compileGraphqlFilterTrees(
      withSearchOperatorQuery(
        searchPreset(),
        searchOperatorQuery(compile('type:calendar'))
      )
    );
    expect(pinned(view.calf)).toBe(false);
  });

  it('keeps calendar events out unless type: names them, and beside a tag', () => {
    for (const query of [
      'type:task',
      'tag:finance',
      'type:task OR type:doc',
      'type:calendar tag:finance',
      'type:calendar OR type:task tag:finance',
    ])
      expect(pinned(feedOf(searchOperatorQuery(compile(query))).calf)).toBe(
        true
      );
  });

  it('leaves calendar events out while calendar search is off', () => {
    flags.calendarSearch = false;
    for (const query of ['type:calendar', 'type:calendar OR type:task']) {
      const operators = searchOperatorQuery(compile(query));
      expect(pinned(feedOf(operators).calf)).toBe(true);
      expect(
        pinned(
          compileGraphqlFilterTrees(
            withSearchOperatorQuery(searchPreset(), operators)
          ).calf
        )
      ).toBe(true);
    }
  });

  it('keeps the feed to the types the operators leave, as one type does', () => {
    // `in:#` alone reads channels and calls: the feed is asked for those
    // only, so the channel lists rather than a page of other kinds.
    const targets = compileGraphqlFilterTrees(
      queryStateFrom(searchOperatorQuery(compile('in:#launch')))
    );
    const open = (target: keyof typeof targets) =>
      !JSON.stringify(targets[target] ?? {}).includes(NIL_UUID);
    expect(open('chanf')).toBe(true);
    expect(open('callf')).toBe(true);
    for (const target of ['df', 'ef', 'cf', 'pf'] as const)
      expect(open(target)).toBe(false);

    // Tasks and docs share their target, which stays open.
    const work = compileGraphqlFilterTrees(
      queryStateFrom(searchOperatorQuery(compile('type:task OR type:doc')))
    );
    expect(JSON.stringify(work.df ?? {})).not.toContain(NIL_UUID);
    expect(JSON.stringify(work.chanf ?? {})).toContain(NIL_UUID);
  });
});

describe('searchOperatorFilters', () => {
  it('sets the task facets and narrows to tasks', () => {
    const filters = compile(
      'status:in_progress OR status:completed assignee:me'
    );

    expect(filters.state.type).toBe('task');
    expect(filters.indexes).toEqual(['task']);
    expect(filters.state.task.status).toEqual([
      PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
      PROPERTY_OPTION_IDS.STATUS.COMPLETED,
    ]);
    expect(filters.state.task.assignees).toEqual(['macro|me@example.com']);
    expect(filters.matchesNothing).toBe(false);
  });

  it('reads repeated operators an item has one value of as alternatives', () => {
    const statuses = compile('status:in_progress status:completed');
    expect(statuses.matchesNothing).toBe(false);
    expect(statuses.state.task.status).toHaveLength(2);
    const types = compile('type:task type:email');
    expect(types.matchesNothing).toBe(false);
    expect(types.indexes).toEqual(['task', 'email']);
  });

  it('matches nothing when a name reaches nothing', () => {
    expect(compile('tag:travel').matchesNothing).toBe(true);
    expect(compile('inbox:bo@example.com').matchesNothing).toBe(true);
    expect(compile('in:#ops').matchesNothing).toBe(true);
  });

  it('requires each tag, or any of tags joined by OR', () => {
    const each = compile('tag:finance tag:legal');
    expect(each.state.tagMode).toBe('all');
    expect(each.state.tags.map((tag) => tag.value)).toEqual([
      'finance-1',
      'legal-1',
    ]);

    const any = compile('tag:finance OR tag:legal');
    expect(any.state.tagMode).toBe('any');
    expect(any.indexes).not.toContain('channels');
  });

  it('requires every tag group, each by any of its tags', () => {
    const grouped = compile('tag:finance OR tag:legal tag:q3');
    expect(grouped.matchesNothing).toBe(false);
    expect(grouped.state.tagMode).toBe('any');
    expect(grouped.state.tags.map((tag) => tag.value)).toEqual([
      'finance-1',
      'legal-1',
    ]);

    const feed = graphqlFiltersFromTrees(
      bothGraphqlFilterTrees(
        compileGraphqlFilterTrees(queryStateFrom(searchOperatorQuery(grouped))),
        searchOperatorTagFilterTrees(grouped)
      )
    );
    const listed = (held: string[]) => holdsTags(feed.propertiesFilter, held);
    expect(listed(['finance-1', 'q3-1'])).toBe(true);
    expect(listed(['legal-1', 'q3-1'])).toBe(true);
    expect(listed(['q3-1'])).toBe(false);
    expect(listed(['finance-1', 'legal-1'])).toBe(false);

    const oneList = compile('tag:finance tag:legal');
    expect(searchOperatorTagFilterTrees(oneList)).toEqual({});
  });

  it('keeps every condition, whichever types are left', () => {
    const channels = compile('in:#launch');
    expect(channels.indexes).toEqual(['channels', 'calls']);
    const channelQuery = searchOperatorQuery(channels);
    expect(channelQuery.include?.channelId).toEqual(['channel-launch']);
    expect(channelQuery.include?.callChannelId).toEqual(['channel-launch']);

    const docs = compile('type:doc author:ana@example.com');
    expect(docs.state.type).toBe('document-or-file');
    expect(searchOperatorQuery(docs).include?.documentOwnerId).toEqual([
      'macro|ana@example.com',
    ]);

    const bound = compile('tag:🔥 OR tag:legal in:#"Ana Lima"', [
      { token: 'tag:🔥', tags: [{ propertyId: 'tags-2', optionId: 'fire-2' }] },
      { token: 'in:#"Ana Lima"', channelIds: ['dm-ana'] },
    ]);
    expect(bound.state.tags.map((tag) => tag.value)).toEqual([
      'legal-1',
      'fire-2',
    ]);
    expect(bound.state.channels.in).toEqual(['dm-ana']);

    // Bound ids reach the query without a lookup for them.
    const boundQuery = searchOperatorQuery(
      searchOperatorFilters(
        searchQueryParts('in:#"Ana Lima" tag:🔥 budget', [
          {
            token: 'tag:🔥',
            tags: [{ propertyId: 'tags-2', optionId: 'fire-2' }],
          },
          { token: 'in:#"Ana Lima"', channelIds: ['dm-ana'] },
        ]).bound,
        NO_SEARCH_OPERATOR_NAMES
      )
    );
    expect(boundQuery.include?.tagFilters).toEqual([
      { propertyId: 'tags-2', type: 'select', value: 'fire-2' },
    ]);
    expect(boundQuery.include?.channelId).toEqual(['dm-ana']);

    // A name that reaches nothing asks the feed for nothing.
    const missing = searchOperatorQuery(compile('tag:missing'));
    expect(missing.include?.documentId).toEqual([
      '00000000-0000-0000-0000-000000000000',
    ]);
    expect(missing.include?.threadId).toEqual([
      '00000000-0000-0000-0000-000000000000',
    ]);

    const calendar = searchOperatorQuery(compile('type:calendar tag:finance'));
    expect(calendar.include?.tagFilters).toEqual([
      { propertyId: 'tags-1', type: 'select', value: 'finance-1' },
    ]);

    const inbox = compile('inbox:ana@example.com');
    expect(inbox.state.type).toBe('email');
    expect(searchOperatorQuery(inbox).include?.emailLinkId).toEqual([
      'link-ana',
    ]);
  });
});

describe('a minus before a person operator', () => {
  const lookup: SearchOperatorLookup = {
    ...LOOKUP,
    people: (name) =>
      ({ pine: ['macro|pine@example.com'], zed: [] })[name] ?? undefined,
  };
  const compileWith = (query: string) =>
    searchOperatorFilters(
      readSearchOperators(splitSearchTerms(query), true),
      lookup
    );

  it('lists what anyone else made or is assigned', () => {
    const docs = compileWith('-author:me type:doc');
    expect(docs.matchesNothing).toBe(false);
    expect(docs.state.task.createdBy).toEqual([]);
    const docsQuery = searchOperatorQuery(docs);
    expect(docsQuery.include?.documentOwnerId).toBeUndefined();
    expect(docsQuery.exclude?.documentOwnerId).toEqual([
      'macro|me@example.com',
    ]);

    const tasks = searchOperatorQuery(
      compileWith('-assignee:me OR -assignee:pine type:task')
    );
    expect(tasks.include?.properties).toBeUndefined();
    expect(tasks.exclude?.properties).toEqual(
      ['macro|me@example.com', 'macro|pine@example.com'].map((value) => ({
        propertyId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
        type: 'entity',
        value,
      }))
    );
  });

  it('leaves out the senders and speakers it names', () => {
    const query = searchOperatorQuery(compileWith('-from:pine type:channel'));
    expect(query.include?.channelSenderId).toBeUndefined();
    expect(query.exclude?.channelSenderId).toEqual(['macro|pine@example.com']);
    expect(query.exclude?.callSpeakerId).toEqual(['macro|pine@example.com']);
  });

  it('keeps the people required it does not leave out, and nothing once none are left', () => {
    const either = compileWith('author:me OR author:pine -author:me type:doc');
    expect(either.matchesNothing).toBe(false);
    expect(either.state.task.createdBy).toEqual(['macro|pine@example.com']);
    expect(compileWith('author:me -author:me type:doc').matchesNothing).toBe(
      true
    );
  });

  it('waits for a name still being answered, and leaves out nothing for one naming nobody', () => {
    expect(compileWith('-author:slow type:doc').namesPending).toBe(true);
    const nobody = compileWith('-author:zed type:doc');
    expect(nobody.matchesNothing).toBe(false);
    expect(
      searchOperatorQuery(nobody).exclude?.documentOwnerId
    ).toBeUndefined();
  });
});

describe('in: without a #', () => {
  it('keeps the feed to the kinds left once it leaves the labelled mail out', () => {
    const filters = compile('type:email OR type:channel in:Launch');
    expect(filters.indexes).toEqual(['email', 'channels']);
    const channelsOnly = searchIndexesFilters(['channels']);
    expect(Object.keys(channelsOnly).length).toBeGreaterThan(0);
    expect(searchOperatorQuery(filters).include).toMatchObject(channelsOnly);
  });

  it('lists a channel of that name through the feed, without the mail label it can’t check', () => {
    const filters = compile('in:Launch');
    expect(filters.state.channels.in).toEqual(['channel-launch']);
    expect(filters.labelsMail).toBe(true);
    expect(
      filters.indexes,
      'the service’s results keep the mail it matched'
    ).toEqual(['email', 'channels', 'calls']);
    expect(searchOperatorQuery(filters)).toEqual(
      searchOperatorQuery(compile('in:#Launch'))
    );

    expect(searchServiceText(searchQueryParts('in:launch'), LOOKUP)).toBe('');
  });

  it('searches mail with that label when no channel has the name', () => {
    const filters = compile('in:travel');
    expect(
      filters.matchesNothing,
      'the service’s results keep the mail the label matched'
    ).toBe(false);
    expect(filters.indexes).toEqual(['email']);
    expect(
      searchOperatorQuery(filters),
      'the feed, which can’t check a label, lists nothing'
    ).toEqual(searchOperatorQuery(compile('in:#ops')));
    expect(compile('in:#ops').matchesNothing).toBe(true);
    expect(compile('in:launch in:#ops').matchesNothing).toBe(true);

    expect(searchServiceText(searchQueryParts('in:travel'), LOOKUP)).toBe(
      'in:travel'
    );
    expect(
      searchServiceText(searchQueryParts('in:launch lunch'), LOOKUP),
      'beside a word the service searches both'
    ).toBe('in:launch lunch');
  });
});

describe('type: file types', () => {
  it('lists documents of the file types named, by Drive’s file type filters', () => {
    const filters = compile('type:pdf OR type:md');
    expect(filters.indexes).toEqual(['document-or-file']);
    expect(filters.documentTypes).toEqual(['file-pdf', 'doc-markdown']);
    const query = searchOperatorQuery(filters);
    expect(query.documentWhere).toEqual(
      buildDocumentTypeQuery(['file-pdf', 'doc-markdown'])?.documentWhere
    );
    expect(compile('type:doc type:pdf').documentTypes).toEqual([]);
  });

  it('keeps names matched on the device to the file types named', () => {
    const read = (query: string) =>
      readSearchOperators(splitSearchTerms(query), true);
    expect(
      searchNameMatchIndexes(read('type:pdf'), ['document-or-file'])
    ).toEqual(['file-pdf']);
    expect(
      searchNameMatchIndexes(read('type:task type:snippet'), [
        'task',
        'document-or-file',
      ])
    ).toEqual(['task', 'doc-snippet']);
    expect(
      searchNameMatchIndexes(read('type:doc type:pdf'), ['document-or-file'])
    ).toEqual(['document-or-file']);
    expect(searchNameMatchIndexes(read('budget'), undefined)).toBeUndefined();
  });

  it('keeps tasks listed beside a snippet or a skill', () => {
    const query = searchOperatorQuery(compile('type:task type:snippet'));
    expect(query.documentWhere).toEqual({
      op: 'or',
      clauses: [
        buildDocumentTypeQuery(['doc-snippet'])?.documentWhere,
        { include: { subType: ['task'] } },
      ],
    });
    expect(
      searchOperatorQuery(compile('type:snippet')).documentWhere,
      'alone, only snippets'
    ).toEqual(buildDocumentTypeQuery(['doc-snippet'])?.documentWhere);
  });

  it('lists nothing and sends nothing for a file type with a task, snippet or skill', () => {
    expect(compile('type:task type:pdf').matchesNothing).toBe(true);
    expect(compile('type:snippet OR type:md').matchesNothing).toBe(true);
    expect(compile('type:task OR type:snippet').matchesNothing).toBe(false);
    const parts = searchQueryParts('type:task OR type:pdf budget');
    expect(parts.typesConflict).toBe(true);
    expect(parts.serviceText).toBe('');
  });
});

describe('names still loading', () => {
  const loading = (...kinds: string[]): SearchOperatorLookup => ({
    ...LOOKUP,
    tags: () => [],
    inboxes: () => [],
    channels: () => [],
    pending: (kind) => kinds.includes(kind),
  });
  const compileWith = (
    query: string,
    lookup: SearchOperatorLookup,
    bindings: SearchOperatorBinding[] = []
  ) =>
    searchOperatorFilters(
      readSearchOperators(splitSearchTerms(query), true, bindings),
      lookup
    );

  it('waits for a name its kind has not loaded, rather than matching nothing', () => {
    for (const [query, kind] of [
      ['tag:finance', 'tag'],
      ['in:#launch', 'channel'],
      ['inbox:ana@example.com', 'inbox'],
    ] as const) {
      const filters = compileWith(query, loading(kind));
      expect(filters.namesPending, query).toBe(true);
      expect(filters.matchesNothing, query).toBe(false);
      expect(
        searchOperatorQuery(filters),
        'the feed is asked for nothing'
      ).toEqual(searchOperatorQuery(compileWith(query, loading())));
    }
  });

  it('matches nothing once the names have loaded', () => {
    const filters = compileWith('tag:finance', loading());
    expect(filters.namesPending).toBe(false);
    expect(filters.matchesNothing).toBe(true);
  });

  it('does not wait for a name that is already known, or picked by id', () => {
    expect(
      compileWith('tag:finance', { ...LOOKUP, pending: () => true })
        .namesPending
    ).toBe(false);
    const picked = compileWith('tag:fire', loading('tag'), [
      { token: 'tag:fire', tags: [{ propertyId: 'tags-1', optionId: 'f-1' }] },
    ]);
    expect(picked.namesPending).toBe(false);
  });

  it('says it matches nothing, not that it waits, for what no name can change', () => {
    const filters = compileWith(
      'tag:finance type:task type:pdf',
      loading('tag')
    );
    expect(filters.namesPending).toBe(false);
    expect(filters.matchesNothing).toBe(true);
  });

  it('waits for one alternative still loading beside one already known', () => {
    const known: SearchOperatorLookup = {
      ...loading('channel'),
      channels: (name) => (name === 'launch' ? ['channel-launch'] : []),
    };
    expect(compileWith('in:#launch OR in:#general', known).namesPending).toBe(
      true
    );
    const picked = compileWith('tag:fire OR tag:finance', loading('tag'), [
      { token: 'tag:fire', tags: [{ propertyId: 'tags-1', optionId: 'f-1' }] },
    ]);
    expect(picked.namesPending, 'beside a tag picked by id').toBe(true);
  });

  it('holds an in: name alone from the service until channels load', () => {
    expect(
      searchServiceText(searchQueryParts('in:travel'), loading('channel'))
    ).toBe('');
    expect(searchServiceText(searchQueryParts('in:travel'), loading())).toBe(
      'in:travel'
    );
  });
});

describe('people by name', () => {
  const lookup: SearchOperatorLookup = {
    ...LOOKUP,
    people: (name) =>
      ({
        pine: ['macro|pine@example.com', 'macro|pinero@example.com'],
        zed: [],
      })[name] ?? undefined,
  };
  const compileWith = (query: string) =>
    searchOperatorFilters(
      readSearchOperators(splitSearchTerms(query), true),
      lookup
    );

  it('reaches any of the people a name names, beside me', () => {
    expect(
      compileWith('assignee:me OR assignee:pine').state.task.assignees
    ).toEqual([
      'macro|me@example.com',
      'macro|pine@example.com',
      'macro|pinero@example.com',
    ]);
  });

  it('matches nothing past five names, as the service refuses them', () => {
    const six = compileWith(
      'assignee:pine OR assignee:zed OR assignee:a OR assignee:b OR assignee:c OR assignee:d'
    );
    expect(six.matchesNothing).toBe(true);
    expect(six.namesPending).toBe(false);
    const five = compileWith(
      'assignee:pine OR assignee:zed OR assignee:a OR assignee:b OR assignee:c'
    );
    expect(five.matchesNothing).toBe(false);
  });

  it('waits for a name still being answered, and matches nothing for one naming nobody', () => {
    const waiting = compileWith('assignee:slow');
    expect(waiting.namesPending).toBe(true);
    expect(waiting.matchesNothing).toBe(false);
    const nobody = compileWith('author:zed');
    expect(nobody.namesPending).toBe(false);
    expect(nobody.matchesNothing).toBe(true);
  });
});

describe('searchResultIndexes', () => {
  const read = (query: string) =>
    readSearchOperators(splitSearchTerms(query), true);

  it('keeps the kinds the operators reach when the lookup knows no name in them', () => {
    expect(compile('in:#ops budget').matchesNothing).toBe(true);
    expect(searchResultIndexes(read('in:#ops budget'))).toEqual([
      'channels',
      'calls',
    ]);
    expect(compile('in:travel budget').indexes).toEqual(['email']);
    expect(searchResultIndexes(read('in:travel budget'))).toEqual([
      'email',
      'channels',
      'calls',
    ]);
    expect(compile('tag:travel budget').matchesNothing).toBe(true);
    expect(searchResultIndexes(read('tag:travel budget'))).not.toContain(
      'channels'
    );
    expect(compile('inbox:bo@example.com budget').matchesNothing).toBe(true);
    expect(searchResultIndexes(read('inbox:bo@example.com budget'))).toEqual([
      'email',
    ]);
  });

  it('keeps every kind for words alone, and none for kinds that exclude each other', () => {
    expect(searchResultIndexes(read('budget'))).toBeUndefined();
    expect(
      searchResultIndexes(read('type:task status:missed budget')),
      'a missed status is a call’s'
    ).toEqual([]);
  });
});

describe('withSearchOperatorQuery', () => {
  it('lays the operators over the view, keeping the view exclusions', () => {
    const merged = withSearchOperatorQuery(
      {
        include: { tagFilters: [], fileType: ['pdf'] },
        exclude: { subType: ['template'] },
      } as unknown as Parameters<typeof withSearchOperatorQuery>[0],
      { include: { subType: ['task'] }, exclude: { subType: ['draft'] } }
    );

    expect(merged.include.fileType).toEqual(['pdf']);
    expect(merged.include.subType).toEqual(['task']);
    expect(merged.exclude.subType).toEqual(['template', 'draft']);
  });
});

describe('searchFiltersOperatorText', () => {
  const NAMES = {
    userId: 'macro|me@example.com',
    tag: (id: string) =>
      ({ 'finance-1': 'Finance', 'offsite-1': 'Team offsite' })[id],
    channel: (id: string) => ({ 'channel-1': 'Q3 launch' })[id],
    inbox: (id: string) => ({ 'link-1': 'ana@example.com' })[id],
  };

  it('writes what picked filters ask for as operators', () => {
    const { text, bindings } = searchFiltersOperatorText(
      {
        ...compile('').state,
        type: 'task',
        task: {
          status: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
          priority: [],
          assignees: ['macro|me@example.com', 'macro|bo@example.com'],
          createdBy: [],
        },
        tags: [
          { propertyId: 'tags-1', type: 'select', value: 'finance-1' },
          { propertyId: 'tags-1', type: 'select', value: 'offsite-1' },
        ],
        tagMode: 'any',
      },
      NAMES
    );

    expect(text).toBe(
      'type:task status:in_progress assignee:me OR assignee:bo@example.com tag:Finance OR tag:"Team offsite"'
    );
    expect(bindings).toEqual([
      {
        token: 'tag:Finance',
        tags: [{ propertyId: 'tags-1', optionId: 'finance-1' }],
      },
      {
        token: 'tag:"Team offsite"',
        tags: [{ propertyId: 'tags-1', optionId: 'offsite-1' }],
      },
    ]);
  });

  it('reads back as the same filters', () => {
    const state = {
      ...compile('').state,
      type: 'channels' as const,
      channels: { in: ['channel-1'], from: ['macro|ana@example.com'] },
    };
    const { text, bindings } = searchFiltersOperatorText(state, NAMES);
    expect(text).toBe('type:channel in:#"Q3 launch" from:ana@example.com');
    const read = searchOperatorFilters(
      readSearchOperators(splitSearchTerms(text), true, bindings),
      LOOKUP
    );
    expect(read.state.channels).toEqual(state.channels);
  });

  it('writes a document owner as author: beside type:doc and reads it back', () => {
    const empty = compile('').state;
    const state = {
      ...empty,
      type: 'document-or-file' as const,
      task: { ...empty.task, createdBy: ['macro|ana@example.com'] },
    };
    const { text, bindings } = searchFiltersOperatorText(state, NAMES);
    expect(text).toBe('type:doc author:ana@example.com');
    const read = searchOperatorFilters(
      readSearchOperators(splitSearchTerms(text), true, bindings),
      LOOKUP
    );
    expect(read.state.task.createdBy).toEqual(state.task.createdBy);
    expect(searchOperatorQuery(read).include?.documentOwnerId).toEqual(
      state.task.createdBy
    );
  });

  it('writes a channel, tag or inbox it has no name for by id, still bound to it', () => {
    const channel = searchFiltersOperatorText(
      {
        ...compile('').state,
        type: 'channels',
        channels: { in: ['dm-1'], from: [] },
      },
      NAMES
    );
    expect(channel).toEqual({
      text: 'type:channel in:#dm-1',
      bindings: [{ token: 'in:#dm-1', channelIds: ['dm-1'] }],
    });

    const email = searchFiltersOperatorText(
      {
        ...compile('').state,
        type: 'email',
        email: { inboxIds: ['link-2'] },
        tags: [{ propertyId: 'tags-2', type: 'select', value: 'say-"hi"' }],
      },
      { ...NAMES, tag: () => 'say "hi"' }
    );
    expect(email).toEqual({
      text: 'type:email inbox:link-2 tag:"say hi"',
      bindings: [
        { token: 'inbox:link-2', inboxIds: ['link-2'] },
        {
          token: 'tag:"say hi"',
          tags: [{ propertyId: 'tags-2', optionId: 'say-"hi"' }],
        },
      ],
    });
  });

  it('keeps tags that must all hold apart when they share a name', () => {
    const written = searchFiltersOperatorText(
      {
        ...compile('').state,
        type: 'task',
        tags: [
          { propertyId: 'set-1', type: 'select', value: 'work-1' },
          { propertyId: 'set-2', type: 'select', value: 'work-2' },
        ],
        tagMode: 'all',
      },
      { ...NAMES, tag: () => 'Work' }
    );
    expect(written.text).toBe('type:task tag:Work tag:work-2');
    const read = searchOperatorFilters(
      readSearchOperators(
        splitSearchTerms(written.text),
        true,
        written.bindings
      ),
      LOOKUP
    );
    expect(read.matchesNothing).toBe(false);
    expect(read.state.tagMode).toBe('all');
    expect(read.state.tags.map((tag) => tag.value)).toEqual([
      'work-1',
      'work-2',
    ]);
  });

  it('writes only the active type’s facets, as they are compiled', () => {
    const { text } = searchFiltersOperatorText(
      {
        ...compile('').state,
        type: 'email',
        task: {
          status: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
          priority: [],
          assignees: ['macro|bo@example.com'],
          createdBy: [],
        },
        channels: { in: ['channel-1'], from: [] },
      },
      NAMES
    );
    expect(text).toBe('type:email');

    const channels = searchFiltersOperatorText(
      {
        ...compile('').state,
        type: 'channels',
        email: { inboxIds: ['link-1'] },
        tags: [{ propertyId: 'tags-1', type: 'select', value: 'finance-1' }],
      },
      NAMES
    );
    expect(channels.text).toBe('type:channel');
  });
});

describe('searchOperatorTagFilterTrees', () => {
  it.each([
    'tag:finance OR tag:legal tag:q3',
    'tag:finance tag:legal',
    'tag:finance OR tag:legal tag:q3 OR tag:legal tag:finance',
    'type:task tag:q3 OR tag:finance tag:legal',
    'tag:travel tag:q3',
  ])('joins the tag groups of %s to their recorded filters', (text) => {
    // The JSON is pinned: live lists key on it.
    const operators = compile(text);
    const query = queryStateFrom(searchOperatorQuery(operators));
    expect(
      JSON.stringify(
        graphqlFiltersFromTrees(
          bothGraphqlFilterTrees(
            compileGraphqlFilterTrees(query),
            searchOperatorTagFilterTrees(operators)
          )
        )
      )
    ).toMatchSnapshot();
  });
});
