import {
  type CrmCompanyPatch,
  type CrmContactPatch,
  type CrmRecordPatches,
  registerCrmRecordReader,
} from '@queries/soup/graphql/crm-record-revalidation';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactDetailResponse } from '@service-storage/generated/schemas/crmContactDetailResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import type { Query, QueryClient } from '@tanstack/solid-query';
import { contactCompanyName, contactCompanySummary } from '../core/contact';
import {
  companyContactsRow,
  companyContactsRows,
  isCompanyContactsQuery,
  patchCompanyContacts,
} from './company-contacts';
import { crmKeys } from './keys';

/** Whether two server timestamps name one instant, in whatever format. */
function sameInstant(a: string, b: string): boolean {
  return Date.parse(a) === Date.parse(b);
}

function isRecord<T extends { id: string }>(data: unknown): data is T {
  return !!data && typeof data === 'object' && 'id' in data;
}

/** A person's or company's own read, by its key or the record it holds. */
function readsRecord(
  query: Query,
  kind: 'contact' | 'company',
  id: string
): boolean {
  const key = query.queryKey;
  if (key[0] !== 'crm' || key[1] !== kind) return false;
  const data = query.state.data;
  return key[2] === id || (isRecord(data) && data.id === id);
}

/**
 * A read of the record that failed, as one does once an archive takes it from
 * the viewer: a patch for it means they can see it again.
 */
function refused(query: Query, kind: 'contact' | 'company', id: string) {
  return query.state.status === 'error' && readsRecord(query, kind, id);
}

/**
 * A person's detail, address lookups and Team list rows that hold them as they
 * were before the patch, and the Team list of the company they now belong to
 * when it lacks them. A person's row moves `updatedAt` on every edit to their
 * own fields; a patch for a custom property alone leaves it.
 */
function heldBefore(patch: CrmContactPatch) {
  return (query: Query): boolean => {
    const key = query.queryKey;
    if (key[0] !== 'crm') return false;
    const data = query.state.data;
    if (refused(query, 'contact', patch.id)) return true;
    if (key[1] === 'contact' || key[1] === 'contactByEmail')
      return (
        isRecord<CrmContactResponse>(data) &&
        data.id === patch.id &&
        !sameInstant(data.updatedAt, patch.updatedAt)
      );
    if (!isCompanyContactsQuery(key)) return false;
    const row = companyContactsRow(data, patch.id);
    if (row) return !sameInstant(row.updatedAt, patch.updatedAt);
    return isCompanyContactsQuery(key, patch.contactCompanyId);
  };
}

/**
 * A company's detail that differs from the patch in a field both carry. Its
 * `updatedAt` is the last interaction, which an edit does not move.
 */
function companyDiffers(patch: CrmCompanyPatch) {
  return (query: Query): boolean => {
    const key = query.queryKey;
    if (key[0] !== 'crm' || key[1] !== 'company') return false;
    if (refused(query, 'company', patch.id)) return true;
    const data = query.state.data;
    if (!isRecord<CrmCompanyResponse>(data) || data.id !== patch.id)
      return false;
    return (
      data.hidden !== patch.hidden ||
      (data.name ?? null) !== patch.crmCompanyName ||
      (data.iconUrl ?? null) !== patch.iconUrl ||
      (data.customLogoFileId ?? null) !== patch.customLogoFileId ||
      data.emailSync !== patch.emailSync ||
      data.domains.map(({ domain }) => domain).join('\n') !==
        patch.domains.join('\n')
    );
  };
}

/** The reads that hold a person the viewer can no longer see. */
function holdsRemovedContact(id: string) {
  return (query: Query): boolean =>
    readsRecord(query, 'contact', id) ||
    (query.queryKey[0] === 'crm' &&
      query.queryKey[1] === 'contactByEmail' &&
      isRecord(query.state.data) &&
      query.state.data.id === id);
}

/** A person's detail or address lookup holding someone at `companyId`. */
function readsPersonAt(query: Query, companyId: string): boolean {
  const key = query.queryKey;
  if (key[0] !== 'crm') return false;
  if (key[1] !== 'contact' && key[1] !== 'contactByEmail') return false;
  const data = query.state.data;
  return isRecord<CrmContactResponse>(data) && data.companyId === companyId;
}

/** The reads that hold a company the viewer can no longer see, or its people. */
function holdsRemovedCompany(id: string) {
  return (query: Query): boolean =>
    readsRecord(query, 'company', id) ||
    isCompanyContactsQuery(query.queryKey, id) ||
    readsPersonAt(query, id);
}

/** A person's detail whose read failed before it held anyone. */
function refusedPerson(query: Query): boolean {
  const key = query.queryKey;
  return (
    key[0] === 'crm' &&
    key[1] === 'contact' &&
    query.state.status === 'error' &&
    query.state.data === undefined
  );
}

/**
 * A company's people shown in an archive state the company no longer has, or
 * refused as an archive refuses them: an archive or restore of a company sets
 * every person in it, and past the people the server patches one by one it
 * patches only the company. A person archived on their own, and the Archived
 * tab, are left alone when the company's state hasn't changed.
 */
function peopleMoved(
  patch: CrmCompanyPatch,
  hiddenBefore: boolean | undefined
) {
  const moved = hiddenBefore !== undefined && hiddenBefore !== patch.hidden;
  return (query: Query): boolean => {
    const data = query.state.data;
    const refusedHere = query.state.status === 'error' && !patch.hidden;
    if (refusedPerson(query)) return refusedHere;
    if (readsPersonAt(query, patch.id)) {
      if (refusedHere || moved) return true;
      const person = data as CrmContactDetailResponse;
      const company = contactCompanySummary(person);
      if (company) return company.hidden !== patch.hidden;
      return patch.hidden && !person.hidden;
    }
    if (!isCompanyContactsQuery(query.queryKey, patch.id)) return false;
    return (
      refusedHere ||
      moved ||
      (patch.hidden && companyContactsRows(data).some((row) => !row.hidden))
    );
  };
}

/**
 * An address lookup that found no one. A member's lookup of an archived
 * person answers no one, and it matches any of the person's addresses, while
 * the patch restoring them names only their primary one (a company's patch
 * none of its people), so a restore reads all of them again.
 */
function lookupFoundNoOne(query: Query): boolean {
  const [scope, kind] = query.queryKey;
  return (
    scope === 'crm' && kind === 'contactByEmail' && query.state.data === null
  );
}

/** An open person showing their company under the name it had before. */
function personShowsOldName(patch: CrmCompanyPatch) {
  const name = patch.crmCompanyName ?? patch.domains[0] ?? '';
  return (query: Query): boolean => {
    if (!readsPersonAt(query, patch.id)) return false;
    const company = contactCompanySummary(
      query.state.data as CrmContactDetailResponse
    );
    return !!company && contactCompanyName(company) !== name;
  };
}

/**
 * Reads again the open people and companies, and Team lists, that another
 * device's edit, archive or restore changed. The editing device's own reads
 * already hold the edit, so its echo reads nothing. A record the viewer can
 * no longer see fails its read and shows as unavailable; its copies nothing
 * shows are dropped, and a person leaves the Team lists that held them in
 * place.
 */
export function readRemoteCrmEdits(client: QueryClient) {
  return async (patches: CrmRecordPatches) => {
    const companyHidden = (id: string) => {
      const data = client.getQueryData(crmKeys.company(id).queryKey);
      return isRecord<CrmCompanyResponse>(data) ? data.hidden : undefined;
    };
    const removedPeople = new Set(patches.removedContactIds);
    if (removedPeople.size > 0) {
      patchCompanyContacts(client, (contact) =>
        removedPeople.has(contact.id) ? undefined : contact
      );
    }
    const removed = [
      ...patches.removedContactIds.map((id) => holdsRemovedContact(id)),
      ...patches.removedCompanyIds.map((id) => holdsRemovedCompany(id)),
    ];
    const changed = [
      ...patches.contacts.map((patch) => heldBefore(patch)),
      ...patches.companies.map((patch) => companyDiffers(patch)),
      ...patches.companies.map((patch) =>
        peopleMoved(patch, companyHidden(patch.id))
      ),
      ...patches.companies.map((patch) => personShowsOldName(patch)),
      ...(patches.contacts.some((patch) => !patch.hidden) ||
      patches.companies.some(
        (patch) => !patch.hidden && companyHidden(patch.id) !== false
      )
        ? [lookupFoundNoOne]
        : []),
      ...removed,
    ];
    if (changed.length === 0) return;
    // Opening it again must ask the server first, not show its old copy.
    client.removeQueries({
      predicate: (query) =>
        !query.isActive() && removed.some((holds) => holds(query)),
    });
    await client.invalidateQueries({
      predicate: (query) => changed.some((differs) => differs(query)),
    });
  };
}

const keptCurrent = new WeakSet<QueryClient>();

/**
 * Keeps `client`'s CRM reads current with another device's edits from the
 * first CRM view or person card that reads through it, for as long as the
 * client lives: a copy left once they close is read again when it shows, and
 * one of a record the viewer lost is dropped before it can show.
 */
export function keepCrmReadsCurrent(client: QueryClient): void {
  if (keptCurrent.has(client)) return;
  keptCurrent.add(client);
  registerCrmRecordReader(client, readRemoteCrmEdits(client));
}
