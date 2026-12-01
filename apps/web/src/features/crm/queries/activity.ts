import type { useSoupItemsQuery } from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import {
  EMPTY_TAG_FACET_CONTEXT,
  type TagFacetContext,
  tagFacetReady,
} from '../../soup';
import type { CrmActivityViewState } from '../core/activity-view';
import type { CrmActivityTab } from '../core/navigation';
import { buildCrmActivitySoupInput } from './activity-options';

/** A bounded query for the complete authorized CRM activity feed. */
export function useCrmActivityQuery(
  createQuery: typeof useSoupItemsQuery,
  tab: Accessor<CrmActivityTab>,
  userId: Accessor<string | undefined>,
  options?: Accessor<CrmActivityViewState>,
  facetContext: Accessor<TagFacetContext> = () => EMPTY_TAG_FACET_CONTEXT,
  tagsReady: Accessor<boolean> = () => true
) {
  return createQuery(
    () => buildCrmActivitySoupInput(tab(), options?.(), facetContext()),
    () => ({
      enabled:
        !!userId() && tagFacetReady(options?.().facets ?? {}, tagsReady()),
    })
  );
}
