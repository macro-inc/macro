import type {
  CrmCompanyPatch,
  CrmContactPatch,
  CrmRecordPatches,
} from '@queries/soup/graphql/crm-record-revalidation';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import type { Query, QueryClient } from '@tanstack/solid-query';
import { companyContactsRow, isCompanyContactsQuery } from './company-contacts';

/** Whether two server timestamps name one instant, in whatever format. */
function sameInstant(a: string, b: string): boolean {
  return Date.parse(a) === Date.parse(b);
}

function isRecord<T extends { id: string }>(data: unknown): data is T {
  return !!data && typeof data === 'object' && 'id' in data;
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
    const data = query.state.data;
    if (!isRecord<CrmCompanyResponse>(data) || data.id !== patch.id)
      return false;
    return (
      (data.name ?? null) !== patch.crmCompanyName ||
      (data.iconUrl ?? null) !== patch.iconUrl ||
      (data.customLogoFileId ?? null) !== patch.customLogoFileId ||
      data.emailSync !== patch.emailSync ||
      data.domains.map(({ domain }) => domain).join('\n') !==
        patch.domains.join('\n')
    );
  };
}

/**
 * Reads again the open people and companies, and Team lists, that another
 * device's edit changed. The editing device's own reads already hold the
 * edit, so its echo reads nothing.
 */
export function readRemoteCrmEdits(client: QueryClient) {
  return async (patches: CrmRecordPatches) => {
    await Promise.all([
      ...patches.contacts.map((patch) =>
        client.invalidateQueries({ predicate: heldBefore(patch) })
      ),
      ...patches.companies.map((patch) =>
        client.invalidateQueries({ predicate: companyDiffers(patch) })
      ),
    ]);
  };
}
