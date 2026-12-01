import {
  defineQueryFilters,
  soupContinuationInput,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { type CrmCompanyEntity, isCrmCompanyEntity } from '@entity';
import { fetchGraphqlSoupPage } from '@queries/soup/graphql/fetch-page';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';

/** Every visible company, in pages of 500. */
const CRM_EXPORT_COMPANIES_INPUT = soupInputFromQuery(
  defineQueryFilters(
    { include: { crmCompanyHidden: false } },
    { skipTargets: ['ccf'] }
  ),
  { limit: 500, sort: { method: 'UPDATED_AT' } }
);

/** Read every visible company, without changing the active CRM view. */
export async function fetchCrmExportCompanies(
  signal: AbortSignal,
  onProgress: (count: number) => void
) {
  const companies = new Map<string, CrmCompanyEntity>();
  let cursor: string | null = null;
  const cursors = new Set<string>();
  do {
    signal.throwIfAborted();
    const page = await fetchGraphqlSoupPage(
      cursor
        ? soupContinuationInput(CRM_EXPORT_COMPANIES_INPUT.initial, cursor)
        : CRM_EXPORT_COMPANIES_INPUT,
      // An export reads the server's list, never a cached or offline copy.
      { signal, requestPolicy: 'network-only', allowOfflineFallback: false }
    );
    signal.throwIfAborted();
    for (const record of page.items) {
      const entity = graphqlSoupEntity(record);
      if (entity && isCrmCompanyEntity(entity))
        companies.set(entity.id, entity);
    }
    onProgress(companies.size);
    cursor = page.nextCursor;
    if (cursor && cursors.has(cursor))
      throw new Error('Export pagination did not advance. Please retry.');
    if (cursor) cursors.add(cursor);
  } while (cursor);
  return [...companies.values()];
}
