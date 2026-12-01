import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { type CrmContactEntity, isCrmContactEntity } from '@entity';
import { queryReadyGate } from '@queries/gate';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  type useSoupItemsQuery,
} from '@queries/soup/items';
import { type Accessor, createMemo } from 'solid-js';

/** Every visible contact across the viewer's CRM teams, most recent interaction first. */
export const QUICK_ACCESS_CRM_CONTACTS_INPUT = soupInputFromQuery(
  defineQueryFilters(
    { include: { crmContactHidden: false } },
    { skipTargets: ['crmf'] }
  ),
  { limit: 500, sort: { method: 'UPDATED_AT' } }
).initial;

/**
 * Seeds Quick Access with the most recent visible contacts across the
 * viewer's teams. It reads through the cache-backed Soup list, so a contact
 * created here reaches it without another network read.
 */
export function useQuickAccessCrmContactsQuery(
  useSource: typeof useSoupItemsQuery,
  enabled: Accessor<boolean>
) {
  const query = useSource(
    () => QUICK_ACCESS_CRM_CONTACTS_INPUT,
    () => ({
      ...QUICK_ACCESS_FEED_OPTIONS,
      staleTime: 60_000,
      enabled: enabled(),
    })
  );
  const contacts = createMemo<CrmContactEntity[]>(() =>
    enabled() && queryReadyGate(query)
      ? query.data.entities.filter(
          (entity): entity is CrmContactEntity =>
            isCrmContactEntity(entity) && !entity.hidden
        )
      : []
  );
  return { query, contacts };
}
