import type { CrmCompanyEntity, CrmContactEntity } from '@entity';
import {
  type CacheHost,
  readRecordsByKeys,
  type SearchDocumentWire,
  selectRecords,
} from '@graphql-cache/index';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import {
  GraphqlCrmCompanyCachedIdentityFragmentDoc,
  GraphqlCrmCompanyQuickAccessFieldsFragmentDoc,
  type GraphqlCrmContactFieldsFragment,
  GraphqlCrmContactFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import type { CompanyProjectionHydration } from '../context/crm-sources';

/** Materializes CRM company search hits without requiring the bounded REST feed. */
export async function materializeCachedGraphqlCrmCompanies(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[],
  hydration: CompanyProjectionHydration,
  signal?: AbortSignal
): Promise<{
  items: CrmCompanyEntity[];
  complete?: Promise<CrmCompanyEntity[]>;
  pendingIds?: readonly string[];
}> {
  if (!crmAccessAllowed() || signal?.aborted) return { items: [] };
  const keys = documents
    .filter((document) =>
      document.recordKey.startsWith('GraphqlSoupCrmCompany:')
    )
    .map((document) => document.recordKey);
  if (keys.length === 0) return { items: [] };
  const read = async () => {
    const result = await readRecordsByKeys(
      cacheHost,
      selectRecords(GraphqlCrmCompanyQuickAccessFieldsFragmentDoc),
      keys
    );
    const present = new Set(result.records.map(({ recordKey }) => recordKey));
    const missing = [...new Set(keys.filter((key) => !present.has(key)))];
    if (!missing.length || !crmAccessAllowed() || signal?.aborted) {
      return { records: result.records, missing };
    }
    // Older persisted rows still supply names offline. Read their existing
    // projection while the normal exact-ID hydration fills the new fields.
    const identity = await readRecordsByKeys(
      cacheHost,
      selectRecords(GraphqlCrmCompanyCachedIdentityFragmentDoc),
      missing
    ).catch(() => ({ records: [] }));
    return {
      records: [
        ...result.records,
        ...identity.records.map(({ recordKey, record }) => ({
          recordKey,
          record: {
            ...record,
            iconUrl: undefined,
            customLogoFileId: undefined,
          },
        })),
      ],
      missing,
    };
  };
  const result = await read();
  if (!crmAccessAllowed() || signal?.aborted) return { items: [] };
  const map = (records: typeof result.records): CrmCompanyEntity[] => {
    return records.flatMap(({ recordKey, record }): CrmCompanyEntity[] => {
      if (record.__typename !== 'GraphqlSoupCrmCompany' || record.hidden)
        return [];
      const id = recordKey.slice(recordKey.indexOf(':') + 1);
      return [
        {
          type: 'crm_company',
          id,
          teamId: record.teamId,
          ownerId: record.teamId,
          name: record.name || record.domains[0] || 'Unknown Company',
          hidden: record.hidden,
          iconUrl: record.iconUrl,
          customLogoFileId:
            'customLogoFileId' in record ? record.customLogoFileId : undefined,
          createdAt: record.createdAt,
          updatedAt: record.updatedAt,
          viewedAt: record.viewedAt,
          domains: record.domains.map((domain) => ({
            id: `${id}:${domain}`,
            companyId: id,
            domain,
            createdAt: record.createdAt,
          })),
        },
      ];
    });
  };
  const items = map(result.records);
  const { missing } = result;
  if (!missing.length) return { items };
  const complete = async () => {
    // Keep cached rows available while serial exact-ID requests fill the
    // missing fields. A typed page has at most 500 candidates.
    for (let offset = 0; offset < missing.length; offset += 50) {
      if (!crmAccessAllowed() || signal?.aborted) return [];
      try {
        await hydration.hydrateCompanies(
          missing
            .slice(offset, offset + 50)
            .map((key) => key.slice(key.indexOf(':') + 1)),
          signal
        );
      } catch {
        break;
      }
    }
    if (!crmAccessAllowed() || signal?.aborted) return [];
    try {
      const refreshed = await read();
      if (!crmAccessAllowed() || signal?.aborted) return [];
      return map(refreshed.records);
    } catch {
      // A reset/disconnected cache must not reject the other deferred buckets.
      return crmAccessAllowed() && !signal?.aborted ? items : [];
    }
  };
  return {
    items,
    complete: complete(),
    pendingIds: missing.map((key) => key.slice(key.indexOf(':') + 1)),
  };
}

export function toCrmContactEntity(
  contact: GraphqlCrmContactFieldsFragment
): CrmContactEntity {
  return {
    type: 'crm_contact',
    id: contact.id,
    teamId: contact.contactTeamId,
    ownerId: contact.contactTeamId,
    companyId: contact.contactCompanyId,
    companyName: contact.contactCompanyName,
    email: contact.contactEmail,
    name: contact.crmContactName?.trim() || contact.contactEmail || '',
    hidden: contact.hidden,
    firstInteraction: contact.firstInteraction,
    lastInteraction: contact.lastInteraction,
    createdAt: contact.createdAt,
    updatedAt: contact.updatedAt,
    viewedAt: contact.viewedAt,
  };
}

/** Materializes contact search hits beyond the bounded suggestion feed. */
export async function materializeCachedGraphqlCrmContacts(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[]
): Promise<CrmContactEntity[]> {
  if (!crmAccessAllowed()) return [];
  const keys = documents
    .filter((document) =>
      document.recordKey.startsWith('GraphqlSoupCrmContact:')
    )
    .map((document) => document.recordKey);
  if (keys.length === 0) return [];
  const result = await readRecordsByKeys(
    cacheHost,
    selectRecords(GraphqlCrmContactFieldsFragmentDoc),
    keys
  );
  if (!crmAccessAllowed()) return [];
  return result.records.flatMap(({ record }) =>
    record.__typename === 'GraphqlSoupCrmContact' && !record.hidden
      ? [toCrmContactEntity(record)]
      : []
  );
}
