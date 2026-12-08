/**
 * Creating a task through GraphQL under a client-chosen UUIDv7.
 *
 * The optimistic record is the task as Soup lists it, keyed by the id the
 * server will create it under, so mounted lists show it at once and the
 * server's answer replaces it in place. Sending the same create again (the
 * durable queue after a reload, or a recovered draft) returns the task the
 * first send made, so a replay never makes a second task.
 */

import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { optimisticMutationContext } from '@graphql-cache/exchange/optimistic';
import {
  type CacheHost,
  type OptimisticUpdate,
  optimisticMutationDispositionOf,
  type QueryRevalidation,
  readRecordsByKeys,
  select,
  selectRecords,
  upsertEmbeddedLink,
} from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { PropertyApiValues } from '@property/types';
import type { CombinedError } from '@urql/core';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { parse, stringify, v7 as uuidv7, validate, version } from 'uuid';
import {
  CreateTaskDocument,
  type CreateTaskMutation,
  type CreateTaskPropertyInput,
  type GraphqlPropertyDataType,
  type GraphqlPropertyEntityType,
  type GraphqlSetPropertyValue,
  GroupSoupDocument,
  type GroupSoupQueryVariables,
  type SoupItemFieldsFragment,
  SoupItemFieldsFragmentDoc,
  type SoupPropertyFieldsFragment,
} from '../service-clients/service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '../service-clients/service-storage/graphql-soup';
import { queryAccountSession } from './auth/account-scope';
import { cachedUserId } from './auth/cached-user-id';
import { whileWaitHolds } from './properties/catalog/settle';
import { observePropertyMutationSettlements } from './properties/graphql/mutation-settlements';
import {
  apiValuesToGraphqlPropertyValue,
  temporaryGraphqlPropertyId,
} from './properties/graphql-optimistic';
import { PropertyWriteRefused } from './properties/save-refusal';
import { refetchSoupEntity } from './soup/cache';
import {
  getActiveGraphqlSoupRevalidations,
  getUnmaintainedGraphqlSoupRevalidations,
} from './soup/graphql/active-queries';
import { localSoupGroupKeys } from './soup/graphql/grouped-local-projection';
import {
  graphqlExprExcludes,
  soupInputFilters,
} from './soup/graphql/input-readers';

/** What the optimistic record says about a property's definition. */
export type TaskPropertyDefinition = {
  displayName: string;
  dataType: GraphqlPropertyDataType;
  isMultiSelect: boolean;
  specificEntityType: GraphqlPropertyEntityType | null;
  isSystem: boolean;
  isMetadata: boolean;
};

/** One property value the task is created with. */
export type NewTaskProperty = {
  definitionId: string;
  /** The value as the composer holds it; the optimistic record shows it. */
  value: PropertyApiValues;
  /** The value as the server takes it. */
  input: GraphqlSetPropertyValue;
  /** Missing when the definition has not loaded; the server's answer fills it. */
  definition: TaskPropertyDefinition | undefined;
};

export type NewTask = {
  /** A UUIDv7; the same id sent again returns the same task. */
  id: string;
  title: string;
  content: string;
  properties: readonly NewTaskProperty[];
  pinnedPropertyDefinitionIds?: string[];
  shareWithTeam?: boolean;
};

/** A create the server made. */
export type TaskCreateOutcome =
  /** The server answered this send with the task it made. */
  | { kind: 'committed'; task: SoupItemFieldsFragment }
  /**
   * The cache queued the create (offline, or behind older writes) and its
   * queue sent it later: the server's task went to the cache, and is read
   * back from it (missing when that read failed, or a later edit of the
   * task still waits to send and shows over it).
   */
  | { kind: 'committed-from-queue'; task: SoupItemFieldsFragment | undefined };

/** Why a create did not land; the optimistic task is gone by then. */
export type TaskCreateError =
  /** The server refused it; `code` is its reason (`FORBIDDEN`, `INVALID`, `CONFLICT`, or `CREATE_IN_PROGRESS` once its retries ran out). */
  | { kind: 'refused'; code: string | undefined; message: string }
  /** The request did not complete. */
  | { kind: 'failed'; error: Error };

const TASK_TYPENAME = 'GraphqlSoupDocument';
const NIL_UUID = '00000000-0000-0000-0000-000000000000';

/** Whether `candidate` is an id `createTask` takes: a UUIDv7. */
export function isTaskCreateId(candidate: string | undefined): boolean {
  return (
    candidate !== undefined && validate(candidate) && version(candidate) === 7
  );
}

/** A UUIDv7 task id: `candidate` when it is one, otherwise a new one. */
export function taskCreateId(candidate?: string): string {
  return candidate && isTaskCreateId(candidate) ? candidate : uuidv7();
}

/**
 * The UUIDv7 task id for sending `payload` from submission `submissionId`:
 * the submission's time, and bits from a hash of both. The same send always
 * gets the same id, so sending it again returns the task an earlier send
 * made; an edited send is a new create. A submission id that is not a UUIDv7
 * gets a new id.
 */
export async function taskCreateIdFor(
  submissionId: string,
  payload: string
): Promise<string> {
  if (!isTaskCreateId(submissionId)) return uuidv7();
  const hash = new Uint8Array(
    await crypto.subtle.digest(
      'SHA-256',
      new TextEncoder().encode(`${submissionId}\n${payload}`)
    )
  );
  const bytes = parse(submissionId);
  bytes[6] = 0x70 | (hash[0] & 0x0f);
  bytes[7] = hash[1];
  bytes[8] = 0x80 | (hash[2] & 0x3f);
  bytes.set(hash.subarray(3, 10), 9);
  return stringify(bytes);
}

/** Status starts at Not started unless the create sets it. */
export function withDefaultStatus(
  properties: readonly NewTaskProperty[]
): readonly NewTaskProperty[] {
  if (
    properties.some(
      (property) => property.definitionId === SYSTEM_PROPERTY_IDS.STATUS
    )
  )
    return properties;
  return [
    ...properties,
    {
      definitionId: SYSTEM_PROPERTY_IDS.STATUS,
      value: {
        valueType: 'SELECT_STRING',
        values: [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED],
      },
      input: { selectOption: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED },
      definition: {
        displayName: 'Status',
        dataType: 'SELECT_STRING',
        isMultiSelect: false,
        specificEntityType: null,
        isSystem: true,
        isMetadata: false,
      },
    },
  ];
}

function optimisticProperty(
  taskId: string,
  property: NewTaskProperty
): SoupPropertyFieldsFragment {
  const { value } = property;
  const count =
    ('values' in value ? value.values?.length : undefined) ??
    ('refs' in value ? value.refs?.length : undefined) ??
    0;
  const definition = property.definition ?? {
    displayName: '',
    dataType: value.valueType,
    isMultiSelect: count > 1,
    specificEntityType: null,
    isSystem: Object.values<string>(SYSTEM_PROPERTY_IDS).includes(
      property.definitionId
    ),
    isMetadata: false,
  };
  return {
    id: temporaryGraphqlPropertyId(
      { entityType: 'DOCUMENT', entityId: taskId },
      property.definitionId
    ),
    propertyDefinitionId: property.definitionId,
    ...definition,
    value: apiValuesToGraphqlPropertyValue(property.value),
  };
}

/** The task as Soup will list it once the server has made it. */
export function optimisticTaskRecord(
  task: NewTask,
  ownerId: string,
  now: Date
): CreateTaskMutation['createTask'] {
  const timestamp = now.toISOString();
  const properties = withDefaultStatus(task.properties);
  // Soup reads a task as completed when its Status is Completed.
  const status = properties.find(
    (property) => property.definitionId === SYSTEM_PROPERTY_IDS.STATUS
  )?.input;
  const isCompleted =
    status?.selectOption === PROPERTY_OPTION_IDS.STATUS.COMPLETED;
  return {
    __typename: TASK_TYPENAME,
    id: task.id,
    entityType: 'DOCUMENT',
    appearance: null,
    ownerId,
    fileType: 'md',
    projectId: null,
    createdAt: timestamp,
    updatedAt: timestamp,
    viewedAt: null,
    deletedAt: null,
    cacheProjection: null,
    frecencyScore: null,
    displayName: task.title,
    documentName: task.title,
    isFavorited: false,
    notifications: [],
    // A new task blocks nothing and nothing blocks it; the reply brings the
    // facts if a property it was made with says otherwise.
    taskDependencies: null,
    viewerPermission: {
      __typename: 'GraphqlAccessLevelPermission',
      accessLevel: 'OWNER',
    },
    subType: { __typename: 'GraphqlTaskSubType', isCompleted },
    properties: properties.map((property) =>
      optimisticProperty(task.id, property)
    ),
  };
}

/**
 * The one entity or option a single-valued property input sets, lower-cased:
 * the server stores ids as canonical UUIDs, so a spelling in other letter case
 * names the same one. A multi-valued set can grow on the server (a project's
 * agents join its tasks' assignees), so it never rules a list out.
 */
function singlePropertyValue(
  input: GraphqlSetPropertyValue
): { entityRef: string } | { selectOption: string } | undefined {
  if (input.entityReference)
    return { entityRef: input.entityReference.entityId.toLowerCase() };
  if (input.selectOption !== undefined && input.selectOption !== null)
    return { selectOption: String(input.selectOption).toLowerCase() };
  return undefined;
}

/**
 * Whether a mounted list's filters provably leave the task out: an ANDed
 * condition on a single-valued entity or option property the create sets to
 * another value, such as another project's list. A property the create
 * leaves unset, or a multi-valued one, never excludes it, since the server
 * may fill or extend it.
 */
export function taskListExcludes(input: unknown, task: NewTask): boolean {
  const properties = withDefaultStatus(task.properties);
  return graphqlExprExcludes(
    soupInputFilters(input)?.propertiesFilter,
    (literal) => {
      const property = properties.find(
        ({ definitionId }) =>
          definitionId === String(literal.propertyDefinitionId)
      );
      const set = property && singlePropertyValue(property.input);
      if (!set) return false;
      const value = literal.value as Record<string, unknown> | undefined;
      if ('entityRef' in set) {
        const wanted = value?.entityRef;
        return (
          typeof wanted === 'string' && wanted.toLowerCase() !== set.entityRef
        );
      }
      const wanted = value?.selectOption;
      if (typeof wanted !== 'string' && typeof wanted !== 'number')
        return false;
      return String(wanted).toLowerCase() !== set.selectOption;
    }
  );
}

/**
 * Link the task into the group it falls in on every mounted grouped list
 * whose filters can include it. The cache cannot evaluate a list's filters
 * for a record without server projection facts, so a list whose filters
 * `taskListExcludes` cannot judge shows it there until its read after commit
 * (`projectLocalGroupedSoup` for lists sorted by time).
 */
export function groupedTaskLinks(
  task: NewTask,
  record: SoupItemFieldsFragment,
  now: Date
): OptimisticUpdate[] {
  return getActiveGraphqlSoupRevalidations().flatMap((query) => {
    if (query.document !== GroupSoupDocument) return [];
    const { input } = query.variables as GroupSoupQueryVariables;
    if (
      !input.initial ||
      !inputCanIncludeTasks(input) ||
      taskListExcludes(input, task)
    )
      return [];
    const keys = localSoupGroupKeys(record, input.initial, now);
    if (!keys) return [];
    // Rooted at the reader's own query, so the read after commit is its one read.
    const bins = select(GroupSoupDocument, { input })
      .field('user')
      .field('groupSoup')
      .field('bins');
    return keys.map((key) =>
      upsertEmbeddedLink(bins, {
        listItem: { whereField: 'key', equals: key },
        linkField: 'items',
        countField: 'totalCount',
        entity: { __typename: TASK_TYPENAME, id: record.id },
        // A group the list did not have yet.
        insertFields: { nextCursor: null, label: null, displayOrder: null },
      })
    );
  });
}

/**
 * Whether a mounted list can list a task. A document filter that names only
 * the nil id (no documents) or another sub type (skills, snippets) selects
 * none, as `inputCanIncludeCalls` reads calls; any other list may.
 */
export function inputCanIncludeTasks(input: unknown): boolean {
  return !graphqlExprExcludes(
    soupInputFilters(input)?.documentFilter,
    (literal) =>
      literal.id === NIL_UUID ||
      (typeof literal.subType === 'string' && literal.subType !== 'TASK')
  );
}

/** The mounted lists the cache cannot keep current that could show a task. */
function taskListRevalidations(): QueryRevalidation[] {
  return getUnmaintainedGraphqlSoupRevalidations().filter(({ variables }) =>
    inputCanIncludeTasks((variables as { input?: unknown } | undefined)?.input)
  );
}

const TASK_SELECTION = selectRecords(SoupItemFieldsFragmentDoc);

/**
 * The task a queued create made, as its commit left it in the cache, so the
 * caller can check which of its properties took.
 */
async function committedTask(
  host: CacheHost | undefined,
  record: SoupItemFieldsFragment
): Promise<SoupItemFieldsFragment | undefined> {
  if (!host) return undefined;
  const read = await ResultAsync.fromPromise(
    readRecordsByKeys(host, TASK_SELECTION, [
      `${record.__typename}:${record.id}`,
    ]),
    (error) => error
  );
  if (read.isErr()) {
    console.warn('Reading the created task from the cache failed', read.error);
    return undefined;
  }
  const [found] = read.value.records;
  // A later edit still waiting to send shows over what the create made.
  if (found?.identity?.pending) return undefined;
  return found?.record;
}

function createError(error: CombinedError): TaskCreateError {
  const [first] = error.graphQLErrors;
  if (!first) return { kind: 'failed', error };
  const code = first.extensions?.code;
  return {
    kind: 'refused',
    code: typeof code === 'string' ? code : undefined,
    message: first.message,
  };
}

function createInput(task: NewTask) {
  const properties: CreateTaskPropertyInput[] = withDefaultStatus(
    task.properties
  ).map((property) => ({
    propertyDefinitionId: property.definitionId,
    value: property.input,
  }));
  return {
    id: task.id,
    name: task.title,
    markdown: task.content,
    properties,
    pinnedPropertyDefinitionIds: task.pinnedPropertyDefinitionIds,
    shareWithTeam: task.shareWithTeam,
  };
}

/**
 * Create `task`: it shows in mounted lists at once, the server's answer
 * replaces it in place, and a refused create rolls it back. A create the
 * cache queues (offline, or behind older writes) resolves once its queue
 * sends it, as a queued property option add does.
 */
export function createTask(
  task: NewTask
): Promise<Result<TaskCreateOutcome, TaskCreateError>> {
  return Telemetry.span(
    'task.create',
    async (span): Promise<Result<TaskCreateOutcome, TaskCreateError>> => {
      span.setAttr('document.id', task.id);
      span.setAttr('task.property_count', task.properties.length);
      // Context does not survive the awaits below; the lists read in it.
      const parent = Telemetry.captureContext();
      const fail = (failure: TaskCreateError) => {
        span.setAttr('task.create_outcome', failure.kind);
        if (failure.kind === 'refused' && failure.code)
          span.setAttr('task.create_error_code', failure.code);
        span.error(failure.kind === 'failed' ? failure.error : failure.message);
        return err(failure);
      };
      // A queued create's wait ends with this login, or with its cache.
      const session = queryAccountSession();
      const now = new Date();
      const record = optimisticTaskRecord(task, cachedUserId() ?? '', now);
      const host = getGraphqlSoupCacheHost();
      const admissionTraceparent = span.traceparent();
      span.setAttr('cache.enabled', host !== undefined);
      // Observe before sending: a settlement can arrive before the result.
      const settlements = observePropertyMutationSettlements(host);
      try {
        const result = await getGraphqlSoupClient()
          .mutation(
            CreateTaskDocument,
            { input: createInput(task) },
            {
              // The send joins this span's trace: a live send through the
              // operation, a queued one sent after a reload through its
              // admission traceparent.
              [TRACE_PARENT_CONTEXT_KEY]: span,
              ...optimisticMutationContext<CreateTaskMutation>(
                { createTask: record },
                {
                  uuid: task.id,
                  updates: host ? groupedTaskLinks(task, record, now) : [],
                  revalidations: taskListRevalidations(),
                  clientMetadata: admissionTraceparent
                    ? { admissionTraceparent }
                    : undefined,
                }
              ),
            }
          )
          .toPromise();
        const disposition = optimisticMutationDispositionOf(result);
        let outcome: TaskCreateOutcome;
        if (disposition?.kind === 'queued') {
          span.setAttr('task.create_queued', true);
          try {
            await whileWaitHolds(
              { session, host, when: 'before the task was sent' },
              () => settlements.waitForCommit(disposition.transactionId)
            );
          } catch (error: unknown) {
            // A refusal reported through the queue keeps its code, so a
            // queued create the server refused as `CONFLICT` spends its id.
            if (error instanceof PropertyWriteRefused && error.code)
              return fail({
                kind: 'refused',
                code: error.code,
                message: error.message,
              });
            return fail({
              kind: 'failed',
              error: error instanceof Error ? error : new Error(String(error)),
            });
          }
          outcome = {
            kind: 'committed-from-queue',
            task: await committedTask(host, record),
          };
        } else {
          const error =
            disposition?.kind === 'permanently-failed'
              ? disposition.error
              : result.error;
          if (error) return fail(createError(error));
          if (!result.data)
            return fail({
              kind: 'failed',
              error: new Error('createTask returned no data'),
            });
          outcome = { kind: 'committed', task: result.data.createTask };
        }
        span.setAttr('task.create_outcome', outcome.kind);
        // Mounted recently touched lists take the task from the record the
        // cache now holds, with no request unless that read misses. Without
        // the cache the lists read again, since nothing put the task in them.
        parent.run(() =>
          refetchSoupEntity(task.id, 'document', {
            ownTouch: true,
            refreshGraphql: host === undefined,
          })
        );
        return ok(outcome);
      } finally {
        settlements.dispose();
      }
    }
  );
}
