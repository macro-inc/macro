import {
  createTagFacetContext,
  EMPTY_TAG_FACET_CONTEXT,
} from '@app/features/soup';
import type { EntityData, WithNotification } from '@entity';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';
import { describe, expect, it, vi } from 'vitest';
import { EMAIL_TAB_IDS } from '../constants';
import type { EmailSearchScope } from '../search/email-search-scope';
import type { EmailViewConditions } from '../types';
import { emailInputCases } from './email-input-cases.fixtures';
import {
  buildEmailSoupInput,
  type EmailQueryContext,
  type EmailSavedViewScope,
  emailViewForTab,
} from './email-query';
import { groupEmailEntitiesByDate } from './email-results';
import {
  buildEmailSearchRequest,
  type EmailSearchContext,
} from './email-search';

vi.mock('@app/features/soup', async () => ({
  ...(await import('@app/features/soup/filters')),
}));
vi.mock('@entity', async () => ({
  ...(await import('@entity/types/entity')),
  ...(await import('@entity/utils/notification')),
  ...(await import('@entity/utils/task-properties')),
}));
vi.mock('@notifications', async () => await import('@notifications/types'));

// The soup barrel these pull in transitively imports the websocket client
// modules, which open real sockets at module scope and reject under jsdom.
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

const NIL = '00000000-0000-0000-0000-000000000000';

const serialize = (value: unknown) => JSON.stringify(value);

const contextFor = (
  overrides: Partial<EmailQueryContext> = {}
): EmailQueryContext => ({
  tab: 'all',
  inboxIds: undefined,
  facets: {},
  facetContext: EMPTY_TAG_FACET_CONTEXT,
  ...overrides,
});

const TAG_SETS = [
  {
    scope: 'user',
    definition: { id: 'tag-definition' },
    options: [
      {
        id: 'invoices',
        propertyDefinitionId: 'tag-definition',
        displayOrder: 0,
        value: { type: 'string', value: 'Invoices' },
      },
    ],
  },
] as TagSetResponse[];

describe('buildEmailSoupInput', () => {
  const inputFor = (
    overrides: Partial<EmailQueryContext> = {},
    admittedIds?: readonly string[]
  ) => buildEmailSoupInput(contextFor(overrides), admittedIds);
  const treeOf = (
    overrides: Partial<EmailQueryContext> = {},
    admittedIds?: readonly string[]
  ) => serialize(inputFor(overrides, admittedIds).filters?.emailFilter);
  const leaf = (literal: Record<string, unknown>) => serialize({ literal });

  it('sends the first page and input key each Mail list sent before', () => {
    const cases = Object.entries(emailInputCases());
    expect(cases.length).toBeGreaterThan(50);
    for (const [name, { context, admittedIds, limit }] of cases)
      expect(
        firstPageRecord(buildEmailSoupInput(context, admittedIds, { limit })),
        name
      ).toEqual(
        recordedFirstPage(
          name.replace(/^email\.tab\.read-receipts(?=\.|$)/, 'email.tab.all')
        )
      );
  });

  it('scopes alias mail by inbox and exact address in every direction before pagination', () => {
    const tree = treeOf({
      aliasFilter: {
        inboxId: 'owner-inbox',
        emailAddress: 'Resident@Example.com',
      },
    });
    expect(tree).toContain(leaf({ owner: 'owner-inbox' }));
    for (const direction of ['sender', 'recipient', 'cc', 'bcc']) {
      expect(tree).toContain(
        leaf({ [direction]: { complete: 'resident@example.com' } })
      );
    }
    expect(tree).not.toContain('partial');
  });

  it('filters favorites on the server, including inbox and read scope', () => {
    const input = inputFor({
      tab: 'favorites',
      inboxIds: ['inbox-a'],
      facets: { read: ['unread'] },
    });
    expect(input.emailView).toBe('ALL');
    expect(input.filters?.favoritesOnly).toBe(true);
    const filter = serialize(input.filters?.emailFilter);
    expect(filter).toContain(leaf({ owner: 'inbox-a' }));
    expect(filter).toContain(leaf({ read: false }));
    expect(filter).not.toContain('inboxVisible');
  });

  it('leaves favorite membership to the server', () => {
    expect(inputFor({ tab: 'favorites' }).filters?.favoritesOnly).toBe(true);
    const admitted = inputFor(
      { tab: 'favorites', facets: { read: ['unread'] } },
      ['a']
    );
    expect(admitted.filters?.favoritesOnly).toBe(true);
    expect(serialize(admitted.filters?.emailFilter)).toContain(
      leaf({ threadId: 'a' })
    );
    expect(serialize(admitted.filters?.emailFilter)).not.toContain('"read"');
  });

  it('keeps a full admission batch below the GraphQL ingress recursion limit', () => {
    const ids = Array.from(
      { length: 100 },
      (_, index) =>
        `00000000-0000-0000-0000-${String(index + 1).padStart(12, '0')}`
    );
    const input = inputFor(
      { tab: 'important', facets: { read: ['unread'] } },
      ids
    );
    const depth = (value: unknown): number =>
      value && typeof value === 'object'
        ? 1 + Math.max(0, ...Object.values(value).map(depth))
        : 0;
    expect(depth(input)).toBeLessThan(40);
    for (const id of ids) expect(serialize(input)).toContain(id);
    expect(serialize(input.filters?.emailFilter)).not.toContain('"read"');
  });

  it('lists the server view each tab reads from', () => {
    expect(EMAIL_TAB_IDS.map((tab) => [tab, emailViewForTab(tab)])).toEqual([
      ['important', 'INBOX'],
      ['noise', 'INBOX'],
      ['favorites', 'ALL'],
      ['sent', 'SENT'],
      ['scheduled', 'DRAFTS'],
      ['reminders', 'ALL'],
      ['calendar', 'ALL'],
      ['drafts', 'DRAFTS'],
      ['shared', 'ALL'],
      ['archived', 'ALL'],
      ['all', 'ALL'],
      ['focus', 'ALL'],
      ['spam', 'SPAM'],
      ['trash', 'TRASH'],
      ['read-receipts', 'ALL'],
    ]);

    for (const tab of EMAIL_TAB_IDS) {
      expect(inputFor({ tab }).emailView).toBe(emailViewForTab(tab));
    }
  });

  it.each(['spam', 'trash'] as const)(
    'lists %s in its provider folder with inbox and alias scope',
    (tab) => {
      const input = inputFor({
        tab,
        inboxIds: ['inbox-a'],
        aliasFilter: {
          inboxId: 'inbox-a',
          emailAddress: 'alias@example.com',
        },
      });
      expect(input.emailView).toBe(tab === 'spam' ? 'SPAM' : 'TRASH');
      expect(serialize(input.filters?.emailFilter)).toContain('inbox-a');
      expect(serialize(input.filters?.emailFilter)).toContain(
        'alias@example.com'
      );
    }
  );

  it('confines every non-email target to nothing', () => {
    const { filters } = inputFor();
    const nil = (field: string) => ({ literal: { [field]: NIL } });

    expect(filters?.documentFilter).toEqual(nil('id'));
    expect(filters?.channelFilter).toEqual(nil('channelId'));
    expect(filters?.channelThreadFilter).toEqual(nil('channelId'));
    expect(filters?.chatFilter).toEqual(nil('chatId'));
    expect(filters?.projectFilter).toEqual(nil('projectId'));
    expect(filters?.calendarEventFilter).toEqual(nil('id'));
    expect(filters?.callFilter).toEqual(nil('callId'));
    expect(filters?.foreignEntityFilter).toEqual(nil('id'));
    expect(filters?.crmCompanyFilter).toEqual(nil('id'));
    expect(filters?.emailFilter).toEqual({
      tree: { not: nil('threadId') },
    });
  });

  it('scopes Signal and Noise by importance and excludes shared threads', () => {
    const signal = treeOf({ tab: 'important' });
    const noise = treeOf({ tab: 'noise' });

    expect(signal).toContain(leaf({ importance: true }));
    expect(signal).toContain(leaf({ shared: 'EXCLUDE' }));
    expect(noise).toContain(leaf({ importance: false }));
    expect(noise).toContain(leaf({ shared: 'EXCLUDE' }));
  });

  it('scopes Calendar to invite threads and Shared to shared threads', () => {
    const calendar = treeOf({ tab: 'calendar' });

    expect(calendar).toContain(leaf({ calendarOnly: true }));
    expect(calendar).toContain(leaf({ shared: 'EXCLUDE' }));
    expect(inputFor({ tab: 'shared' }).filters?.emailFilter).toEqual({
      tree: { literal: { shared: 'ONLY' } },
    });
  });

  it('lists archived mail on the All view, done and unshared', () => {
    const input = inputFor({ tab: 'archived' });

    expect(input.emailView).toBe('ALL');
    expect(input.filters?.emailFilter).toEqual({
      tree: {
        and: {
          left: { literal: { inboxVisible: false } },
          right: { literal: { shared: 'EXCLUDE' } },
        },
      },
    });
  });

  it('leaves the inbox unscoped when every inbox is selected', () => {
    expect(treeOf()).not.toContain('owner');
  });

  it('ORs the selected inbox owners', () => {
    expect(
      inputFor({ inboxIds: ['link-a', 'link-b'] }).filters?.emailFilter
    ).toEqual({
      tree: {
        and: {
          left: { not: { literal: { threadId: NIL } } },
          right: {
            or: {
              left: { literal: { owner: 'link-a' } },
              right: { literal: { owner: 'link-b' } },
            },
          },
        },
      },
    });
  });

  it('matches nothing when no inbox is selected', () => {
    expect(treeOf({ inboxIds: [] })).toContain(leaf({ owner: NIL }));
  });

  it('refines by the read, done, and calendar facets on the server', () => {
    const tree = (facets: EmailQueryContext['facets']) => treeOf({ facets });

    expect(tree({ read: ['unread'] })).toContain(leaf({ read: false }));
    expect(tree({ read: ['read'] })).toContain(leaf({ read: true }));
    expect(tree({ done: ['done'] })).toContain(leaf({ inboxVisible: false }));
    expect(tree({ done: ['not-done'] })).toContain(
      leaf({ inboxVisible: true })
    );
    expect(tree({ done: ['done'] })).not.toContain('notificationState');
    expect(tree({ calendar: ['has-calendar-invite'] })).toContain(
      leaf({ calendarOnly: true })
    );
  });

  describe('attachment facets on built-in tabs', () => {
    it.each([
      ['important', 'INBOX'],
      ['noise', 'INBOX'],
      ['all', 'ALL'],
      ['archived', 'ALL'],
      ['calendar', 'ALL'],
      ['favorites', 'ALL'],
      ['shared', 'ALL'],
    ] as const)('sends the kind to the server on %s', (tab, view) => {
      const input = inputFor({
        tab,
        facets: { attachments: ['attachment-pdf'] },
      });

      expect(input.emailView).toBe(view);
      expect(serialize(input.filters?.emailFilter)).toContain(
        leaf({ attachment: 'PDF' })
      );
    });

    it('matches any of several kinds, beside the other filters', () => {
      const tree = treeOf({
        tab: 'important',
        facets: {
          attachments: ['attachment-image', 'attachment-document'],
          read: ['unread'],
        },
        inboxIds: ['link-a'],
      });

      expect(tree).toContain(
        serialize({
          or: {
            left: { literal: { attachment: 'IMAGE' } },
            right: { literal: { attachment: 'DOCUMENT' } },
          },
        })
      );
      expect(tree).toContain(leaf({ read: false }));
      expect(tree).toContain(leaf({ owner: 'link-a' }));
    });

    it("leaves a tab's rows looked up by id to the client", () => {
      const ids = ['thread-a'];
      const facets = { attachments: ['attachment-pdf'] };

      expect(inputFor({ facets }, ids)).toEqual(inputFor({}, ids));
    });

    it.each(['sent', 'drafts', 'spam', 'trash'] as const)(
      'leaves the kind to the client on %s',
      (tab) => {
        expect(
          inputFor({ tab, facets: { attachments: ['attachment-pdf'] } })
        ).toEqual(inputFor({ tab }));
      }
    );

    it('adds nothing when no kind is selected', () => {
      expect(treeOf({ tab: 'important', facets: { attachments: [] } })).toBe(
        treeOf({ tab: 'important', facets: {} })
      );
    });
  });

  describe('label facets', () => {
    const LARKSPUR = '0199a1b2-0000-7000-8000-0000000000c1';
    const ACME = '0199a1b2-0000-7000-8000-0000000000c2';

    it.each([
      'important',
      'all',
      'sent',
      'drafts',
      'favorites',
      'archived',
    ] as const)('sends any of the ticked labels to the server on %s', (tab) => {
      expect(treeOf({ tab, facets: { labels: [LARKSPUR, ACME] } })).toContain(
        serialize({
          or: {
            left: { literal: { label: LARKSPUR } },
            right: { literal: { label: ACME } },
          },
        })
      );
    });

    it('keeps the labels in a folder, in a saved view and on rows looked up by id', () => {
      const facets = { labels: [LARKSPUR] };
      const label = leaf({ label: LARKSPUR });
      const trash = inputFor({ tab: 'trash', facets });

      expect(serialize(trash)).toContain(label);
      expect(trash.emailView).toBe('TRASH');
      expect(treeOf({ facets }, ['thread-a'])).toContain(label);
      expect(
        treeOf({
          facets,
          savedView: {
            conditions: {
              participants: [],
              participantFields: ['from', 'to', 'cc'],
              subject: [],
              starred: false,
            },
          },
        })
      ).toContain(label);
    });
  });

  describe('saved views', () => {
    const scope = (
      overrides: Partial<EmailViewConditions> = {}
    ): EmailSavedViewScope => ({
      conditions: {
        participants: [],
        participantFields: ['from', 'to', 'cc'],
        subject: [],
        starred: false,
        ...overrides,
      },
    });

    it('matches any chosen person in any chosen field', () => {
      const input = inputFor({
        savedView: scope({
          participants: [
            { type: 'address', email: 'Me@Example.com' },
            { type: 'domain', domain: 'example.org' },
          ],
          participantFields: ['to', 'cc'],
        }),
      });
      const tree = serialize(input.filters?.emailFilter);

      expect(input.emailView).toBe('ALL');
      for (const direction of ['recipient', 'cc']) {
        expect(tree).toContain(
          leaf({ [direction]: { complete: 'me@example.com' } })
        );
        expect(tree).toContain(
          leaf({ [direction]: { domain: 'example.org' } })
        );
      }
      expect(tree).not.toContain('sender');
      expect(tree).toContain(leaf({ shared: 'EXCLUDE' }));
    });

    it('matches nothing for people of a kind it does not know, not every thread', () => {
      const unknown = JSON.parse('{"type":"team","id":"later"}');

      expect(
        treeOf({ savedView: scope({ participants: [unknown] }) })
      ).toContain(leaf({ threadId: NIL }));
    });

    it('keeps the attachment kinds when looking up admitted rows by id', () => {
      expect(
        treeOf(
          { facets: { attachments: ['attachment-pdf'] }, savedView: scope() },
          ['thread-a']
        )
      ).toContain(leaf({ attachment: 'PDF' }));
    });

    it('sends subjects, recency, starred, and attachments to the server', () => {
      const input = inputFor({
        facets: { attachments: ['attachment-pdf', 'attachment-document'] },
        savedView: {
          ...scope({ subject: ['FYI', 'Heads up'], starred: true }),
          receivedSince: '2026-10-27T00:00:00.000Z',
        },
      });
      const tree = serialize(input.filters?.emailFilter);

      expect(tree).toContain(leaf({ subject: 'FYI' }));
      expect(tree).toContain(leaf({ subject: 'Heads up' }));
      expect(tree).toContain(leaf({ attachment: 'PDF' }));
      expect(tree).toContain(leaf({ attachment: 'DOCUMENT' }));
      expect(tree).toContain('2026-10-27T00:00:00.000Z');
      expect(input.filters?.favoritesOnly).toBe(true);
    });

    it('keeps 100 people below the ingress recursion limit', () => {
      const participants = Array.from({ length: 100 }, (_, index) => ({
        type: 'address' as const,
        email: `person${index}@example.com`,
      }));
      const input = inputFor({
        savedView: scope({
          participants,
          participantFields: ['from', 'to', 'cc', 'bcc'],
        }),
      });
      const depth = (node: unknown): number =>
        node && typeof node === 'object'
          ? 1 + Math.max(0, ...Object.values(node).map(depth))
          : 0;

      expect(depth(input.filters?.emailFilter)).toBeLessThan(40);
    });
  });

  it('refines by selected tags as a property filter', () => {
    const facetContext = createTagFacetContext(TAG_SETS);

    expect(
      inputFor({ facets: { tags: ['invoices'] }, facetContext }).filters
        ?.propertiesFilter
    ).toEqual({
      literal: {
        propertyDefinitionId: 'tag-definition',
        value: { selectOption: 'invoices' },
      },
    });
  });

  it('keeps an unresolved tag selection from filtering', () => {
    expect(inputFor({ facets: { tags: ['deleted-tag'] } })).toEqual(inputFor());
  });

  it('pages by latest thread activity, newest first', () => {
    const { limit, expand, sortMethod, sortDirection } = inputFor();

    expect({ limit, expand, sortMethod, sortDirection }).toEqual({
      limit: 100,
      expand: true,
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
    });
    expect(
      buildEmailSoupInput(contextFor(), undefined, { limit: 20 }).limit
    ).toBe(20);
  });
});

describe('buildEmailSearchRequest', () => {
  const search = { query: 'invoice', matchType: 'partial' as const };

  const searchContextFor = (
    overrides: Partial<EmailSearchContext> = {}
  ): EmailSearchContext => ({
    scope: 'all',
    inboxIds: undefined,
    facets: {},
    facetContext: EMPTY_TAG_FACET_CONTEXT,
    ...overrides,
  });

  const requestFor = (overrides: Partial<EmailSearchContext> = {}) => {
    const { body } = buildEmailSearchRequest(
      searchContextFor(overrides),
      search
    );
    if (!body.filters) throw new Error('search request has no filters');

    return { ...body, filters: body.filters };
  };

  it('searches only email threads, across all mail by default', () => {
    const body = requestFor();

    expect(body.query).toBe('invoice');
    expect(body.search_on).toBe('name_content');
    expect(body.filters.document_filters).toEqual({ document_ids: [NIL] });
    expect(body.filters.channel_filters).toEqual({ channel_ids: [NIL] });
    expect(body.filters.email_filters).toEqual({});
  });

  it('restricts in:favorites search and retained results to current favorites before pagination', () => {
    const context = searchContextFor({
      scope: 'favorites',
      scopeThreadIds: ['starred-a', 'starred-b'],
      inboxIds: ['inbox-a'],
    });
    expect(
      buildEmailSearchRequest(context, search).body.filters?.email_filters
    ).toEqual({
      email_thread_ids: ['starred-a', 'starred-b'],
      link_ids: ['inbox-a'],
    });
    expect(
      buildEmailSearchRequest(context, search, ['starred-b', 'removed']).body
        .filters?.email_filters?.email_thread_ids
    ).toEqual(['starred-b']);
    expect(
      requestFor({ scope: 'favorites', scopeThreadIds: [] }).filters
        .email_filters?.email_thread_ids
    ).toEqual([NIL]);
  });

  it('holds in:focus to the threads Focus lists', () => {
    expect(
      requestFor({ scope: 'focus', scopeThreadIds: ['focus-a'] }).filters
        .email_filters
    ).toEqual({ email_thread_ids: ['focus-a'] });
    expect(
      requestFor({ scope: 'focus', scopeThreadIds: [] }).filters.email_filters
        ?.email_thread_ids
    ).toEqual([NIL]);
  });

  it('narrows to what the named view lists, its inbox views to mail still in the inbox', () => {
    const filtersFor = (scope: EmailSearchScope) =>
      requestFor({ scope }).filters.email_filters;

    expect(filtersFor('inbox')).toEqual({ done: false });
    expect(filtersFor('signal')).toEqual({
      importance: true,
      shared: 'exclude',
      done: false,
    });
    expect(filtersFor('noise')).toEqual({
      importance: false,
      shared: 'exclude',
      done: false,
    });
    expect(filtersFor('calendar')).toEqual({
      calendar_only: true,
      shared: 'exclude',
    });
    expect(filtersFor('shared')).toEqual({ shared: 'only' });
    expect(filtersFor('drafts')).toEqual({ view: 'drafts' });
    expect(filtersFor('sent')).toEqual({ view: 'sent' });
    expect(filtersFor('archived')).toEqual({ shared: 'exclude', done: true });
  });

  it('matches nothing when a view and the Done filter disagree', () => {
    expect(
      requestFor({ scope: 'archived', facets: { done: ['not-done'] } }).filters
        .email_filters?.email_thread_ids
    ).toEqual([NIL]);
    expect(
      requestFor({ scope: 'inbox', facets: { done: ['done'] } }).filters
        .email_filters?.email_thread_ids
    ).toEqual([NIL]);
    expect(
      requestFor({ scope: 'archived', facets: { done: ['done'] } }).filters
        .email_filters
    ).toEqual({ shared: 'exclude', done: true });
  });

  it('restricts to the selected inboxes', () => {
    const selected = requestFor({ inboxIds: ['link-a'] }).filters.email_filters;
    const none = requestFor({ inboxIds: [] }).filters.email_filters;

    expect(selected).toEqual({ link_ids: ['link-a'] });
    expect(none).toEqual({ link_ids: [NIL] });
  });

  it('maps read status and done to the thread states the list filters by', () => {
    const filters = requestFor({
      facets: { read: ['unread'], done: ['not-done'] },
    }).filters.email_filters;

    expect(filters).toEqual({ is_read: false, done: false });
    expect(
      requestFor({ facets: { read: ['read'] } }).filters.email_filters
    ).toEqual({ is_read: true });
    expect(
      requestFor({ facets: { read: ['read'], done: ['done'] } }).filters
        .email_filters
    ).toEqual({ is_read: true, done: true });
  });

  it('maps the calendar facet and the attachment kinds', () => {
    const filters = requestFor({
      facets: {
        calendar: ['has-calendar-invite'],
        attachments: ['attachment-pdf', 'attachment-image', 'attachment-pdf'],
      },
    }).filters.email_filters;

    expect(filters).toEqual({
      calendar_only: true,
      attachments: ['pdf', 'image'],
    });
    expect(
      requestFor({ facets: { attachments: ['attachment-document'] } }).filters
        .email_filters
    ).toEqual({ attachments: ['document'] });
  });

  it('sends selected tags as an entity-wide filter', () => {
    const { filters } = requestFor({
      facets: { tags: ['invoices', 'invoices'] },
      facetContext: createTagFacetContext(TAG_SETS),
    });

    expect(filters.tag_option_ids).toEqual(['invoices']);
    expect(filters.tag_filter_mode).toBe('any');
    expect(filters.email_filters).toEqual({});
  });

  it('drops a selected tag that no longer exists, like the list query', () => {
    const { filters } = requestFor({
      facets: { tags: ['invoices', 'deleted-tag'] },
      facetContext: createTagFacetContext(TAG_SETS),
    });

    expect(filters.tag_option_ids).toEqual(['invoices']);

    const unresolved = requestFor({ facets: { tags: ['deleted-tag'] } });
    expect(unresolved.filters.tag_option_ids).toBeUndefined();
    expect(unresolved.filters.tag_filter_mode).toBeUndefined();
  });
});

describe('groupEmailEntitiesByDate', () => {
  const now = new Date('2026-09-03T18:00:00Z');

  const email = (
    id: string,
    stamps: Partial<Pick<EntityData, 'sortTs' | 'updatedAt' | 'createdAt'>>
  ) =>
    ({
      id,
      type: 'email',
      name: id,
      ownerId: 'macro|alice@example.com',
      ...stamps,
    }) as unknown as WithNotification<EntityData>;

  it('buckets on the server sort stamp, then thread recency', () => {
    const groups = groupEmailEntitiesByDate(
      [
        // Served by the page: the sort stamp wins over the stale updatedAt.
        email('paged', {
          sortTs: '2026-09-03T17:00:00Z',
          updatedAt: '2026-08-20T09:00:00Z',
        }),
        // A websocket insert without a stamp falls back to updatedAt.
        email('inserted', { updatedAt: '2026-09-03T16:00:00Z' }),
        // Nothing but a creation time still lands in a bucket.
        email('bare', { createdAt: '2026-08-20T09:00:00Z' }),
      ],
      now
    );

    expect(groups.map((group) => group.entities.map((e) => e.id))).toEqual([
      ['paged', 'inserted'],
      ['bare'],
    ]);
  });
});
