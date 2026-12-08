import {
  createTagFacetContext,
  EMPTY_TAG_FACET_CONTEXT,
} from '@app/features/soup/filters';
import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';
import { EMAIL_TAB_IDS } from '../constants';
import type { EmailViewConditions } from '../types';
import type { EmailQueryContext, EmailSavedViewScope } from './email-query';

/**
 * Mail list contexts whose first pages are recorded: every tab, the facets,
 * inbox and alias scopes, saved views, and admission lookups of 50 and 100 IDs
 * (`emailAdmissionBatches` sends at most 100).
 */
export type EmailInputCase = {
  context: EmailQueryContext;
  admittedIds?: readonly string[];
  limit?: number;
};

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

const context = (
  overrides: Partial<EmailQueryContext> = {}
): EmailQueryContext => ({
  tab: 'all',
  inboxIds: undefined,
  facets: {},
  facetContext: EMPTY_TAG_FACET_CONTEXT,
  ...overrides,
});

const savedView = (
  overrides: Partial<EmailViewConditions> = {},
  receivedSince?: string
): EmailSavedViewScope => ({
  conditions: {
    participants: [],
    participantFields: ['from', 'to', 'cc'],
    subject: [],
    starred: false,
    ...overrides,
  },
  ...(receivedSince ? { receivedSince } : {}),
});

const threadIds = (count: number) =>
  Array.from(
    { length: count },
    (_, index) => `00000000-0000-4000-800e-${String(index).padStart(12, '0')}`
  );

const LABEL_A = '0199a1b2-0000-7000-8000-0000000000c1';
const LABEL_B = '0199a1b2-0000-7000-8000-0000000000c2';

export function emailInputCases(): Record<string, EmailInputCase> {
  const cases: Record<string, EmailInputCase> = {};
  for (const tab of EMAIL_TAB_IDS) {
    cases[`email.tab.${tab}`] = { context: context({ tab }) };
    cases[`email.tab.${tab}.faceted`] = {
      context: context({
        tab,
        inboxIds: ['link-a', 'link-b'],
        facets: {
          read: ['unread'],
          attachments: ['attachment-image', 'attachment-document'],
          labels: [LABEL_A, LABEL_B],
        },
      }),
    };
  }
  const facets = {
    read: { read: ['read'] },
    unread: { read: ['unread'] },
    done: { done: ['done'] },
    notDone: { done: ['not-done'] },
    calendar: { calendar: ['has-calendar-invite'] },
    focus: { focus: ['focus-reply-needed', 'focus-follow-up'] },
    pdf: { attachments: ['attachment-pdf'] },
    tags: { tags: ['invoices'] },
    unknownTag: { tags: ['deleted-tag'] },
  };
  for (const [name, selection] of Object.entries(facets))
    cases[`email.facet.${name}`] = {
      context: context({
        tab: 'important',
        facets: selection,
        facetContext: createTagFacetContext(TAG_SETS),
      }),
    };
  cases['email.inbox.none'] = { context: context({ inboxIds: [] }) };
  cases['email.alias'] = {
    context: context({
      tab: 'trash',
      inboxIds: ['inbox-a'],
      aliasFilter: { inboxId: 'inbox-a', emailAddress: 'Alias@Example.com' },
    }),
  };
  cases['email.saved.participants'] = {
    context: context({
      savedView: savedView({
        importance: 'signal',
        participants: [
          { type: 'address', email: 'Me@Example.com' },
          { type: 'domain', domain: 'example.org' },
        ],
        participantFields: ['to', 'cc'],
      }),
    }),
  };
  cases['email.saved.unknown-person'] = {
    context: context({
      savedView: savedView({
        participants: [JSON.parse('{"type":"team","id":"later"}')],
      }),
    }),
  };
  cases['email.saved.subjects'] = {
    context: context({
      facets: { attachments: ['attachment-pdf', 'attachment-document'] },
      savedView: savedView(
        { importance: 'noise', subject: ['FYI', 'Heads up'], starred: true },
        '2026-10-27T00:00:00.000Z'
      ),
    }),
  };
  cases['email.saved.100-people'] = {
    context: context({
      savedView: savedView({
        participants: Array.from({ length: 100 }, (_, index) => ({
          type: 'address' as const,
          email: `person${index}@example.com`,
        })),
        participantFields: ['from', 'to', 'cc', 'bcc'],
      }),
    }),
  };
  // `useEmailSavedViewUnread` reads a view's first 20 unread threads.
  cases['email.saved.unread-probe'] = {
    context: context({
      facets: { read: ['unread'] },
      savedView: savedView({ starred: true }),
    }),
    limit: 20,
  };
  // Signal's unread threads, which the navigation's presence dots once read.
  cases['email.presence-unread'] = {
    context: context({ tab: 'important', facets: { read: ['unread'] } }),
  };
  for (const count of [50, 100]) {
    const admittedIds = threadIds(count);
    cases[`email.admitted.${count}`] = {
      context: context({
        tab: 'important',
        facets: { read: ['unread'], attachments: ['attachment-pdf'] },
      }),
      admittedIds,
    };
    cases[`email.admitted.saved.${count}`] = {
      context: context({
        facets: { attachments: ['attachment-pdf'] },
        savedView: savedView({ subject: ['FYI'] }),
      }),
      admittedIds,
    };
    cases[`email.admitted.reminders.${count}`] = {
      context: context({
        tab: 'reminders',
        inboxIds: ['inbox-a'],
        aliasFilter: { inboxId: 'inbox-a', emailAddress: 'alias@example.com' },
      }),
      admittedIds,
    };
    // Recovery looks threads up across all mail with no filters.
    cases[`email.admitted.recovery.${count}`] = {
      context: context(),
      admittedIds,
    };
  }
  return cases;
}
