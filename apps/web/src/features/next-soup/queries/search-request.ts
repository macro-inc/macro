import {
  NIL_UUID,
  type QueryState,
} from '@app/features/next-soup/filters/filter-store';
import type { SoupSearchRequest } from '@app/features/soup/search';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  builtinTaskStatusCategory,
  type TaskStatusCategories,
  taskStatusIdsForCategory,
} from '@property/utils/task-status';
import type {
  EntityFilters,
  PropertyFilter,
  UnifiedSearchRequest,
} from '@service-search/generated/models';
import { agentSessionSearchFilters } from './agent-session-search-filters';

// Map the tasks-view property filters (status/priority/assignee/custom) into the
// search request shape, mirroring the soup path so search and soup agree. Values
// are grouped by property id: multiple values on one property are OR'd (a task
// matches any of them), and different properties are AND'd. Select options go to
// option_ids, entity refs to entity_ids.
function includePropertiesToFilters(
  properties: QueryState['include']['properties']
): PropertyFilter[] {
  if (!properties?.length) return [];
  const byPropId = new Map<string, PropertyFilter>();
  for (const p of properties) {
    let filter = byPropId.get(p.propertyId);
    if (!filter) {
      filter = { property_definition_id: p.propertyId };
      byPropId.set(p.propertyId, filter);
    }
    if (p.type === 'select') {
      filter.option_ids = [...(filter.option_ids ?? []), p.value];
    } else {
      filter.entity_ids = [...(filter.entity_ids ?? []), p.value];
    }
  }
  return [...byPropId.values()];
}

function filterDataToQueryFilters(
  data: QueryState,
  statusCategories?: TaskStatusCategories
): EntityFilters {
  const filters: EntityFilters = {};
  const { include } = data;
  filters.agent_session_filters = agentSessionSearchFilters(include);

  // Calendar events are searchable by title, so they are scoped like every
  // other entity type: a view that names ids gets them, one that names none
  // leaves the type unfiltered. Views that should not surface events keep
  // NIL-excluding them (the inbox feed does), and every view's client
  // predicates gate the merged pool regardless.
  if (include.calendarEventId?.length) {
    filters.calendar_event_filters = {
      calendar_event_ids: include.calendarEventId,
    };
  }

  // Document filters
  if (
    include.documentId?.length ||
    include.fileType?.length ||
    include.subType?.length ||
    include.projectId?.length ||
    include.documentOwnerId?.length
  ) {
    filters.document_filters = {
      document_ids: include.documentId,
      file_types: include.fileType,
      sub_types: include.subType,
      project_ids: include.projectId,
      owners: include.documentOwnerId,
    };
  }

  // Email filters
  if (
    include.threadId?.length ||
    include.emailSender?.length ||
    include.emailShared ||
    include.emailImportance !== undefined ||
    include.emailLinkId?.length
  ) {
    filters.email_filters = {
      email_thread_ids: include.threadId,
      senders: include.emailSender,
      shared: include.emailShared,
      importance: include.emailImportance,
      link_ids: include.emailLinkId,
    };
  }

  // Channel filters
  if (
    include.channelId?.length ||
    include.channelType?.length ||
    include.channelSenderId?.length ||
    include.channelMessageThreadId?.length
  ) {
    filters.channel_filters = {
      channel_ids: include.channelId,
      channel_types: include.channelType,
      sender_ids: include.channelSenderId,
      thread_ids: include.channelMessageThreadId,
    };
  }

  // Channel thread filters
  if (
    include.channelThreadId?.length ||
    include.channelThreadRootSenderId?.length ||
    include.channelThreadParticipantId?.length
  ) {
    filters.channel_thread_filters = {
      thread_ids: include.channelThreadId,
      root_sender_ids: include.channelThreadRootSenderId,
      participant_ids: include.channelThreadParticipantId,
    };
  }

  // Chat filters
  if (
    include.chatId?.length ||
    include.chatOwnerId?.length ||
    include.chatProjectId?.length
  ) {
    filters.chat_filters = {
      chat_ids: include.chatId,
      owners: include.chatOwnerId,
      project_ids: include.chatProjectId,
    };
  }

  // Project/folder filters
  if (include.folderId?.length || include.folderOwnerId?.length) {
    filters.project_filters = {
      project_ids: include.folderId,
      owners: include.folderOwnerId,
    };
  }

  // Call filters
  if (
    include.callId?.length ||
    include.callChannelId?.length ||
    include.callSpeakerId?.length ||
    include.callStatus !== undefined ||
    include.callAttended !== undefined
  ) {
    filters.call_filters = {
      call_ids: include.callId,
      channel_ids: include.callChannelId,
      speaker_ids: include.callSpeakerId,
      status: include.callStatus,
      attended:
        include.callStatus === undefined ? include.callAttended : undefined,
    };
  }

  // Foreign entity filters
  if (
    include.foreignEntityRecordId?.length ||
    include.foreignEntitySource?.length
  ) {
    filters.foreign_entity_filters = {
      ids: include.foreignEntityRecordId,
      foreign_entity_sources: include.foreignEntitySource,
    };
  }

  // Property filters (status, priority, assignees, custom)
  const propertyFilters = includePropertiesToFilters(include.properties);
  // Keep A/B on the existing exact-option search contract until C verifies
  // the category index backfill. Negative refinements remain client-side.
  const categories = data.taskStatusCategories?.include ?? [];
  if (categories.length > 0) {
    const ids = new Set(
      categories
        .flatMap((category) =>
          taskStatusIdsForCategory(category, statusCategories)
        )
        .filter((id) => builtinTaskStatusCategory(id) !== undefined)
    );
    const existing = propertyFilters.find(
      (filter) => filter.property_definition_id === SYSTEM_PROPERTY_IDS.STATUS
    );
    const selected = existing
      ? (existing.option_ids ?? []).filter((id) => {
          const category =
            statusCategories?.get(id) ?? builtinTaskStatusCategory(id);
          // Preserve unresolved exact choices; client predicates stay fail-closed.
          return category === undefined || categories.includes(category);
        })
      : [...ids];
    const optionIds = selected.length ? selected : [NIL_UUID];
    if (existing) existing.option_ids = optionIds;
    else
      propertyFilters.push({
        property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
        option_ids: optionIds,
      });
  }
  if (propertyFilters.length) {
    filters.property_filters = propertyFilters;
  }

  // Tags: match on the option ids alone (globally unique), combined across
  // all tag definitions. No definition id is sent — the backend matches
  // values only. The mode picks any-of (default) vs all-of combining.
  if (include.tagFilters?.length) {
    filters.tag_option_ids = include.tagFilters.map((t) => t.value);
    if (include.tagFilterMode === 'all') {
      filters.tag_filter_mode = 'all';
    }
  }

  return filters;
}

/** Shared full-text request mapping for Search surfaces. */
export function buildSoupSearchRequest(
  state: QueryState,
  { query, matchType }: SoupSearchRequest,
  statusCategories?: TaskStatusCategories
): { params: { page_size: number }; body: UnifiedSearchRequest } {
  const baseFilters = filterDataToQueryFilters(state, statusCategories);

  // CRM is opt-in on the backend. A view includes CRM in search unless it
  // NIL-excludes the CRM target (the same sentinel pattern other entity
  // types use) — so the Companies view (CRM-scoped) searches CRM, while
  // every other view (including the global Search view) excludes it.
  const includeCrm = !(state.include.crmCompanyId ?? []).includes(NIL_UUID);
  const body: UnifiedSearchRequest = includeCrm
    ? {
        search_on: 'name_content',
        match_type: matchType,
        term_matching: 'dynamic',
        query,
        include_crm: true,
        filters: {
          ...baseFilters,
          crm_company_filters: {
            company_ids: state.include.crmCompanyId,
            hidden: state.include.crmCompanyHidden,
          },
        },
      }
    : {
        search_on: 'name_content',
        match_type: matchType,
        term_matching: 'dynamic',
        query,
        filters: baseFilters,
      };

  return { params: { page_size: 100 }, body };
}
