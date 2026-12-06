import { describe, expect, it } from 'vitest';
import {
  clause,
  compileGraphqlClause,
  compileGraphqlFacets,
  confine,
  type Facet,
  type FacetClause,
  type FacetOption,
  graphqlFiltersFromFacetTrees,
  NIL_UUID,
} from '.';

type Item = { status: string };
type Context = { propertyId: string };
type Option = FacetOption<Item, Context>;

const selectClause = (propertyId: string, optionId: string): FacetClause => ({
  propf: clause.eq('properties', {
    propertyId,
    type: 'select',
    value: optionId,
  }),
});

const facets: Facet<Item, Context, Option>[] = [
  {
    id: 'status',
    mode: 'or',
    options: [
      { id: 'open', clause: selectClause('status-property', 'open-option') },
      {
        id: 'closed',
        clause: selectClause('status-property', 'closed-option'),
      },
    ],
  },
  {
    id: 'priority',
    mode: 'or',
    options: (optionId, context) => ({
      id: optionId,
      clause: selectClause(context.propertyId, optionId),
    }),
  },
];

const confinedFacet: Facet<Item, undefined> = {
  id: 'type',
  mode: 'or',
  options: [
    {
      id: 'documents',
      clause: confine({ df: clause.eq('subType', 'task') }),
    },
    {
      id: 'email',
      clause: confine({ ef: clause.eq('emailSeen', false) }),
    },
  ],
};

const propertyLiteral = (
  propertyDefinitionId: string,
  selectOption: string
) => ({
  literal: { propertyDefinitionId, value: { selectOption } },
});

const filtersOf = <TContext>(
  selection: Record<string, string[]>,
  facetList: Facet<Item, TContext>[],
  context: TContext
) =>
  graphqlFiltersFromFacetTrees(
    compileGraphqlFacets(selection, facetList, context)
  );

describe('facet compiler', () => {
  it('combines options with the facet mode and facets with AND', () => {
    expect(
      filtersOf({ status: ['open', 'closed'], priority: ['high'] }, facets, {
        propertyId: 'priority-property',
      }).propertiesFilter
    ).toEqual({
      and: {
        left: {
          or: {
            left: propertyLiteral('status-property', 'closed-option'),
            right: propertyLiteral('status-property', 'open-option'),
          },
        },
        right: propertyLiteral('priority-property', 'high'),
      },
    });
  });

  it('leaves unknown facets and unresolved options inert', () => {
    expect(
      filtersOf({ unknown: ['value'], status: ['missing'] }, facets, {
        propertyId: 'priority-property',
      })
    ).toEqual({});
  });

  it('leaves unresolved restricting options inert', () => {
    expect(
      filtersOf(
        { type: ['missing'] },
        [
          {
            id: 'type',
            mode: 'or',
            restrict: true,
            options: [
              {
                id: 'documents',
                clause: { df: clause.eq('documentId', ['document-id']) },
              },
            ],
          },
        ],
        undefined
      )
    ).toEqual({});
  });

  it('keeps each target admitted by confined OR options', () => {
    const result = filtersOf(
      { type: ['documents', 'email'] },
      [confinedFacet],
      undefined
    );

    expect(result.documentFilter).toEqual({
      or: {
        left: { literal: { subType: 'TASK' } },
        right: { literal: { id: NIL_UUID } },
      },
    });
    expect(result.emailFilter).toEqual({
      tree: {
        or: {
          left: { literal: { threadId: NIL_UUID } },
          right: { literal: { read: false } },
        },
      },
    });
  });
});

describe('GitHub repository ID precision', () => {
  const compileRepository = (value: unknown) =>
    filtersOf(
      { repository: ['selected'] },
      [
        {
          id: 'repository',
          mode: 'or',
          options: [
            {
              id: 'selected',
              clause: {
                ghprf: clause.eq('githubPullRequestRepositoryId', value),
              },
            },
          ],
        },
      ],
      undefined
    );

  it.each(['42', 42, '9007199254740991'])(
    'preserves a safely representable ID: %s',
    (id) => {
      expect(compileRepository(id)).toEqual({
        githubPullRequestFilter: { literal: { repositoryId: String(id) } },
      });
    }
  );

  it.each([
    '9007199254740993',
    '9223372036854775807',
    9007199254740992,
    '1.5',
    '',
    null,
  ])('rejects IDs instead of silently rounding or coercing: %s', (id) => {
    expect(() => compileRepository(id)).toThrow(
      'GitHub repository ID must be a positive safe integer'
    );
  });
});

describe('email subject and domain fields', () => {
  const emailFilterOf = (facetClause: FacetClause) =>
    graphqlFiltersFromFacetTrees(compileGraphqlClause(facetClause)).emailFilter;

  it('compile to the subject and domain literals', () => {
    expect(emailFilterOf({ ef: clause.eq('emailSubject', 'FYI') })).toEqual({
      tree: { literal: { subject: 'FYI' } },
    });
    for (const [field, literal] of [
      ['emailSenderDomain', 'sender'],
      ['emailRecipientDomain', 'recipient'],
      ['emailCcDomain', 'cc'],
      ['emailBccDomain', 'bcc'],
    ] as const) {
      expect(emailFilterOf({ ef: clause.eq(field, 'acme.com') })).toEqual({
        tree: { literal: { [literal]: { domain: 'acme.com' } } },
      });
    }
  });
});
