import type { CrmCompanyEntity, CrmContactEntity } from '@entity';
import {
  type CacheHost,
  readRecordsByKeys,
  type SearchDocumentWire,
  selectRecords,
} from '@graphql-cache/index';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import {
  GraphqlCrmCompanyQuickAccessFieldsFragmentDoc,
  type GraphqlCrmContactFieldsFragment,
  GraphqlCrmContactFieldsFragmentDoc,
  SoupBackfillDocument,
} from '@service-storage/graphql/generated/graphql';
import { hydrateGraphqlSoup } from '@service-storage/graphql-soup-fetch';

/** Materializes CRM company search hits without requiring the bounded REST feed. */
export async function materializeCachedGraphqlCrmCompanies(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[],
  signal?: AbortSignal
): Promise<CrmCompanyEntity[]> {
  if (!crmAccessAllowed() || signal?.aborted) return [];
  const keys = documents
    .filter((document) =>
      document.recordKey.startsWith('GraphqlSoupCrmCompany:')
    )
    .map((document) => document.recordKey);
  if (keys.length === 0) return [];

  let result = await readRecordsByKeys(
    cacheHost,
    selectRecords(GraphqlCrmCompanyQuickAccessFieldsFragmentDoc),
    keys
  );
  if (!crmAccessAllowed() || signal?.aborted) return [];
  // Additive schema upgrades keep existing cache records. Refresh only visible
  // search hits whose selected fields are missing, through normal hydration.
  const present = new Set(result.records.map(({ recordKey }) => recordKey));
  const missing = [...new Set(keys.filter((key) => !present.has(key)))];
  // A typed page has at most 500 candidates. Keep every hit reachable while
  // bounding each request to 50 exact IDs; completed records need no refresh.
  for (let offset = 0; offset < missing.length; offset += 50) {
    if (!crmAccessAllowed() || signal?.aborted) return [];
    const input = buildGraphqlEntitiesSoupInput(
      missing.slice(offset, offset + 50).map((key) => ({
        entityType: 'COMPANY',
        entityId: key.slice(key.indexOf(':') + 1),
      }))
    );
    if (!input) continue;
    try {
      await hydrateGraphqlSoup(SoupBackfillDocument, { input }, { signal });
    } catch {
      // Offline or denied requests must not hide already-complete cache hits.
      break;
    }
  }
  if (!crmAccessAllowed() || signal?.aborted) return [];
  if (missing.length > 0) {
    result = await readRecordsByKeys(
      cacheHost,
      selectRecords(GraphqlCrmCompanyQuickAccessFieldsFragmentDoc),
      keys
    );
  }
  if (!crmAccessAllowed() || signal?.aborted) return [];
  return result.records.flatMap(({ recordKey, record }): CrmCompanyEntity[] => {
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
        customLogoFileId: record.customLogoFileId,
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
