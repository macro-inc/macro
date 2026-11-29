import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import type {
  SoupAstItemsQuery,
  useSoupAstItemsQuery,
} from '@queries/soup/items';
import fc from 'fast-check';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { DRIVE_FACETS } from '../../drive-view/filters/drive-facets';
import { EMAIL_FACETS } from '../../email-view/filters/email-facets';
import {
  EMPTY_TAG_FACET_CONTEXT,
  type FacetSelection,
  type TagFacetContext,
} from '../../soup';
import type { CrmActivityViewState } from '../core/activity-view';
import type { CrmActivityTab } from '../core/navigation';
import { useCrmActivityQuery } from './activity';
import { crmActivityBody } from './activity-filter';
import {
  buildCrmActivityQuery,
  buildCrmActivitySoupInput,
  crmActivityItemMatches,
} from './activity-options';

const tabs: CrmActivityTab[] = ['tasks', 'notes', 'calls', 'email'];

describe('CRM activity queries', () => {
  it.each(tabs)(
    'keeps %s within the GraphQL ingress budget without enumerating records',
    (tab) => {
      const input = makeGraphqlSoupInput({
        params: { limit: 100, sort_method: 'updated_at' },
        body: crmActivityBody(tab),
      });
      const pending: unknown[] = [input];
      let nodes = 0;
      while (pending.length) {
        const value = pending.pop();
        nodes++;
        if (value !== null && typeof value === 'object')
          pending.push(...Object.values(value));
      }
      expect(nodes).toBeLessThan(100);
      expect(input).toMatchObject({
        initial: { filters: { crmAssociation: { activity: true } } },
      });
    }
  );

  it('uses the authorized activity scope without a generic property filter for calls', () => {
    const body = crmActivityBody('calls');
    expect(body.crma).toBe('activity');
    expect(body).not.toHaveProperty('callf');
    expect(body).not.toHaveProperty('propf');
  });

  it('keeps email in the viewer mailbox without excluding unlinked matching threads', () => {
    const body = crmActivityBody('email');
    expect(body).not.toHaveProperty('ef');
    expect(body).not.toHaveProperty('ecd');
    expect(body).not.toHaveProperty('eca');
    expect(body.emailView).toBe('all');
  });

  it('starts with the authenticated viewer and delegates errors, retries, and paging to Soup', () => {
    createRoot((dispose) => {
      const [userId, setUserId] = createSignal<string>();
      const [tab, setTab] = createSignal<CrmActivityTab>('tasks');
      const query: SoupAstItemsQuery = {
        data: undefined,
        error: new Error('Request failed'),
        isPending: false,
        isLoading: false,
        isFetching: false,
        isPlaceholderData: false,
        isFetchingNextPage: false,
        isFetchNextPageError: false,
        isEnabled: true,
        hasNextPage: false,
        hasPageData: false,
        fetchNextPage: vi.fn(async () => {}),
        refetch: vi.fn(async () => {}),
        resetToInitialPage: vi.fn(),
        refresh: vi.fn(async () => {}),
      };
      const createQuery = vi.fn<typeof useSoupAstItemsQuery>(() => query);
      const source = useCrmActivityQuery(createQuery, tab, userId);
      const [args, options] = createQuery.mock.calls[0];
      expect(options?.().enabled).toBe(false);
      setUserId('macro|viewer@example.com');
      expect(options?.().enabled).toBe(true);
      expect(args().body).toEqual(crmActivityBody('tasks'));
      setTab('calls');
      expect(args().body).toEqual(crmActivityBody('calls'));
      expect(source).toBe(query);
      expect(source.error).toBe(query.error);
      expect(source.refetch).toBe(query.refetch);
      expect(source.fetchNextPage).toBe(query.fetchNextPage);
      dispose();
    });
  });
  it('conjoins email filters without widening CRM scope or mailbox visibility', () => {
    const query = buildCrmActivityQuery('email', {
      search: '',
      facets: { read: ['unread'], done: ['not-done'] },
      sort: 'created_at',
      direction: 'asc',
      groupBy: 'none',
    });
    expect(query.body).toMatchObject({ crma: 'activity', emailView: 'all' });
    expect(query.body?.ef).toEqual({
      '&': [{ l: { Read: false } }, { l: { InboxVisible: true } }],
    });
    expect(query.body?.df).toEqual(crmActivityBody('email').df);
    expect(query.body).not.toHaveProperty('ecd');
    expect(query.body).not.toHaveProperty('eca');
    expect(query.params).toMatchObject({
      sort_method: 'created_at',
      sort_direction: 'asc',
    });
    const cleared = buildCrmActivityQuery('email', {
      search: '',
      facets: {},
      sort: 'updated_at',
      direction: 'desc',
      groupBy: 'date',
    });
    expect(cleared.body).toEqual(crmActivityBody('email'));
  });

  it('keeps the Notes subtype restriction when filtering by creator and tags', () => {
    const query = buildCrmActivityQuery(
      'notes',
      {
        search: '',
        facets: { 'created-by': ['macro|viewer@example.com'], tags: ['tag'] },
        sort: 'updated_at',
        direction: 'desc',
        groupBy: 'date',
      },
      { tagPropertyDefinitionByOptionId: new Map([['tag', 'definition']]) }
    );
    expect(query.body).toMatchObject({ crma: 'activity' });
    expect(query.body?.df).toEqual({
      '&': [
        crmActivityBody('notes').df,
        { l: { o: 'macro|viewer@example.com' } },
      ],
    });
    expect(query.body?.propf).toEqual({
      l: { pd: 'definition', v: { so: 'tag' } },
    });
  });

  it('applies attachment filters locally without changing the server scope', () => {
    const options: CrmActivityViewState = {
      search: '',
      facets: { attachments: ['attachment-pdf'] },
      sort: 'updated_at',
      direction: 'desc',
      groupBy: 'date',
    };
    expect(
      crmActivityItemMatches(
        {
          id: 'email',
          type: 'email',
          name: 'Message',
          ownerId: '',
          createdAt: '2026-01-01',
          updatedAt: '2026-01-01',
          isRead: false,
          isDraft: false,
          isImportant: false,
          done: false,
          senderEmail: 'person@example.com',
          participants: [],
        },
        'email',
        options,
        EMPTY_TAG_FACET_CONTEXT
      )
    ).toBe(false);
    expect(buildCrmActivityQuery('email', options).body).toEqual(
      crmActivityBody('email')
    );
  });
});

const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);

const uuid = (n: number) =>
  `00000000-0000-4000-8000-${n.toString(16).padStart(12, '0')}`;

const TAG_IDS = [uuid(30), uuid(31)];

const tagContext: TagFacetContext = {
  tagPropertyDefinitionByOptionId: new Map([[TAG_IDS[0], uuid(32)]]),
};

/** JSON, or that the build threw. */
function outcome(run: () => unknown): string {
  try {
    return JSON.stringify(run());
  } catch {
    return 'throws';
  }
}

function selections(
  facets: { id: string; options: unknown }[],
  ids: Record<string, string[]>
): fc.Arbitrary<FacetSelection> {
  return fc
    .record(
      Object.fromEntries(
        facets.map((facet) => [
          facet.id,
          fc.subarray([
            ...(Array.isArray(facet.options)
              ? facet.options.map((option: { id: string }) => option.id)
              : []),
            ...(ids[facet.id] ?? []),
            'unknown-option',
          ]),
        ])
      ),
      { requiredKeys: [] }
    )
    .map((picked) => picked as FacetSelection);
}

describe('buildCrmActivitySoupInput', () => {
  const states = (facets: fc.Arbitrary<FacetSelection>) =>
    fc.record({
      search: fc.constant(''),
      facets,
      sort: fc.constantFrom(
        'updated_at' as const,
        'created_at' as const,
        'viewed_at' as const
      ),
      direction: fc.constantFrom('desc' as const, 'asc' as const),
      groupBy: fc.constant('none' as const),
    });
  const email = states(
    selections(EMAIL_FACETS, { tags: TAG_IDS, labels: ['label-1'] })
  );
  const drive = states(
    selections(DRIVE_FACETS, { 'created-by': [uuid(1)], tags: TAG_IDS })
  );

  it.each(tabs)('equals the REST translation of the %s tab', (tab) => {
    fc.assert(
      fc.property(
        fc.option(tab === 'email' ? email : drive, { nil: undefined }),
        (options) => {
          expect(
            outcome(() => buildCrmActivitySoupInput(tab, options, tagContext))
          ).toBe(
            outcome(() =>
              makeGraphqlSoupInput(
                buildCrmActivityQuery(tab, options, tagContext)
              )
            )
          );
        }
      ),
      { numRuns: RUNS, seed: SEED }
    );
  });
});
