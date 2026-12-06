import { useCrmCompanySearchSource } from '@app/features/crm/crm-search';
import { useCrmContactMentionSource } from '@app/features/crm/record-adapter';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { disableCrmContactSearch } from '@core/constant/featureFlags';
import { keepUnchangedRows } from '@core/context/quickAccess/unchanged-rows';
import { debouncedDependent } from '@core/util/debounce';
import { matchesTokenSubsequences } from '@core/util/string';
import { validateSearchServiceText } from '@queries/soup/search';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { type Accessor, createMemo } from 'solid-js';
import {
  allowsEntityType,
  type CombinedEntity,
  getEntitySearchText,
} from './entityUtils';

const SERVER_SEARCH_DEBOUNCE_MS = 250;

/**
 * Quick Access holds recent and cached contacts only. A typed search also
 * reads the server's CRM contact search, as Cmd+K and @ mentions do, so any
 * contact Customers > People finds is found here too.
 */
export function createContactSearchRows(
  specificEntityType: Accessor<EntityType | EntityType[] | null | undefined>,
  search: Accessor<string>,
  isExcluded: (id: string) => boolean
) {
  const disabled = useFeatureFlag(disableCrmContactSearch);
  const typed = () =>
    allowsEntityType(specificEntityType(), 'CONTACT') && !disabled().enabled
      ? search().trim()
      : '';
  const settledSearch = debouncedDependent(typed, SERVER_SEARCH_DEBOUNCE_MS);
  const enabled = () => typed().length > 0 && settledSearch().length > 0;
  const source = useCrmContactMentionSource(
    settledSearch,
    enabled,
    () => false
  );
  const pending = () =>
    typed().length > 0 && (typed() !== settledSearch() || source.isLoading());

  return { enabled, pending, isExcluded, source };
}

/**
 * Quick Access holds the 500 most recent companies. A typed search also
 * reads the search service's company name and domain match, where Cmd+K's
 * company results come from, so any company Customers lists is found here.
 */
export function createCompanySearchRows(
  specificEntityType: Accessor<EntityType | EntityType[] | null | undefined>,
  search: Accessor<string>
) {
  const typed = () =>
    allowsEntityType(specificEntityType(), 'COMPANY') ? search().trim() : '';
  const settledSearch = debouncedDependent(typed, SERVER_SEARCH_DEBOUNCE_MS);
  const typedValid = () =>
    typed().length > 0 && validateSearchServiceText(typed());
  const enabled = () =>
    typedValid() && validateSearchServiceText(settledSearch());
  const source = useCrmCompanySearchSource(settledSearch, enabled);
  const pending = () =>
    typedValid() && (typed() !== settledSearch() || source.isLoading());
  // Rows answering an earlier search stay only while they still match. A row
  // keeps its object while its company is unchanged, so a further page does
  // not remount the rows already listed.
  const entities = createMemo((previous: CombinedEntity[]) => {
    if (!enabled()) return [];
    const term = typed();
    const settled = settledSearch() === term;
    const rows = source
      .companies()
      .map(
        (company): CombinedEntity => ({
          kind: 'entity',
          id: company.id,
          data: company,
        })
      )
      .filter(
        (entity) =>
          settled || matchesTokenSubsequences(getEntitySearchText(entity), term)
      );
    return keepUnchangedRows(previous, rows);
  }, []);

  return { enabled, pending, entities, source };
}
