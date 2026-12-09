import type { TagFacetContext } from '../../soup';
import type { CrmActivityViewState } from '../core/activity-view';
import type { CrmActivityTab } from '../core/navigation';
import type { CrmRecordScope } from '../core/record';
import type { CrmEmailListState } from './email-filter';

const uuid = (n: number) =>
  `00000000-0000-4000-800c-${n.toString(16).padStart(12, '0')}`;

const VIEWER = 'macro|viewer@example.com';
const TAG = uuid(30);

const domains = (count: number) =>
  Array.from({ length: count }, (_, i) => `Team-${i}.Example.com`);
const addresses = (count: number) =>
  Array.from({ length: count }, (_, i) => `Person.${i}@Example.com`);

/** Domain and address counts at N and 2N, plus the empty and single lists. */
const COMPANY_SIZES = [0, 1, 20, 40];
const CONTACT_SIZES = [0, 1, 250, 500];

/**
 * A mail list with no values is disabled and matches nothing, so its cases
 * start at one value.
 */
const nonEmpty = (sizes: number[]) => sizes.filter((count) => count > 0);

const EMAIL_LIST_STATES: Record<string, CrmEmailListState> = Object.fromEntries(
  (['team', 'me'] as const).flatMap((view) =>
    (['signal', 'all'] as const).flatMap((signalView) =>
      [undefined, uuid(1)].map((primaryLinkId) => [
        `${view}.${signalView}.${primaryLinkId ? 'linked' : 'unlinked'}`,
        { view, signalView, primaryLinkId },
      ])
    )
  )
);

export type CrmEmailListCase = {
  scope:
    | { type: 'company'; id: string; domains: string[] }
    | { type: 'contact'; id: string; emails: string[]; companyId?: string };
  state: CrmEmailListState;
};

/** Company and contact mail lists over every view and list size. */
export function crmEmailListCases(): Record<string, CrmEmailListCase> {
  const cases: Record<string, CrmEmailListCase> = {};
  for (const [stateName, state] of Object.entries(EMAIL_LIST_STATES)) {
    for (const count of nonEmpty(COMPANY_SIZES))
      cases[`crm.company-emails.${count}.${stateName}`] = {
        scope: {
          type: 'company',
          id: uuid(2),
          domains: domains(count),
        },
        state,
      };
    for (const count of nonEmpty(CONTACT_SIZES))
      cases[`crm.contact-emails.${count}.${stateName}`] = {
        scope: {
          type: 'contact',
          id: uuid(3),
          emails: addresses(count),
          companyId: uuid(2),
        },
        state,
      };
  }
  return cases;
}

/** Company and contact records with no, one, N and 2N participants. */
export function crmRecordCases(): Record<string, CrmRecordScope> {
  const cases: Record<string, CrmRecordScope> = {};
  for (const count of COMPANY_SIZES)
    cases[`crm.record.company.${count}`] = {
      type: 'company',
      id: uuid(2),
      domains: domains(count),
    };
  for (const count of CONTACT_SIZES)
    cases[`crm.record.contact.${count}`] = {
      type: 'contact',
      id: uuid(3),
      emails: addresses(count),
      companyId: uuid(2),
    };
  return cases;
}

export type CrmActivityCase = {
  tab: CrmActivityTab;
  options?: CrmActivityViewState;
  facetContext: TagFacetContext;
};

const facetContext: TagFacetContext = {
  tagPropertyDefinitionByOptionId: new Map([[TAG, uuid(31)]]),
};

const view = (
  facets: CrmActivityViewState['facets'] = {},
  sort: CrmActivityViewState['sort'] = 'updated_at',
  direction: CrmActivityViewState['direction'] = 'desc'
): CrmActivityViewState => ({
  search: '',
  facets,
  sort,
  direction,
  groupBy: 'date',
});

const FACETS: Record<CrmActivityTab, CrmActivityViewState['facets'][]> = {
  email: [
    { read: ['unread'], done: ['not-done'] },
    { tags: [TAG, 'unknown-tag'], labels: ['label-1'] },
    { attachments: ['attachment-pdf'], calendar: ['has-calendar-invite'] },
  ],
  tasks: [{ 'created-by': [VIEWER], tags: [TAG] }],
  notes: [{ 'created-by': [VIEWER, uuid(4)], tags: [TAG] }],
  calls: [{ type: ['file-pdf'] }, { audience: ['call-external'] }],
};

/** CRM activity over every tab, sort and direction, with and without facets. */
export function crmActivityCases(): Record<string, CrmActivityCase> {
  const cases: Record<string, CrmActivityCase> = {};
  for (const tab of ['tasks', 'notes', 'calls', 'email'] as const) {
    cases[`crm.activity.${tab}`] = { tab, facetContext };
    for (const sort of ['updated_at', 'created_at', 'viewed_at'] as const)
      for (const direction of ['desc', 'asc'] as const)
        cases[`crm.activity.${tab}.${sort}.${direction}`] = {
          tab,
          options: view({}, sort, direction),
          facetContext,
        };
    FACETS[tab].forEach((facets, i) => {
      cases[`crm.activity.${tab}.facets-${i}`] = {
        tab,
        options: view(facets),
        facetContext,
      };
    });
  }
  return cases;
}
