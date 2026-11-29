import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type { SoupAstItemsQuery, useSoupItemsQuery } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { EMPTY_TAG_FACET_CONTEXT } from '../../soup';
import type { CrmActivityViewState } from '../core/activity-view';
import type { CrmActivityTab } from '../core/navigation';
import { useCrmActivityQuery } from './activity';
import {
  buildCrmActivitySoupInput,
  crmActivityItemMatches,
} from './activity-options';
import { crmActivityCases } from './crm-input-cases.fixtures';

const tabs: CrmActivityTab[] = ['tasks', 'notes', 'calls', 'email'];

const lit = (literal: Record<string, unknown>) => ({ literal });
const and = (left: unknown, right: unknown) => ({ and: { left, right } });

describe('CRM activity queries', () => {
  it('sends the first page and input key each activity list sent before', () => {
    const cases = Object.entries(crmActivityCases());
    expect(cases.length).toBe(35);
    for (const [name, { tab, options, facetContext }] of cases)
      expect(
        firstPageRecord(buildCrmActivitySoupInput(tab, options, facetContext)),
        name
      ).toEqual(recordedFirstPage(name));
  });

  it.each(tabs)(
    'keeps %s within the GraphQL ingress budget without enumerating records',
    (tab) => {
      const input = buildCrmActivitySoupInput(tab);
      const pending: unknown[] = [input];
      let nodes = 0;
      while (pending.length) {
        const value = pending.pop();
        nodes++;
        if (value !== null && typeof value === 'object')
          pending.push(...Object.values(value));
      }
      expect(nodes).toBeLessThan(100);
      expect(input.filters?.crmAssociation).toEqual({ activity: true });
    }
  );

  it('uses the authorized activity scope without a generic property filter for calls', () => {
    const { filters } = buildCrmActivitySoupInput('calls');
    expect(filters?.crmAssociation).toEqual({ activity: true });
    expect(filters).not.toHaveProperty('callFilter');
    expect(filters).not.toHaveProperty('propertiesFilter');
  });

  it('keeps email in the viewer mailbox without excluding unlinked matching threads', () => {
    const input = buildCrmActivitySoupInput('email');
    expect(input.filters).not.toHaveProperty('emailFilter');
    expect(input.emailView).toBe('ALL');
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
      const createQuery = vi.fn<typeof useSoupItemsQuery>(() => query);
      const source = useCrmActivityQuery(createQuery, tab, userId);
      const [input, options] = createQuery.mock.calls[0];
      expect(options?.().enabled).toBe(false);
      setUserId('macro|viewer@example.com');
      expect(options?.().enabled).toBe(true);
      expect(input()).toEqual(buildCrmActivitySoupInput('tasks'));
      setTab('calls');
      expect(input()).toEqual(buildCrmActivitySoupInput('calls'));
      expect(source).toBe(query);
      expect(source.error).toBe(query.error);
      expect(source.refetch).toBe(query.refetch);
      expect(source.fetchNextPage).toBe(query.fetchNextPage);
      dispose();
    });
  });

  it('conjoins email filters without widening CRM scope or mailbox visibility', () => {
    const input = buildCrmActivitySoupInput('email', {
      search: '',
      facets: { read: ['unread'], done: ['not-done'] },
      sort: 'created_at',
      direction: 'asc',
      groupBy: 'none',
    });
    expect(input).toMatchObject({
      sortMethod: 'CREATED_AT',
      sortDirection: 'ASC',
      emailView: 'ALL',
      filters: { crmAssociation: { activity: true } },
    });
    expect(input.filters?.emailFilter).toEqual({
      tree: and(lit({ read: false }), lit({ inboxVisible: true })),
    });
    expect(input.filters?.emailFilter).not.toHaveProperty('crmScope');
    expect(input.filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
    const cleared = buildCrmActivitySoupInput('email', {
      search: '',
      facets: {},
      sort: 'updated_at',
      direction: 'desc',
      groupBy: 'date',
    });
    expect(cleared).toEqual(buildCrmActivitySoupInput('email'));
  });

  it('keeps the Notes subtype restriction when filtering by creator and tags', () => {
    const input = buildCrmActivitySoupInput(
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
    expect(input.filters?.crmAssociation).toEqual({ activity: true });
    expect(input.filters?.documentFilter).toEqual(
      and(
        buildCrmActivitySoupInput('notes').filters?.documentFilter,
        lit({ owner: 'macro|viewer@example.com' })
      )
    );
    expect(input.filters?.propertiesFilter).toEqual(
      lit({
        propertyDefinitionId: 'definition',
        value: { selectOption: 'tag' },
      })
    );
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
    const input: SoupInitialInput = buildCrmActivitySoupInput('email', options);
    expect(input).toEqual(buildCrmActivitySoupInput('email'));
  });
});
