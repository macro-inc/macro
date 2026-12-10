import { type Span, Telemetry } from '@macro-inc/observability';
import { propertiesKeys } from '@queries/properties/keys';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactDetailResponse } from '@service-storage/generated/schemas/crmContactDetailResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import type { Query, QueryClient } from '@tanstack/solid-query';
import {
  isCompanyContactsQuery,
  patchCompanyContacts,
} from './company-contacts';
import { crmKeys } from './keys';
import { invalidatePipelineRecordQueries } from './pipeline-record-previews';

export type CrmVisibilityChange = {
  kind: 'company' | 'contact';
  id: string;
  hidden: boolean;
  /** A company restore can create a pipeline in this team. */
  teamId?: string;
};

/** Recently viewed, search and paginated suggestions are separate from the normalized cache. */
export function visibilityQueryFilter(change: CrmVisibilityChange) {
  return (query: Query): boolean => {
    const key = query.queryKey;
    if (key[0] !== 'soup') return false;
    if (key[1] === 'crmPeople') return true;
    if (change.kind !== 'company') return false;
    let body = key[3];
    if (key[1] === 'search') {
      if (
        !body ||
        typeof body !== 'object' ||
        !('include_crm' in body) ||
        body.include_crm !== true
      )
        return false;
      body = 'filters' in body ? body.filters : undefined;
    } else if (key[1] !== 'items') return false;
    if (
      typeof body !== 'object' ||
      body === null ||
      !('crm_company_filters' in body)
    )
      return true;
    const filter = body.crm_company_filters;
    if (
      typeof filter !== 'object' ||
      filter === null ||
      !('company_ids' in filter)
    )
      return true;
    return (
      !Array.isArray(filter.company_ids) ||
      !filter.company_ids.length ||
      filter.company_ids.includes(change.id)
    );
  };
}

/** Unknown detail responses may embed the affected record; known unrelated records stay warm. */
export function visibilityDetailsFilter(change: CrmVisibilityChange) {
  return (query: Query): boolean => {
    const key = query.queryKey;
    if (key[0] !== 'crm') return false;
    // A contact moves between a company's active and archived lists; which
    // company it belongs to is not part of the change.
    if (isCompanyContactsQuery(key))
      return (
        change.kind === 'contact' || isCompanyContactsQuery(key, change.id)
      );
    if (key[1] === 'contact' && change.kind === 'contact')
      return key[2] === change.id;
    const data = query.state.data;
    if (key[1] === 'company') {
      if (change.kind === 'company') return key[2] === change.id;
      if (
        !data ||
        typeof data !== 'object' ||
        !('contacts' in data) ||
        !Array.isArray(data.contacts)
      )
        return true;
      return data.contacts.some((contact) => contact.id === change.id);
    }
    if (key[1] !== 'contact' && key[1] !== 'contactByEmail') return false;
    if (!data || typeof data !== 'object') return true;
    return change.kind === 'contact'
      ? 'id' in data && data.id === change.id
      : 'companyId' in data && data.companyId === change.id;
  };
}

/**
 * Apply only confirmed facts, before a background read can render an old row.
 * Returns the records it changed, for `refreshVisibilityDetails`.
 */
export async function patchVisibilityDetails(
  client: QueryClient,
  change: CrmVisibilityChange,
  isCurrent: () => boolean = () => true
): Promise<Set<string>> {
  const affectedRecordIds = new Set<string>([change.id]);
  await Promise.all([
    client.cancelQueries({ predicate: visibilityDetailsFilter(change) }),
    client.cancelQueries({ predicate: visibilityQueryFilter(change) }),
  ]);
  if (!isCurrent()) return affectedRecordIds;
  client.setQueriesData({ predicate: visibilityQueryFilter(change) }, (data) =>
    patchVisibilitySnapshot(data, change)
  );
  const patchContact = (contact: CrmContactDetailResponse | undefined) => {
    if (!contact) return contact;
    if (
      change.kind === 'contact'
        ? contact.id !== change.id
        : contact.companyId !== change.id
    )
      return contact;
    affectedRecordIds.add(contact.id);
    // The detail's company summary carries the company's own flag.
    if (change.kind === 'company' && contact.company?.id === change.id)
      return {
        ...contact,
        hidden: change.hidden,
        company: { ...contact.company, hidden: change.hidden },
      };
    return { ...contact, hidden: change.hidden };
  };
  client.setQueriesData<CrmContactDetailResponse>(
    { queryKey: crmKeys.contact._def },
    patchContact
  );
  client.setQueriesData<CrmContactResponse | null>(
    { queryKey: crmKeys.contactByEmail._def },
    (contact) => (contact ? patchContact(contact) : contact)
  );
  patchCompanyContacts(client, (contact) => patchContact(contact));
  client.setQueriesData<CrmCompanyResponse>(
    { queryKey: crmKeys.company._def },
    (company) => {
      if (!company) return company;
      const contacts = company.contacts.map(
        (contact) => patchContact(contact)!
      );
      if (change.kind === 'company' && company.id === change.id) {
        for (const contact of company.contacts)
          affectedRecordIds.add(contact.id);
        return {
          ...company,
          contacts,
          hidden: change.hidden,
          emailSync: change.hidden ? false : company.emailSync,
        };
      }
      return contacts.some(
        (contact, index) => contact !== company.contacts[index]
      )
        ? { ...company, contacts }
        : company;
    }
  );
  return affectedRecordIds;
}

/**
 * Show a confirmed change on the record and in the normalized cache, so its
 * confirmation can close. The write has committed: a failure here is
 * reported, not a failed save. Returns the records to read again.
 */
export function showVisibilityChange(
  span: Span,
  client: QueryClient,
  change: CrmVisibilityChange,
  commit: () => Promise<void>,
  isCurrent: () => boolean
): Promise<Iterable<string>> {
  return span.span('crm.visibility_change.cache', async (cache) => {
    const [committed, patched] = await Promise.allSettled([
      commit(),
      patchVisibilityDetails(client, change, isCurrent),
    ]);
    const errors = [committed, patched].flatMap((result) =>
      result.status === 'rejected' ? [result.reason] : []
    );
    if (errors.length) {
      const error = new AggregateError(
        errors,
        'CRM visibility cache update failed'
      );
      cache.error(error);
      cache.run(() => Telemetry.error(error));
    }
    return patched.status === 'fulfilled' ? patched.value : [change.id];
  });
}

/** Read again what a confirmed change leaves stale beyond the patched records. */
export async function refreshVisibilityDetails(
  client: QueryClient,
  change: CrmVisibilityChange,
  affectedRecordIds: Iterable<string>,
  isCurrent: () => boolean = () => true
) {
  if (!isCurrent()) return;
  await invalidatePipelineRecordQueries(
    client,
    affectedRecordIds,
    isCurrent,
    false
  );
  if (!isCurrent()) return;
  if (change.kind === 'company' && !change.hidden) {
    const keys: (readonly unknown[])[] = [
      propertiesKeys.entity({ entityType: 'COMPANY', entityId: change.id })
        .queryKey,
    ];
    if (change.teamId) keys.push(crmKeys.pipelines(change.teamId).queryKey);
    // Restore may have copied previously private legacy values into a deal.
    // Cancel pre-restore reads before making the visible panels read again.
    await Promise.all(
      keys.map((queryKey) => client.cancelQueries({ queryKey }))
    );
    if (!isCurrent()) return;
    const results = await Promise.allSettled(
      keys.map((queryKey) =>
        client.invalidateQueries({ queryKey }, { throwOnError: true })
      )
    );
    const errors = results.flatMap((result) =>
      result.status === 'rejected' ? [result.reason] : []
    );
    if (errors.length)
      throw new AggregateError(errors, 'Deal properties refresh failed');
  }
}

/** Preserve page/cursor structure while patching CRM records in legacy query snapshots. */
export function patchVisibilitySnapshot(
  data: unknown,
  change: CrmVisibilityChange,
  recordType?: 'company' | 'contact'
): unknown {
  if (Array.isArray(data))
    return data.map((value) => patchVisibilitySnapshot(value, change));
  if (typeof data !== 'object' || data === null || data instanceof Date)
    return data;
  let kind = recordType;
  if ('__typename' in data) {
    if (data.__typename === 'GraphqlSoupCrmCompany') kind = 'company';
    if (data.__typename === 'GraphqlSoupCrmContact') kind = 'contact';
  }
  if ('type' in data) {
    if (data.type === 'crm_company' || data.type === 'company')
      kind = 'company';
    if (data.type === 'crm_contact') kind = 'contact';
  }
  const parent =
    'contactCompanyId' in data
      ? data.contactCompanyId
      : 'companyId' in data
        ? data.companyId
        : undefined;
  const affected =
    kind &&
    'id' in data &&
    ((change.kind === kind && data.id === change.id) ||
      (change.kind === 'company' &&
        kind === 'contact' &&
        parent === change.id));
  const childKind =
    'tag' in data && data.tag === 'crmCompany'
      ? 'company'
      : 'tag' in data && data.tag === 'crmContact'
        ? 'contact'
        : undefined;
  return Object.fromEntries(
    Object.entries(data).map(([key, value]) => [
      key,
      affected && key === 'hidden'
        ? change.hidden
        : patchVisibilitySnapshot(
            value,
            change,
            key === 'data' ? childKind : undefined
          ),
    ])
  );
}
