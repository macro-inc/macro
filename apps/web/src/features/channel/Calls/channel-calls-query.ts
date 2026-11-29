import {
  clause,
  compileGraphqlClause,
  confine,
  graphqlFiltersFromFacetTrees,
  NIL_UUID,
} from '@app/features/soup/filters';
import type { SoupSearchRequest } from '@app/features/soup/search';
import type { SearchSoupQueryArgs } from '@queries/soup/search';
import type { EntityFilters } from '@service-search/generated/models';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';

/** Every non-call type is pinned to an id that cannot exist. */
function excludedNonCallFilters(): EntityFilters {
  return {
    agent_session_filters: { ids: [NIL_UUID] },
    calendar_event_filters: { calendar_event_ids: [NIL_UUID] },
    channel_filters: { channel_ids: [NIL_UUID] },
    channel_thread_filters: { thread_ids: [NIL_UUID] },
    chat_filters: { chat_ids: [NIL_UUID] },
    crm_company_filters: { company_ids: [NIL_UUID] },
    document_filters: { document_ids: [NIL_UUID] },
    email_filters: { email_thread_ids: [NIL_UUID] },
    foreign_entity_filters: { ids: [NIL_UUID] },
    project_filters: { project_ids: [NIL_UUID] },
  };
}

/** The Soup input for the calls recorded in a single channel, newest first. */
export function channelCallsSoupInput(channelId: string): SoupInitialInput {
  return {
    limit: 100,
    expand: true,
    sortMethod: 'UPDATED_AT',
    sortDirection: 'DESC',
    filters: graphqlFiltersFromFacetTrees(
      compileGraphqlClause(
        confine({
          callf: clause.eq('callChannelId', channelId),
        })
      )
    ),
  };
}

/** Name and transcript search for the calls recorded in one channel. */
export function buildChannelCallsSearchRequest(
  channelId: string,
  search: SoupSearchRequest
): SearchSoupQueryArgs {
  return {
    params: { cursor: null, page_size: 100 },
    body: {
      query: search.query,
      match_type: search.matchType,
      search_on: 'name_content',
      filters: {
        ...excludedNonCallFilters(),
        call_filters: { channel_ids: [channelId] },
      },
    },
  };
}
