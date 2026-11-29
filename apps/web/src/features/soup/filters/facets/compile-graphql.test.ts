import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { DRIVE_FACETS } from '@app/features/drive-view/filters/drive-facets';
import { EMAIL_FACETS } from '@app/features/email-view/filters/email-facets';
import { HOME_FACETS } from '@app/features/home/home-facets';
import {
  TASK_FACETS,
  TASK_VIEWER,
} from '@app/features/tasks-view/filters/task-facets';
import {
  makeGraphqlGroupedSoupInput,
  makeGraphqlSoupInput,
} from '@queries/soup/graphql/ast';
import { jsonDepth } from '@queries/soup/graphql/filter-ast';
import type { GroupByField } from '@queries/soup/grouped/types';
import type { SoupAstBody, SoupParams } from '@queries/soup/items';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import { and, eq, not, or, type TargetExpr } from './clause';
import { compileClause, compileFacets, confine, mergeAst } from './compile';
import {
  compileGraphqlClause,
  compileGraphqlFacets,
  type FacetFilterTrees,
  graphqlFiltersFromFacetTrees,
  mergeGraphqlFacetTrees,
} from './compile-graphql';
import { FILTER_TARGETS, TARGETS, type Target } from './constants';
import type { Facet, FacetClause, FacetSelection } from './types';

/**
 * The GraphQL facet compiler against the REST compiler and translator it
 * replaces: for every facet state, the JSON of the GraphQL filters equals the
 * JSON of the REST body translated by `makeGraphqlSoupInput`, key order and
 * depth-62 regrouping included, and one fails exactly when the other does, in the same way (`expectSameOutcome`).
 * Live lists key their freshness and the persisted normalized cache on this
 * JSON.
 */
const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);

const uuid = (n: number) =>
  `00000000-0000-4000-8000-${n.toString(16).padStart(12, '0')}`;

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

const restFilters = (body: SoupAstBody) =>
  makeGraphqlSoupInput({ params: {}, body }).initial?.filters;

// Values a persisted or hand-built clause can hold that no picker writes.
const invalid = fc.constantFrom<unknown>(
  undefined,
  null,
  'bogus',
  7,
  true,
  {},
  ['bogus']
);
const sometimesInvalid = (valid: fc.Arbitrary<unknown>) =>
  fc.oneof({ weight: 20, arbitrary: valid }, { weight: 1, arbitrary: invalid });

const id = fc.nat({ max: 40 }).map(uuid);
const isoDate = fc.constantFrom(
  '2026-01-01T00:00:00.000Z',
  '2026-06-15T12:30:00.000Z',
  '2026-11-29T08:00:00.000Z'
);
const dateBound = fc.oneof(
  { weight: 8, arbitrary: isoDate },
  { weight: 1, arbitrary: fc.constantFrom<unknown>(7, '', null, true) }
);
const dateRange = fc.record(
  { gt: dateBound, gte: dateBound, lt: dateBound, lte: dateBound },
  { requiredKeys: [] }
);
const property = fc.record({
  propertyId: sometimesInvalid(id),
  type: fc.constantFrom('select', 'entity', 'date'),
  value: sometimesInvalid(id),
});

/** Values a field takes, by name where the field names a closed set. */
const FIELD_VALUES: Record<string, fc.Arbitrary<unknown>> = {
  fileType: fc.constantFrom('pdf', 'md', 'canvas'),
  fileAssoc: fc.constantFrom('assoc:code', 'assoc:other', 'assoc:pdf', 'x'),
  subType: fc.constantFrom('task', 'snippet', 'skill', 'note'),
  emailShared: fc.constantFrom('exclude', 'include', 'only', 'all'),
  emailAttachment: fc.constantFrom('pdf', 'image', 'document', 'zip'),
  emailSubject: fc.constantFrom('hello', 'report'),
  emailSender: fc.constantFrom('someone', 'example.com'),
  emailSenderAddress: fc.constant('someone@example.com'),
  emailRecipientAddress: fc.constant('someone@example.com'),
  emailCcAddress: fc.constant('someone@example.com'),
  emailBccAddress: fc.constant('someone@example.com'),
  emailSenderDomain: fc.constant('example.com'),
  emailRecipientDomain: fc.constant('example.com'),
  emailCcDomain: fc.constant('example.com'),
  emailBccDomain: fc.constant('example.com'),
  channelType: fc.constantFrom('public', 'private', 'direct_message', 'team'),
  callStatus: fc.constantFrom('ATTENDED', 'MISSED', 'UNATTENDED', 'LOST'),
  foreignEntitySource: fc.constant('github_pull_request'),
  githubPullRequestRepositoryId: fc.constantFrom<unknown>('123', 456, '0', -1),
  githubPullRequestStatus: fc.constantFrom('open', 'closed', 'merged'),
  githubPullRequestReviewStatus: fc.constantFrom(
    'none',
    'required',
    'approved',
    'changes_requested'
  ),
  githubPullRequestLabel: fc.constant('bug'),
  agentSessionSource: fc.constantFrom('user', 'agent', 'routine', 'bot'),
  agentSessionVisibility: fc.constantFrom('listed', 'unlisted', 'hidden'),
  channelThreadParticipantId: fc.constant('macro|viewer@example.com'),
  properties: property,
};

function fieldValue(target: Target, field: string): fc.Arbitrary<unknown> {
  const fields = FILTER_TARGETS[target] as Record<
    string,
    { compile?: string; domain?: unknown[] }
  >;
  const meta = fields[field];
  const named = FIELD_VALUES[field];
  if (named) return sometimesInvalid(named);
  if (meta.compile === 'unit') return sometimesInvalid(fc.boolean());
  if (meta.compile === 'dateRange') return sometimesInvalid(dateRange);
  if (meta.domain) return sometimesInvalid(fc.constantFrom(...meta.domain));
  return sometimesInvalid(id);
}

const leaf = (target: Target): fc.Arbitrary<TargetExpr> => {
  const fields = Object.keys(FILTER_TARGETS[target]);
  return fc.oneof(
    {
      weight: 30,
      arbitrary: fc
        .constantFrom(...fields)
        .chain((field) =>
          fieldValue(target, field).map((value) => eq(field, value))
        ),
    },
    // A property leaf outside `propf`, and a field the target lacks.
    { weight: 1, arbitrary: property.map((value) => eq('properties', value)) },
    { weight: 1, arbitrary: id.map((value) => eq('bogusField', value)) }
  );
};

const exprCache = new Map<Target, fc.Arbitrary<TargetExpr>>();
function expr(target: Target): fc.Arbitrary<TargetExpr> {
  const cached = exprCache.get(target);
  if (cached) return cached;
  const { tree } = fc.letrec<{ tree: TargetExpr }>((tie) => ({
    tree: fc.oneof(
      { depthSize: 'small', withCrossShrink: true },
      { weight: 6, arbitrary: leaf(target) },
      { weight: 1, arbitrary: tie('tree').map(not) },
      {
        weight: 1,
        arbitrary: fc
          .array(tie('tree'), { maxLength: 3 })
          .map((exprs) => and(...exprs)),
      },
      {
        weight: 1,
        arbitrary: fc
          .array(tie('tree'), { maxLength: 3 })
          .map((exprs) => or(...exprs)),
      }
    ),
  }));
  exprCache.set(target, tree);
  return tree;
}

// Facet leaves are mostly properties: real `propf` clauses hold only those.
const propertyLeaf = property.map((value) => eq('properties', value));

const facetClause: fc.Arbitrary<FacetClause> = fc
  .uniqueArray(fc.constantFrom(...TARGETS), { maxLength: 4 })
  .chain((targets) =>
    fc.tuple(
      ...targets.map((target) =>
        (target === 'propf'
          ? fc.oneof(propertyLeaf, expr(target))
          : expr(target)
        ).map((value) => [target, value] as const)
      )
    )
  )
  .map((entries) => Object.fromEntries(entries) as FacetClause);

type GeneratedFacet = { facet: Facet; pick: string[] };

const generatedFacet = (index: number): fc.Arbitrary<GeneratedFacet> =>
  fc
    .record({
      mode: fc.constantFrom<'and' | 'or' | 'fn-or'>('and', 'or', 'fn-or'),
      restrict: fc.boolean(),
      options: fc.array(
        fc.oneof(
          { weight: 6, arbitrary: facetClause },
          { weight: 1, arbitrary: fc.constant(undefined) }
        ),
        { maxLength: 4 }
      ),
      resolver: fc.boolean(),
      builder: fc.boolean(),
      pick: fc.array(fc.nat({ max: 5 }), { maxLength: 5 }),
    })
    .map(({ mode, restrict, options, resolver, builder, pick }) => {
      const list = options.map((optionClause, option) => ({
        id: `option-${option}`,
        // Clauses written with the builder resolve per compile.
        clause:
          builder && optionClause
            ? () => structuredClone(optionClause)
            : optionClause,
      }));
      const facet: Facet = {
        id: `facet-${index}`,
        mode: mode === 'fn-or' ? () => 'or' : mode,
        restrict,
        options: resolver
          ? (optionId) => list.find((option) => option.id === optionId)
          : list,
      };
      return { facet, pick: pick.map((option) => `option-${option}`) };
    });

const facetState = fc.record({
  facets: fc
    .nat({ max: 3 })
    .chain((count) =>
      fc.tuple(...Array.from({ length: count }, (_, i) => generatedFacet(i)))
    ),
  base: fc.option(fc.record({ clause: facetClause, confine: fc.boolean() }), {
    nil: undefined,
  }),
  baseFirst: fc.boolean(),
  // Callers drop whole targets after compiling (Home drops `if`).
  drop: fc.uniqueArray(fc.constantFrom(...TARGETS), { maxLength: 2 }),
});

type FacetState = typeof facetState extends fc.Arbitrary<infer T> ? T : never;

function selectionOf(facets: GeneratedFacet[]): FacetSelection {
  return Object.fromEntries(facets.map(({ facet, pick }) => [facet.id, pick]));
}

function baseClause(state: FacetState): FacetClause | undefined {
  if (!state.base) return undefined;
  return state.base.confine ? confine(state.base.clause) : state.base.clause;
}

function restBody(state: FacetState): SoupAstBody {
  const facets = state.facets.map(({ facet }) => facet);
  const compiled = compileFacets(selectionOf(state.facets), facets, undefined);
  const clause = baseClause(state);
  const body: SoupAstBody = { ...compiled };
  const merged = clause
    ? state.baseFirst
      ? mergeAst(compileClause(clause), compiled)
      : mergeAst(compiled, compileClause(clause))
    : body;
  for (const target of state.drop) delete merged[target];
  return merged;
}

function graphqlTrees(state: FacetState): FacetFilterTrees {
  const facets = state.facets.map(({ facet }) => facet);
  const compiled = compileGraphqlFacets(
    selectionOf(state.facets),
    facets,
    undefined
  );
  const clause = baseClause(state);
  const merged = clause
    ? state.baseFirst
      ? mergeGraphqlFacetTrees(compileGraphqlClause(clause), compiled)
      : mergeGraphqlFacetTrees(compiled, compileGraphqlClause(clause))
    : compiled;
  for (const target of state.drop) delete merged[target];
  return merged;
}

describe('compileGraphqlFacets', () => {
  it('equals the REST translation for every facet state', () => {
    fc.assert(
      fc.property(facetState, (state) => {
        expectSameOutcome(
          () => graphqlFiltersFromFacetTrees(graphqlTrees(state)),
          () => restFilters(restBody(state))
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it('equals the REST translation for clauses alone, confined or not', () => {
    fc.assert(
      fc.property(facetClause, fc.boolean(), (clause, confined) => {
        const input = confined ? confine(clause) : clause;
        expectSameOutcome(
          () => graphqlFiltersFromFacetTrees(compileGraphqlClause(input)),
          () => restFilters(compileClause(input))
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it.each([0, 1, 30, 31, 61, 62, 63, 500])(
    'equals the REST translation for %i options on one target',
    (count) => {
      const facet: Facet = {
        id: 'channels',
        mode: 'or',
        restrict: true,
        options: (optionId) => ({
          id: optionId,
          clause: {
            chanf: eq('channelId', optionId),
            df: not(eq('documentId', optionId)),
          },
        }),
      };
      const selection = {
        channels: Array.from({ length: count }, (_, i) => uuid(i)),
      };
      expectSameOutcome(
        () =>
          graphqlFiltersFromFacetTrees(
            compileGraphqlFacets(selection, [facet], undefined)
          ),
        () => restFilters(compileFacets(selection, [facet], undefined))
      );
    }
  );

  it('regroups only above the depth limit', () => {
    const channelFilter = (count: number) =>
      graphqlFiltersFromFacetTrees(
        compileGraphqlFacets(
          { channels: Array.from({ length: count }, (_, i) => uuid(i)) },
          [
            {
              id: 'channels',
              mode: 'or',
              options: (optionId) => ({
                id: optionId,
                clause: { chanf: eq('channelId', optionId) },
              }),
            },
          ],
          undefined
        )
      ).channelFilter;
    // 30 chained options encode at depth 61 and keep their right-nested shape.
    expect(jsonDepth(channelFilter(30))).toBe(61);
    expect(channelFilter(30)).toMatchObject({ or: { left: { literal: {} } } });
    // 31 would encode at depth 63, so they regroup into a balanced tree.
    expect(jsonDepth(channelFilter(31))).toBe(13);
  });

  it('throws only for a rejected target that is still sent', () => {
    const clause: FacetClause = {
      chanf: eq('channelType', 'bogus'),
      df: eq('documentId', uuid(1)),
    };
    expect(() =>
      graphqlFiltersFromFacetTrees(compileGraphqlClause(clause))
    ).toThrow('unsupported channelType');
    const { chanf: _chanf, ...sent } = compileGraphqlClause(clause);
    expect(graphqlFiltersFromFacetTrees(sent)).toEqual({
      documentFilter: { literal: { id: uuid(1) } },
    });
  });
});

describe('mapped facet values', () => {
  // Fixed GraphQL literals for each value the shared mappers translate: the
  // differentials compare two compilers that share those mappers.
  it.each([
    [
      { ef: eq('emailShared', 'exclude') },
      { emailFilter: { tree: { literal: { shared: 'EXCLUDE' } } } },
    ],
    [
      { ef: eq('emailShared', 'include') },
      { emailFilter: { tree: { literal: { shared: 'INCLUDE' } } } },
    ],
    [
      { ef: eq('emailShared', 'only') },
      { emailFilter: { tree: { literal: { shared: 'ONLY' } } } },
    ],
    [
      { ef: eq('emailAttachment', 'pdf') },
      { emailFilter: { tree: { literal: { attachment: 'PDF' } } } },
    ],
    [
      { ef: eq('emailAttachment', 'image') },
      { emailFilter: { tree: { literal: { attachment: 'IMAGE' } } } },
    ],
    [
      { ef: eq('emailAttachment', 'document') },
      { emailFilter: { tree: { literal: { attachment: 'DOCUMENT' } } } },
    ],
    [
      { ghprf: eq('githubPullRequestStatus', 'open') },
      { githubPullRequestFilter: { literal: { status: 'OPEN' } } },
    ],
    [
      { ghprf: eq('githubPullRequestStatus', 'closed') },
      { githubPullRequestFilter: { literal: { status: 'CLOSED' } } },
    ],
    [
      { ghprf: eq('githubPullRequestStatus', 'merged') },
      { githubPullRequestFilter: { literal: { status: 'MERGED' } } },
    ],
    [
      { ghprf: eq('githubPullRequestReviewStatus', 'none') },
      { githubPullRequestFilter: { literal: { reviewStatus: 'NONE' } } },
    ],
    [
      { ghprf: eq('githubPullRequestReviewStatus', 'required') },
      { githubPullRequestFilter: { literal: { reviewStatus: 'REQUIRED' } } },
    ],
    [
      { ghprf: eq('githubPullRequestReviewStatus', 'approved') },
      { githubPullRequestFilter: { literal: { reviewStatus: 'APPROVED' } } },
    ],
    [
      { ghprf: eq('githubPullRequestReviewStatus', 'changes_requested') },
      {
        githubPullRequestFilter: {
          literal: { reviewStatus: 'CHANGES_REQUESTED' },
        },
      },
    ],
  ] satisfies [FacetClause, unknown][])(
    'compiles %j to its GraphQL literal',
    (clause, expected) => {
      expect(
        JSON.stringify(
          graphqlFiltersFromFacetTrees(compileGraphqlClause(clause))
        )
      ).toBe(JSON.stringify(expected));
    }
  );
});

type ViewFacets = {
  name: string;
  facets: Facet<never, never>[];
  ids: Record<string, string[]>;
  context: unknown;
};

const TAG_IDS = [uuid(30), uuid(31)];
const tagContext = {
  tagPropertyDefinitionByOptionId: new Map([
    [TAG_IDS[0], uuid(32)],
    [TAG_IDS[1], uuid(33)],
  ]),
};

function optionIds(facet: Facet<never, never>): string[] {
  return typeof facet.options === 'function'
    ? []
    : facet.options.map((option) => option.id);
}

const VIEW_FACETS: ViewFacets[] = [
  {
    name: 'home',
    facets: HOME_FACETS as Facet<never, never>[],
    ids: {},
    context: {},
  },
  {
    name: 'drive',
    facets: DRIVE_FACETS as Facet<never, never>[],
    ids: { 'created-by': [uuid(1), uuid(2)], tags: TAG_IDS },
    context: tagContext,
  },
  {
    name: 'email',
    facets: EMAIL_FACETS as Facet<never, never>[],
    ids: { tags: TAG_IDS, labels: ['label-1', 'label-2'] },
    context: tagContext,
  },
  {
    name: 'tasks',
    facets: TASK_FACETS as Facet<never, never>[],
    ids: {
      status: ['in-progress', 'completed', uuid(3)],
      priority: ['urgent', 'low', uuid(4)],
      assignees: [TASK_VIEWER, uuid(5)],
      'created-by': [TASK_VIEWER, uuid(6)],
      project: [uuid(7), 'not-a-guid'],
      tags: TAG_IDS,
    },
    context: { ...tagContext, viewerId: 'macro|viewer@example.com' },
  },
];

describe.each(VIEW_FACETS)('the $name facets', (view) => {
  const selection = fc
    .record(
      Object.fromEntries(
        view.facets.map((facet) => [
          facet.id,
          fc.subarray([
            ...optionIds(facet),
            ...(view.ids[facet.id] ?? []),
            'unknown-option',
          ]),
        ])
      ),
      { requiredKeys: [] }
    )
    .map((picked) => picked as FacetSelection);

  it('compile as the REST translation does', () => {
    fc.assert(
      fc.property(selection, (picked: FacetSelection) => {
        expectSameOutcome(
          () =>
            graphqlFiltersFromFacetTrees(
              compileGraphqlFacets(picked, view.facets, view.context as never)
            ),
          () =>
            restFilters(
              compileFacets(picked, view.facets, view.context as never)
            )
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });
});

type FacetCase =
  | { clause: FacetClause; confine: boolean }
  | {
      facets: {
        mode: 'and' | 'or';
        restrict: boolean;
        options: FacetClause[];
        pick: number[];
      }[];
      merge?: FacetClause;
    };

type CorpusEntry = {
  source: string;
  name?: string;
  kind: 'flat' | 'grouped';
  facet?: FacetCase;
  params?: SoupParams;
  groupBy?: GroupByField;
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

/** A recorded facet case through the GraphQL compiler. */
function corpusTrees(facetCase: FacetCase): FacetFilterTrees {
  if ('clause' in facetCase) {
    return compileGraphqlClause(
      facetCase.confine ? confine(facetCase.clause) : facetCase.clause
    );
  }
  const facets: Facet[] = facetCase.facets.map((facet, index) => ({
    id: `facet-${index}`,
    mode: facet.mode,
    restrict: facet.restrict,
    options: facet.options.map((clause, option) => ({
      id: `option-${option}`,
      clause,
    })),
  }));
  const selection = Object.fromEntries(
    facetCase.facets.map((facet, index) => [
      `facet-${index}`,
      facet.pick.map((option) => `option-${option}`),
    ])
  );
  const compiled = compileGraphqlFacets(selection, facets, undefined);
  return facetCase.merge
    ? mergeGraphqlFacetTrees(compiled, compileGraphqlClause(facetCase.merge))
    : compiled;
}

describe('the recorded Soup input corpus', () => {
  const entries = corpus.entries.filter((entry) => entry.facet);

  it('rebuilds every facet input byte for byte', () => {
    expect(entries.length).toBeGreaterThan(100);
    const changed = entries.flatMap((entry) => {
      const filters = graphqlFiltersFromFacetTrees(corpusTrees(entry.facet!));
      // The page arguments around the filters, which this compiler does not
      // build; `filters` is the input's last key.
      const args = { params: entry.params!, body: {} };
      const input =
        entry.kind === 'grouped'
          ? makeGraphqlGroupedSoupInput({ ...args, groupBy: entry.groupBy! })
          : makeGraphqlSoupInput(args);
      input.initial!.filters = filters;
      const json = JSON.stringify(input);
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
});
