import { entityMatchesTagFilter } from '@app/constants/list-views';
import type { EntityData } from '@entity';
import type { TaskStatusCategories } from '@property/utils/task-status';
import type { SoupBody, SoupItemsQueryFilters } from '@queries/soup/items';
import { match } from 'ts-pattern';
import { defineQueryFilters } from './filter-store/compile';
import { taskStatusMatchesQuery } from './filter-store/task-status-query';
import {
  type CallStatus,
  callStatusFromAttended,
  type Query,
} from './filter-store/types';

const NIL_UUID = '00000000-0000-0000-0000-000000000000';

const EXCLUDE: string[] = [NIL_UUID];

// Base filter that excludes all entity types by default
export const QUERY_FILTERS_BASE: SoupItemsQueryFilters = {
  agent_session_filters: { ids: EXCLUDE },
  calendar_event_filters: { calendar_event_ids: EXCLUDE },
  call_filters: { call_ids: EXCLUDE },
  channel_filters: { channel_ids: EXCLUDE },
  channel_thread_filters: { thread_ids: EXCLUDE },
  chat_filters: { chat_ids: EXCLUDE },
  crm_company_filters: { company_ids: EXCLUDE },
  document_filters: { document_ids: EXCLUDE },
  email_filters: { email_thread_ids: EXCLUDE },
  foreign_entity_filters: { ids: EXCLUDE },
  project_filters: { project_ids: EXCLUDE },
};

function isIdFilteredOut(ids: string[] | undefined, value: string): boolean {
  if (!ids || ids.length === 0) return false;
  return !ids.includes(value);
}

function isValueFilteredOut(
  values: string[] | undefined,
  value: string | null | undefined
): boolean {
  if (!values || values.length === 0) return false;
  if (!value) return true;
  return !values.includes(value);
}

function isAnyValueFilteredOut(
  values: string[] | undefined,
  candidates: (string | null | undefined)[]
): boolean {
  if (!values || values.length === 0) return false;
  return !candidates.some(
    (candidate) => candidate && values.includes(candidate)
  );
}

function isAttendedFilteredOut(
  attendedFilter: boolean | null | undefined,
  itemAttended: boolean
): boolean {
  if (attendedFilter !== true && attendedFilter !== false) return false;
  return itemAttended !== attendedFilter;
}

function isCallAttendanceFilteredOut(
  statusFilter: CallStatus | null | undefined,
  attendedFilter: boolean | null | undefined,
  itemStatus: CallStatus | null | undefined,
  itemAttended: boolean
): boolean {
  if (statusFilter !== undefined && statusFilter !== null) {
    return (
      (itemStatus ?? callStatusFromAttended(itemAttended)) !== statusFilter
    );
  }

  return isAttendedFilteredOut(attendedFilter, itemAttended);
}

/** The opt-in rule the server applies to initiatives and agent sessions. */
function optsInOwned(
  optedIn: boolean,
  ids: string[] | undefined,
  owners: string[] | undefined,
  entity: { id: string; ownerId?: string | null }
): boolean {
  return (
    optedIn &&
    !isIdFilteredOut(ids, entity.id) &&
    !isValueFilteredOut(owners, entity.ownerId)
  );
}

// TODO: this only supports the subset of soup filters needed for cache matching.
export function filterEntityByRequestBody(
  entity: EntityData,
  body: SoupBody
): boolean {
  return match(entity)
    .with(
      { type: 'document' },
      (document) =>
        !isIdFilteredOut(body.document_filters?.document_ids, document.id) &&
        !isValueFilteredOut(body.document_filters?.owners, document.ownerId) &&
        !isValueFilteredOut(
          body.document_filters?.sub_types,
          document.subType?.type
        )
    )
    .with(
      { type: 'chat' },
      (chat) => !isIdFilteredOut(body.chat_filters?.chat_ids, chat.id)
    )
    .with(
      { type: 'channel' },
      (channel) =>
        !isIdFilteredOut(body.channel_filters?.channel_ids, channel.id) &&
        !isAnyValueFilteredOut(body.channel_filters?.thread_ids, [
          channel.latestMessage?.threadId,
          channel.latestRootMessage?.threadId,
        ])
    )
    .with(
      { type: 'channel_thread' },
      (thread) =>
        !isIdFilteredOut(body.channel_thread_filters?.thread_ids, thread.id) &&
        !isIdFilteredOut(
          body.channel_thread_filters?.channel_ids,
          thread.channelId
        ) &&
        !isValueFilteredOut(
          body.channel_thread_filters?.root_sender_ids,
          thread.senderId
        )
    )
    .with(
      { type: 'project' },
      (folder) => !isIdFilteredOut(body.project_filters?.project_ids, folder.id)
    )
    .with(
      { type: 'email' },
      (email) =>
        !isIdFilteredOut(body.email_filters?.email_thread_ids, email.id)
    )
    .with(
      { type: 'call' },
      (call) =>
        !isIdFilteredOut(body.call_filters?.call_ids, call.id) &&
        !isCallAttendanceFilteredOut(
          body.call_filters?.status,
          body.call_filters?.attended,
          call.status,
          call.attended
        )
    )
    .with(
      { type: 'crm_company' },
      (company) =>
        !isIdFilteredOut(body.crm_company_filters?.company_ids, company.id)
    )
    .with(
      { type: 'foreign' },
      (foreign) =>
        !isIdFilteredOut(body.foreign_entity_filters?.ids, foreign.id) &&
        !isIdFilteredOut(
          body.foreign_entity_filters?.foreign_entity_ids,
          foreign.foreignId
        ) &&
        !isValueFilteredOut(
          body.foreign_entity_filters?.foreign_entity_sources,
          foreign.foreignSource === 'unknown'
            ? foreign.rawForeignSource
            : foreign.foreignSource
        )
    )
    .with(
      { type: 'calendar_event' },
      (event) =>
        !isIdFilteredOut(
          body.calendar_event_filters?.calendar_event_ids,
          event.id
        )
    )
    .with({ type: 'initiative' }, (initiative) => {
      const filters = body.initiative_filters;
      // Match the server's opt-in rule; cached projects never leak into tasks
      // or folders when an older Soup caller has no initiative filter.
      const optedIn =
        filters?.include === true ||
        Boolean(filters?.initiative_ids?.length) ||
        Boolean(filters?.owners?.length) ||
        (filters?.name !== undefined && filters.name !== null) ||
        (filters?.due_after !== undefined && filters.due_after !== null) ||
        (filters?.due_before !== undefined && filters.due_before !== null) ||
        Boolean(filters?.notification_filters?.states?.length);
      return optsInOwned(
        optedIn,
        filters?.initiative_ids,
        filters?.owners,
        initiative
      );
    })
    .with({ type: 'agent_session' }, (session) => {
      const filters = body.agent_session_filters;
      // Agent sessions are opt-in on the server: a body that neither includes
      // them nor names ids or owners returns none.
      const optedIn =
        filters?.include === true ||
        Boolean(filters?.ids?.length) ||
        Boolean(filters?.owners?.length);
      return optsInOwned(optedIn, filters?.ids, filters?.owners, session);
    })
    .with(
      { type: 'channel_message' },
      { type: 'crm_contact' },
      { type: 'database' },
      { type: 'form' },
      { type: 'harness' },
      { type: 'team' },
      { type: 'routine' },
      // These partitions are opt-in through the filter AST only, or no Soup
      // row maps to them.
      () => false
    )
    .exhaustive(() => false);
}

/**
 * Map a filter-store {@link Query}'s `include` clause onto the request-body
 * filter shape {@link filterEntityByRequestBody} understands. Only the id and
 * scoping fields that matcher reads are mapped; everything else is left off (see
 * {@link entityMatchesQuery}).
 */
function queryIncludeToRequestBody(query: Query): SoupBody {
  const include = query.include ?? {};
  return {
    document_filters: {
      document_ids: include.documentId,
      owners: include.documentOwnerId,
      sub_types: include.subType,
    },
    agent_session_filters: {
      ids: include.agentSessionId,
      owners: include.agentSessionOwnerId,
      include: include.includeAgentSessions,
    },
    chat_filters: { chat_ids: include.chatId },
    channel_filters: {
      channel_ids: include.channelId,
      thread_ids: include.channelMessageThreadId,
    },
    channel_thread_filters: {
      thread_ids: include.channelThreadId,
      root_sender_ids: include.channelThreadRootSenderId,
    },
    project_filters: { project_ids: include.folderId },
    email_filters: { email_thread_ids: include.threadId },
    call_filters: {
      call_ids: include.callId,
      status: include.callStatus,
      attended: include.callAttended,
    },
    crm_company_filters: { company_ids: include.crmCompanyId },
    foreign_entity_filters: {
      ids: include.foreignEntityRecordId,
      foreign_entity_sources: include.foreignEntitySource,
    },
    calendar_event_filters: { calendar_event_ids: include.calendarEventId },
  };
}

/**
 * Whether a mapped Soup row satisfies a filter-store {@link Query}, mirroring the
 * include-side entity/id/owner scoping the server AST enforces. Used to gate
 * optimistic and websocket cache inserts for queries that drive a list from a
 * raw `Query` (e.g. the dynamic-UI `list` widget) rather than a soup view.
 *
 * The query is first run through {@link defineQueryFilters}, which nil-fills the
 * id filters of every entity type the query never references — so a row whose
 * type is out of scope (e.g. a newly created task inserted into an email-scoped
 * widget) carries a real id against a `[NIL_UUID]` filter and is rejected, the
 * same way the server would never return it. An active tag filter is enforced
 * too, reusing {@link entityMatchesTagFilter} (the same gate the soup view
 * applies), so a newly created untagged row never leaks into a tag-scoped list.
 *
 * Status category intent and exact status selections use the authorized catalog.
 * Other non-tag properties, date ranges, seen/done, importance, `documentWhere`,
 * `emailView`, and other exclude clauses remain permissive so inserts that do
 * belong still appear optimistically.
 */
export function entityMatchesQuery(
  entity: EntityData,
  query: Query,
  categories?: TaskStatusCategories
): boolean {
  if (
    !filterEntityByRequestBody(
      entity,
      queryIncludeToRequestBody(defineQueryFilters(query))
    )
  ) {
    return false;
  }
  if (taskStatusMatchesQuery(entity, query, categories) === false) return false;

  const tagOptionIds = (query.include?.tagFilters ?? []).map((t) => t.value);
  return (
    tagOptionIds.length === 0 ||
    entityMatchesTagFilter(
      entity,
      tagOptionIds,
      query.include?.tagFilterMode ?? 'any'
    )
  );
}

/**
 * Whether a mapped Soup row belongs to a given project, mirroring the
 * parent/project scoping the folder-contents soup query sends to the server:
 * `projectId` on documents, chats and child folders (a folder entity names its
 * parent folder `projectId`). Used to gate optimistic and websocket cache
 * inserts into a folder view so an entity created or opened outside the folder
 * never flashes into its contents before the server refetch corrects it.
 *
 * Types that carry no project (emails, channels, calls, …) stay permissive —
 * membership can't be decided from the row, and an insert that does belong
 * should still appear optimistically.
 */
export function entityMatchesProjectMembership(
  entity: EntityData,
  projectId: string
): boolean {
  return entity.type === 'document' ||
    entity.type === 'chat' ||
    entity.type === 'project'
    ? entity.projectId === projectId
    : true;
}
