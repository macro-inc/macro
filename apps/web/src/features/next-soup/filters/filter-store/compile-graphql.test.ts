import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import { jsonDepth } from '@queries/soup/graphql/filter-ast';
import type { SoupParams } from '@queries/soup/items';
import type {
  GraphqlEntityFilterAst,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import {
  bothTargetAsts,
  compileDocumentExpressionToAst,
  compileToAst,
  defineQueryFilters,
  type QueryTarget,
  queryStateFrom,
  type TargetAstMap,
} from './compile';
import {
  bothGraphqlFilterTrees,
  compileGraphqlDocumentExpression,
  compileGraphqlFilters,
  compileGraphqlFilterTrees,
  graphqlFiltersFromTrees,
  type SoupInputOptions,
  soupContinuationInput,
  soupInputFromQuery,
} from './compile-graphql';
import type {
  DocumentFieldFilters,
  DocumentFilterExpression,
  FieldFilters,
  FieldName,
  Query,
} from './types';

/**
 * The GraphQL filter compiler against the REST translator it replaces: for
 * every Query state, the JSON of `compileGraphqlFilters` equals the JSON of
 * `compileToAst` translated by `makeGraphqlSoupInput`, key order and depth-62
 * regrouping included, and one throws exactly when the other does. Live
 * lists key their freshness and the persisted normalized cache on this JSON.
 */
const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);
const NIL_UUID = '00000000-0000-0000-0000-000000000000';

/** Sizes around the depth-62 regrouping, and the by-id batch size. */
const LIST_SIZES = [0, 1, 61, 62, 63, 500] as const;

const uuid = (n: number) =>
  `00000000-0000-4000-8000-${n.toString(16).padStart(12, '0')}`;
const ids = (count: number) => Array.from({ length: count }, (_, i) => uuid(i));

/** JSON, or the name of the error the compile threw. */
function outcome(run: () => unknown): string {
  try {
    return JSON.stringify(run());
  } catch (error) {
    return `throws:${error instanceof Error ? error.name : typeof error}`;
  }
}

/** The errors that reject an input value, as opposed to a crash. */
const INPUT_REJECTIONS = new Set([
  'throws:Error',
  'throws:UnsupportedGraphqlSoupError',
]);

function outcomeKind(result: string): string {
  return INPUT_REJECTIONS.has(result) ? 'throws:rejected input' : result;
}

/**
 * Asserts that the GraphQL compile ends as the REST translation does: the same
 * JSON, or the same kind of error. Both reject a bad value (`Error` or
 * `UnsupportedGraphqlSoupError`, whichever check reaches it first) and crash on
 * a value of the wrong shape (`TypeError`), in different orders:
 * `compileToAst` builds every value before the translation checks any, while
 * the GraphQL compiler checks each value as it compiles it. So with several
 * bad values the GraphQL compiler can reject one before REST reaches a shape it
 * crashes on. It never crashes where REST rejects or succeeds.
 */
function expectSameOutcome(graphql: () => unknown, rest: () => unknown) {
  const actual = outcomeKind(outcome(graphql));
  const expected = outcomeKind(outcome(rest));
  if (expected === 'throws:TypeError' && actual === 'throws:rejected input')
    return;
  expect(actual).toBe(expected);
}

/** The REST filters without the email view, which is not a filter. */
function filtersOnly(ast: TargetAstMap) {
  const { emailView: _emailView, ...body } = ast;
  return makeGraphqlSoupInput({ params: {}, body }).initial?.filters;
}

const restFilters = (query: Query) =>
  filtersOnly(compileToAst(queryStateFrom(query)));

// Values a persisted state can hold that no picker writes.
const invalid = fc.constantFrom<unknown>('bogus', 7, null, ['bogus'], [7], {});
const sometimesInvalid = <T>(valid: fc.Arbitrary<T>) =>
  fc.oneof(
    { weight: 30, arbitrary: valid as fc.Arbitrary<unknown> },
    { weight: 1, arbitrary: invalid }
  );

const idList = fc.oneof(
  { weight: 6, arbitrary: fc.array(fc.nat(5).map(uuid), { maxLength: 4 }) },
  { weight: 1, arbitrary: fc.constantFrom(...LIST_SIZES).map(ids) }
);
const listOf = <T>(...values: T[]) =>
  fc.array(fc.constantFrom(...values), { maxLength: 3 });
const instant = fc.constantFrom(
  '2026-01-01T00:00:00.000Z',
  '2026-06-15T12:30:00.000Z',
  '2026-11-29T08:00:00.000Z'
);
const dateRange = fc.record(
  { gt: instant, gte: instant, lt: instant, lte: instant },
  { requiredKeys: [] }
);
const propertyFilters = fc.array(
  fc.record({
    propertyId: fc.constantFrom('prop-1', 'prop-2', 'prop-3'),
    type: fc.constantFrom('select' as const, 'entity' as const),
    value: fc.constantFrom('option-1', 'option-2', 'option-3'),
  }),
  { maxLength: 4 }
);

const ID_FIELDS = [
  'documentId',
  'projectId',
  'documentOwnerId',
  'calendarEventId',
  'threadId',
  'emailLinkId',
  'emailProjectId',
  'channelId',
  'channelSenderId',
  'channelMessageThreadId',
  'channelThreadId',
  'channelThreadRootSenderId',
  'channelThreadParticipantId',
  'agentSessionId',
  'agentSessionOwnerId',
  'chatId',
  'chatOwnerId',
  'chatProjectId',
  'folderId',
  'folderOwnerId',
  'callId',
  'callChannelId',
  'callSpeakerId',
  'foreignEntityRecordId',
  'crmCompanyId',
  'crmContactTeamId',
] as const satisfies readonly FieldName[];

const BOOLEAN_FIELDS = [
  'documentSeen',
  'documentDone',
  'documentImportance',
  'isEmailAttachment',
  'emailSeen',
  'emailDone',
  'emailImportance',
  'emailCalendarOnly',
  'channelSeen',
  'channelDone',
  'channelImportance',
  'channelThreadSeen',
  'channelThreadDone',
  'chatSeen',
  'chatDone',
  'folderSeen',
  'folderDone',
  'initiativeSeen',
  'initiativeDone',
  'foreignEntitySeen',
  'foreignEntityDone',
  'foreignEntityIncludesMe',
  'callAttended',
  'crmCompanyHidden',
  'crmContactHidden',
  'calendarEventSeen',
  'calendarEventDone',
  'includeAgentSessions',
] as const satisfies readonly FieldName[];

const DATE_FIELDS = [
  'documentCreatedAt',
  'documentUpdatedAt',
  'chatCreatedAt',
  'chatUpdatedAt',
  'folderCreatedAt',
  'folderUpdatedAt',
  'emailUpdatedAt',
] as const satisfies readonly FieldName[];

const OTHER_FIELD_VALUES = {
  fileType: listOf('pdf', 'md', 'docx', 'png'),
  fileAssoc: listOf(
    'assoc:code',
    'assoc:other',
    'assoc:image',
    'assoc:write',
    'assoc:video',
    'assoc:3d'
  ),
  subType: listOf('task', 'snippet', 'skill'),
  emailSender: listOf('ana', 'example.com'),
  channelType: listOf('public', 'private', 'direct_message', 'team'),
  channelIsParticipant: fc.array(fc.boolean(), { maxLength: 2 }),
  foreignEntitySource: listOf('github', 'linear'),
  properties: propertyFilters,
  tagFilters: propertyFilters,
  tagFilterMode: fc.constantFrom('any', 'all'),
  emailShared: fc.constantFrom('exclude', 'include', 'only'),
  callStatus: fc.constantFrom('ATTENDED', 'MISSED', 'UNATTENDED'),
  crmContactSearch: fc.constantFrom('ana', 'example'),
} satisfies Partial<Record<FieldName, fc.Arbitrary<unknown>>>;

type FieldWithValues =
  | (typeof ID_FIELDS)[number]
  | (typeof BOOLEAN_FIELDS)[number]
  | (typeof DATE_FIELDS)[number]
  | keyof typeof OTHER_FIELD_VALUES;

/** Every field the compiler takes that has no generated value: none. */
type FieldWithoutValues = Exclude<FieldName, FieldWithValues>;
const _everyFieldHasValues: [FieldWithoutValues] extends [never]
  ? true
  : FieldWithoutValues = true;

const FIELD_VALUES: Record<FieldName, fc.Arbitrary<unknown>> = {
  ...Object.fromEntries(ID_FIELDS.map((field) => [field, idList])),
  ...Object.fromEntries(BOOLEAN_FIELDS.map((field) => [field, fc.boolean()])),
  ...Object.fromEntries(DATE_FIELDS.map((field) => [field, dateRange])),
  ...OTHER_FIELD_VALUES,
} as Record<FieldWithValues, fc.Arbitrary<unknown>>;

const FIELD_NAMES = Object.keys(FIELD_VALUES) as FieldName[];
const DOCUMENT_FIELD_NAMES = [
  'documentId',
  'fileType',
  'fileAssoc',
  'subType',
  'projectId',
  'documentOwnerId',
  'documentSeen',
  'documentDone',
  'documentImportance',
  'isEmailAttachment',
  'documentCreatedAt',
  'documentUpdatedAt',
] as const satisfies readonly FieldName[];

function fieldFilters<T extends FieldFilters>(
  names: readonly FieldName[],
  maxLength: number
): fc.Arbitrary<T> {
  if (names.length === 0) return fc.constant({} as T);
  return fc
    .uniqueArray(fc.constantFrom(...names), { maxLength })
    .chain((picked) =>
      fc
        .tuple(...picked.map((name) => sometimesInvalid(FIELD_VALUES[name])))
        .map(
          (values) =>
            Object.fromEntries(
              picked.map((name, index) => [name, values[index]])
            ) as T
        )
    );
}

const documentClause = fc.record(
  {
    include: fieldFilters<DocumentFieldFilters>(DOCUMENT_FIELD_NAMES, 4),
    exclude: fieldFilters<DocumentFieldFilters>(DOCUMENT_FIELD_NAMES, 3),
  },
  { requiredKeys: [] }
);

const { expression: documentExpression } = fc.letrec<{
  expression: DocumentFilterExpression;
}>((tie) => ({
  expression: fc.oneof(
    { depthSize: 'small', withCrossShrink: true },
    documentClause,
    fc.record({
      op: fc.constantFrom('and' as const, 'or' as const),
      clauses: fc.array(tie('expression'), { maxLength: 3 }),
    }),
    fc.record({ op: fc.constant('not' as const), clause: tie('expression') })
  ),
}));

const TARGETS: QueryTarget[] = [
  'df',
  'calf',
  'ef',
  'chanf',
  'cthf',
  'cf',
  'pf',
  'if',
  'callf',
  'fef',
  'ccf',
  'crmf',
  'asf',
  'propf',
];

/** Query states over every field, picked and persisted shapes alike. */
const queries: fc.Arbitrary<Query> = fc
  .record(
    {
      include: fieldFilters(FIELD_NAMES, 8),
      exclude: fieldFilters(FIELD_NAMES, 5),
      sameFields: fc.boolean(),
      documentWhere: fc.oneof(
        documentExpression,
        fc.array(documentExpression, { maxLength: 3 })
      ),
      emailView: sometimesInvalid(
        fc.constantFrom('inbox', 'drafts', 'sent', 'all', 'spam')
      ),
      define: fc.option(
        fc.record({ skipTargets: fc.subarray(TARGETS, { maxLength: 3 }) }),
        { nil: undefined }
      ),
    },
    { requiredKeys: ['include', 'exclude', 'sameFields'] }
  )
  .chain(({ include, exclude, sameFields, define, ...rest }) =>
    // Exclude the fields the include sets, so the two overlap.
    (sameFields
      ? fieldFilters(Object.keys(include) as FieldName[], 8)
      : fc.constant(exclude)
    ).map((excluded) => {
      const query = { ...rest, include, exclude: excluded } as Query;
      return define ? defineQueryFilters(query, define) : query;
    })
  );

const SORT_METHODS = {
  viewed_at: 'VIEWED_AT',
  created_at: 'CREATED_AT',
  updated_at: 'UPDATED_AT',
  viewed_updated: 'VIEWED_UPDATED',
  touched_by_me: 'TOUCHED_BY_ME',
  notified_at: 'NOTIFIED_AT',
  property: 'PROPERTY',
  name: 'NAME',
} as const satisfies Partial<
  Record<NonNullable<SoupParams['sort_method']>, SoupInitialInput['sortMethod']>
>;

const SORT_DIRECTIONS = { asc: 'ASC', desc: 'DESC', none: undefined } as const;

/** The REST params as the options `soupInputFromQuery` takes. */
function inputOptions(params: SoupParams): SoupInputOptions {
  const method = params.sort_method as keyof typeof SORT_METHODS | undefined;
  return {
    limit: params.limit ?? undefined,
    sort: {
      method: method && SORT_METHODS[method],
      direction: SORT_DIRECTIONS[params.sort_direction ?? 'none'],
      propertyDefinitionId: params.sort_property_definition_id ?? undefined,
    },
  };
}

const params: fc.Arbitrary<SoupParams> = fc.record(
  {
    limit: fc.constantFrom(1, 25, 500),
    sort_method: fc.constantFrom(
      ...(Object.keys(SORT_METHODS) as (keyof typeof SORT_METHODS)[])
    ),
    sort_direction: fc.constantFrom('asc' as const, 'desc' as const),
    sort_property_definition_id: fc.constant('prop-1'),
  },
  { requiredKeys: [] }
);

describe('compileGraphqlFilters', () => {
  it('equals the REST translation for every Query state', () => {
    fc.assert(
      fc.property(queries, (query) => {
        const state = queryStateFrom(query);
        expectSameOutcome(
          () => compileGraphqlFilters(state),
          () => restFilters(query)
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it.each(LIST_SIZES)(
    'equals the REST translation for %i ids on one target',
    (count) => {
      for (const query of [
        defineQueryFilters({ include: { channelId: ids(count) } }),
        { exclude: { threadId: ids(count) } },
        {
          include: {
            documentId: ids(count),
            documentOwnerId: ['macro|owner@example.com'],
            fileAssoc: ['assoc:code'],
          },
        },
      ]) {
        expectSameOutcome(
          () => compileGraphqlFilters(queryStateFrom(query)),
          () => restFilters(query)
        );
      }
    }
  );

  it('regroups only above the depth limit', () => {
    const channelFilter = (count: number) =>
      compileGraphqlFilters(
        queryStateFrom({ include: { channelId: ids(count) } })
      ).channelFilter;
    // 30 chained ids encode at depth 61 and keep their right-nested shape.
    expect(jsonDepth(channelFilter(30))).toBe(61);
    expect(channelFilter(30)).toMatchObject({ or: { left: { literal: {} } } });
    // 31 would encode at depth 63, so they regroup into a balanced tree.
    expect(jsonDepth(channelFilter(31))).toBe(13);
  });

  it('compiles documentWhere expressions as the REST translation does', () => {
    fc.assert(
      fc.property(documentExpression, (expression) => {
        expectSameOutcome(
          () => compileGraphqlDocumentExpression(expression),
          () => {
            const ast = compileDocumentExpressionToAst(expression);
            return ast
              ? makeGraphqlSoupInput({ params: {}, body: { df: ast } }).initial
                  ?.filters?.documentFilter
              : undefined;
          }
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it('joins two compiled queries as bothTargetAsts does', () => {
    fc.assert(
      fc.property(queries, queries, (first, second) => {
        expectSameOutcome(
          () =>
            graphqlFiltersFromTrees(
              bothGraphqlFilterTrees(
                compileGraphqlFilterTrees(queryStateFrom(first)),
                compileGraphqlFilterTrees(queryStateFrom(second))
              )
            ),
          () =>
            filtersOnly(
              bothTargetAsts(
                compileToAst(queryStateFrom(first)),
                compileToAst(queryStateFrom(second))
              )
            )
        );
      }),
      { numRuns: Math.ceil(RUNS / 2), seed: SEED }
    );
  });
});

describe('soupInputFromQuery', () => {
  it('equals the REST translation of the whole first page input', () => {
    fc.assert(
      fc.property(queries, params, (query, restParams) => {
        expectSameOutcome(
          () => soupInputFromQuery(query, inputOptions(restParams)),
          () =>
            makeGraphqlSoupInput({
              params: restParams,
              body: compileToAst(queryStateFrom(query)),
            })
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it('continues a page as the REST translation does', () => {
    fc.assert(
      fc.property(params, (restParams) => {
        const query = defineQueryFilters({ include: { channelSeen: false } });
        // A continuation follows a first page the server accepted.
        fc.pre(
          !outcome(() =>
            soupInputFromQuery(query, inputOptions(restParams))
          ).startsWith('throws')
        );
        expectSameOutcome(
          () =>
            soupContinuationInput(
              soupInputFromQuery(query, inputOptions(restParams)).initial,
              'cursor-1'
            ),
          () =>
            makeGraphqlSoupInput({
              params: restParams,
              body: compileToAst(queryStateFrom(query)),
              cursor: 'cursor-1',
            })
        );
      }),
      { numRuns: Math.ceil(RUNS / 4), seed: SEED }
    );
  });

  it('keeps calendar events and channel threads scoped out by default', () => {
    expect(soupInputFromQuery({}, { limit: 1 })).toEqual({
      initial: {
        limit: 1,
        expand: true,
        filters: {
          calendarEventFilter: { literal: { id: NIL_UUID } },
          channelThreadFilter: { literal: { threadId: NIL_UUID } },
        },
      },
    });
  });
});

type CorpusEntry = {
  source: string;
  name?: string;
  kind: 'flat' | 'grouped';
  query?: Query;
  define?: Parameters<typeof defineQueryFilters>[1] | null;
  params?: SoupParams;
  json?: string;
  bytes?: number;
  sha256?: string;
};

const corpus: { entries: CorpusEntry[] } = JSON.parse(
  readFileSync(
    createRequire(import.meta.url).resolve(
      '../../../../lib/queries/soup/graphql/input-corpus.fixtures.json'
    ),
    { encoding: 'utf8' }
  )
);

describe('mapped field values', () => {
  // Fixed GraphQL literals for each value the shared mappers translate: the
  // differential above compares two compilers that share those mappers.
  const filtersOf = (include: Query['include']) =>
    compileGraphqlFilters(queryStateFrom(defineQueryFilters({ include })));

  it.each([
    [{ subType: ['task'] }, 'documentFilter', { literal: { subType: 'TASK' } }],
    [
      { subType: ['snippet'] },
      'documentFilter',
      { literal: { subType: 'SNIPPET' } },
    ],
    [
      { subType: ['skill'] },
      'documentFilter',
      { literal: { subType: 'SKILL' } },
    ],
    [
      { channelType: ['public'] },
      'channelFilter',
      { literal: { channelType: 'PUBLIC' } },
    ],
    [
      { channelType: ['private'] },
      'channelFilter',
      { literal: { channelType: 'PRIVATE' } },
    ],
    [
      { channelType: ['direct_message'] },
      'channelFilter',
      { literal: { channelType: 'DIRECT_MESSAGE' } },
    ],
    [
      { channelType: ['team'] },
      'channelFilter',
      { literal: { channelType: 'TEAM' } },
    ],
    [
      { emailShared: 'exclude' },
      'emailFilter',
      { tree: { literal: { shared: 'EXCLUDE' } } },
    ],
    [
      { emailShared: 'include' },
      'emailFilter',
      { tree: { literal: { shared: 'INCLUDE' } } },
    ],
    [
      { emailShared: 'only' },
      'emailFilter',
      { tree: { literal: { shared: 'ONLY' } } },
    ],
    [
      { callStatus: 'ATTENDED' },
      'callFilter',
      { literal: { status: 'ATTENDED' } },
    ],
    [{ callStatus: 'MISSED' }, 'callFilter', { literal: { status: 'MISSED' } }],
    [
      { callStatus: 'UNATTENDED' },
      'callFilter',
      { literal: { status: 'UNATTENDED' } },
    ],
  ] satisfies [FieldFilters, keyof GraphqlEntityFilterAst, unknown][])(
    'compiles %j to its GraphQL literal',
    (include, key, expected) => {
      expect(JSON.stringify(filtersOf(include)[key])).toBe(
        JSON.stringify(expected)
      );
    }
  );

  it.each([
    ['inbox', 'INBOX'],
    ['drafts', 'DRAFTS'],
    ['sent', 'SENT'],
    ['all', 'ALL'],
  ] as const)('sends the email view %s as %s', (emailView, expected) => {
    const query = defineQueryFilters({ include: { emailSeen: false } });
    expect(
      soupInputFromQuery({ ...query, emailView }, inputOptions({ limit: 20 }))
        .initial.emailView
    ).toBe(expected);
  });
});

describe('the recorded Soup input corpus', () => {
  const entries = corpus.entries.filter((entry) => entry.query);
  const query = (entry: CorpusEntry) =>
    entry.define
      ? defineQueryFilters(entry.query!, entry.define)
      : entry.query!;

  it('rebuilds every flat Query input byte for byte', () => {
    const flat = entries.filter((entry) => entry.kind === 'flat');
    expect(flat.length).toBeGreaterThan(100);
    const changed = flat.flatMap((entry) => {
      const json = JSON.stringify(
        soupInputFromQuery(query(entry), inputOptions(entry.params!))
      );
      const actual =
        entry.json === undefined
          ? {
              bytes: json.length,
              sha256: createHash('sha256').update(json).digest('hex'),
            }
          : { json };
      const expected =
        entry.json === undefined
          ? { bytes: entry.bytes, sha256: entry.sha256 }
          : { json: entry.json };
      return JSON.stringify(actual) === JSON.stringify(expected)
        ? []
        : [{ name: entry.name, actual, expected }];
    });
    expect(changed).toEqual([]);
  });

  it('rebuilds the filters of every grouped Query input recorded whole', () => {
    const grouped = entries.filter(
      (entry) => entry.kind === 'grouped' && entry.json !== undefined
    );
    expect(grouped.length).toBeGreaterThan(5);
    for (const entry of grouped) {
      expect(
        JSON.stringify(compileGraphqlFilters(queryStateFrom(query(entry))))
      ).toBe(JSON.stringify(JSON.parse(entry.json!).initial.filters));
    }
  });
});
