import {
  type FacetSelection,
  NIL_UUID,
  type SoupSearchMatchType,
} from '@app/features/soup';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { SearchSoupQueryArgs } from '@queries/soup/search';
import type {
  EntityFilters,
  PropertyFilter as SearchPropertyFilter,
} from '@service-search/generated/models';
import type { TaskDatePredicate } from '../core/task-due-date';
import {
  EMPTY_TASK_FACET_CONTEXT,
  getTaskFacetOption,
  resolveTaskPersonId,
  type TaskFacetContext,
  type TaskFacetOption,
} from '../filters/task-facets';
import type { TaskReferenceScope, TaskTab } from '../types';

const nonTaskFilters: EntityFilters = {
  calendar_event_filters: { calendar_event_ids: [NIL_UUID] },
  call_filters: { call_ids: [NIL_UUID] },
  channel_filters: { channel_ids: [NIL_UUID] },
  channel_thread_filters: { thread_ids: [NIL_UUID] },
  chat_filters: { chat_ids: [NIL_UUID] },
  crm_company_filters: { company_ids: [NIL_UUID] },
  email_filters: { email_thread_ids: [NIL_UUID] },
  foreign_entity_filters: { ids: [NIL_UUID] },
  project_filters: { project_ids: [NIL_UUID] },
};

const selectedCreators = (
  selection: FacetSelection,
  tab: TaskTab,
  userId: string | undefined
): string[] | undefined => {
  const selected = [
    ...new Set(
      (selection['created-by'] ?? []).map((id) =>
        resolveTaskPersonId(id, {
          ...EMPTY_TASK_FACET_CONTEXT,
          viewerId: userId,
        })
      )
    ),
  ];
  if (tab !== 'created-by-me') {
    return selected.length > 0 ? selected : undefined;
  }
  if (!userId) return [NIL_UUID];
  if (selected.length > 0 && !selected.includes(userId)) return [NIL_UUID];
  return [userId];
};

const selectedPropertyFilters = (
  selection: FacetSelection,
  context: TaskFacetContext
): SearchPropertyFilter[] =>
  Object.entries(selection).flatMap(([facetId, optionIds]) => {
    if (facetId === 'created-by' || facetId === 'tags') return [];

    const resolved = optionIds.flatMap((optionId) => {
      const option = getTaskFacetOption(facetId, optionId, context);
      return option ? [option] : [];
    });

    // One facet can span properties: the Assignee filter matches picked
    // agents on the Agent property and people on Assignees.
    const byProperty = new Map<string, TaskFacetOption[]>();
    for (const option of resolved) {
      if (!option.propertyDefinitionId) continue;
      const options = byProperty.get(option.propertyDefinitionId) ?? [];
      options.push(option);
      byProperty.set(option.propertyDefinitionId, options);
    }

    return [...byProperty].map(([propertyDefinitionId, options]) => {
      const optionIdsForProperty = options.flatMap((option) =>
        option.propertyOptionId ? [option.propertyOptionId] : []
      );
      const entityIdsForProperty = options.flatMap((option) =>
        option.propertyEntityId ? [option.propertyEntityId] : []
      );

      return {
        property_definition_id: propertyDefinitionId,
        entity_type: 'TASK',
        ...(optionIdsForProperty.length > 0
          ? { option_ids: optionIdsForProperty }
          : {}),
        ...(entityIdsForProperty.length > 0
          ? { entity_ids: entityIdsForProperty }
          : {}),
      };
    });
  });

export function buildTaskSearchRequest(options: {
  query: string;
  matchType: SoupSearchMatchType;
  tab: TaskTab;
  userId: string | undefined;
  facets: FacetSelection;
  facetContext?: TaskFacetContext;
  reference?: TaskReferenceScope;
  dueDate?: TaskDatePredicate;
  startDate?: TaskDatePredicate;
}): SearchSoupQueryArgs {
  const facetContext = {
    ...(options.facetContext ?? EMPTY_TASK_FACET_CONTEXT),
    viewerId: options.userId,
  };
  const propertyFilters = selectedPropertyFilters(options.facets, facetContext);
  const dateFilter = (definitionId: string, value?: TaskDatePredicate) => {
    if (!value) return;
    propertyFilters.push({
      property_definition_id: definitionId,
      entity_type: 'TASK',
      ...('dateRange' in value
        ? { date_range: value.dateRange }
        : { has_date: value.hasDate }),
    });
  };
  dateFilter(SYSTEM_PROPERTY_IDS.DUE_DATE, options.dueDate);
  dateFilter(SYSTEM_PROPERTY_IDS.START_DATE, options.startDate);

  if (options.tab === 'my-tasks') {
    propertyFilters.push({
      property_definition_id: SYSTEM_PROPERTY_IDS.ASSIGNEES,
      entity_type: 'TASK',
      entity_ids: [options.userId ?? NIL_UUID],
    });
  }
  if (options.reference) {
    propertyFilters.push({
      property_definition_id: options.reference.propertyDefinitionId,
      entity_type: 'TASK',
      entity_ids: [options.reference.entityId],
    });
  }

  const owners = selectedCreators(options.facets, options.tab, options.userId);
  // Saved views supply stored bindings even when tag labels are unavailable.
  const tagOptionIds = [...new Set(options.facets.tags ?? [])].filter((id) =>
    facetContext.tagPropertyDefinitionByOptionId.has(id)
  );

  return {
    params: { cursor: null, page_size: 100 },
    body: {
      query: options.query,
      match_type: options.matchType,
      search_on: 'name_content',
      filters: {
        ...nonTaskFilters,
        document_filters: {
          sub_types: ['task'],
          ...(owners ? { owners } : {}),
        },
        ...(propertyFilters.length > 0
          ? { property_filters: propertyFilters }
          : {}),
        ...(tagOptionIds.length > 0
          ? { tag_option_ids: tagOptionIds, tag_filter_mode: 'any' }
          : {}),
      },
    },
  };
}
