import type { EntityData } from '@entity';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { DRIVE_FACETS } from '../../drive-view/filters/drive-facets';
import { EMAIL_FACETS } from '../../email-view/filters/email-facets';
import {
  externalCallFilter,
  internalCallFilter,
} from '../../next-soup/filters/call-audience';
import {
  compileGraphqlFacets,
  EMPTY_TAG_FACET_CONTEXT,
  graphqlFiltersFromFacetTrees,
  mergeGraphqlFacetTrees,
  type TagFacetContext,
  testFacets,
} from '../../soup';
import type { CrmActivityViewState } from '../core/activity-view';
import type { CrmActivityTab } from '../core/navigation';
import { CRM_ACTIVITY_ASSOCIATION, crmActivityTrees } from './activity-filter';

const SORT_METHODS = {
  updated_at: 'UPDATED_AT',
  created_at: 'CREATED_AT',
  viewed_at: 'VIEWED_AT',
} as const;

/** Refine, never replace, the fixed CRM and entity-type predicates. */
export function buildCrmActivitySoupInput(
  tab: CrmActivityTab,
  options?: CrmActivityViewState,
  facetContext: TagFacetContext = EMPTY_TAG_FACET_CONTEXT
): SoupInitialInput {
  const facets = options?.facets ?? {};
  const refinements =
    tab === 'email'
      ? compileGraphqlFacets(facets, EMAIL_FACETS, facetContext)
      : compileGraphqlFacets(facets, DRIVE_FACETS, facetContext);
  return {
    limit: 100,
    expand: true,
    sortMethod: SORT_METHODS[options?.sort ?? 'updated_at'],
    sortDirection: options?.direction === 'asc' ? 'ASC' : 'DESC',
    emailView: tab === 'email' ? 'ALL' : undefined,
    filters: graphqlFiltersFromFacetTrees(
      mergeGraphqlFacetTrees(crmActivityTrees(tab), refinements),
      { crmAssociation: CRM_ACTIVITY_ASSOCIATION }
    ),
  };
}

/** Attachment and audience predicates mirror the ordinary Email and Calls lists. */
export function crmActivityItemMatches(
  entity: EntityData,
  tab: CrmActivityTab,
  options: CrmActivityViewState,
  facetContext: TagFacetContext
): boolean {
  if (tab === 'email') {
    return (
      entity.type === 'email' &&
      testFacets(options.facets, EMAIL_FACETS, entity, facetContext)
    );
  }
  if (!testFacets(options.facets, DRIVE_FACETS, entity, facetContext))
    return false;
  if (tab !== 'calls') return true;
  const audience = options.facets.audience?.[0];
  if (audience === 'call-external') return externalCallFilter(entity);
  if (audience === 'call-internal') return internalCallFilter(entity);
  return true;
}
