import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
/** Document-storage mutations used by entity surfaces. */

import { databaseEntityMessage } from '@app/features/database/core/write-failure';
import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import { scheduledActionKeys } from '@app/features/routines/queries/keys';
import { analytics } from '@app/lib/analytics';
import { trashDatabase } from '@block-database/queries/trash-database';
import {
  canDuplicateItemType,
  deleteItem,
} from '@core/component/FileList/itemOperations';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { deleteAgentSession } from '@queries/agent-session/entity-mutations';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
  type QueryAccount,
  QueryAccountChangedError,
  queryAccountSession,
} from '@queries/auth/account-scope';
import { callKeys } from '@queries/call/keys';
import { refreshChannelDirectory } from '@queries/channel/directory';
import { channelKeys } from '@queries/channel/keys';
import { queryClient } from '@queries/client';
import {
  getSoupEntityById,
  invalidateSoupEntity,
  invalidateSoupQueriesReferencing,
  optimisticUpdateSoupEntity,
  removeSearchEntities,
  removeSoupEntities,
  removeSoupEntitiesFromQueriesReferencing,
} from '@queries/soup/cache';
import { soupEntityKey } from '@queries/soup/graphql/entity-input';
import {
  createGraphqlSoupDeletion,
  GRAPHQL_SOUP_DELETE_MUTATION_KEY,
  GRAPHQL_SOUP_DELETE_RETENTION_MS,
} from '@queries/soup/graphql/optimistic-deletions';
import { recoverActiveGraphqlSoupQueries } from '@queries/soup/graphql/recover-queries';
import { soupKeys } from '@queries/soup/keys';
import { ownTouchStamp } from '@queries/soup/normalized-cache/own-touch';
import { duplicateDatabase } from '@queries/storage/databases';
import {
  duplicateEntities,
  moveEntities,
  type OnSoupDeletion,
  permanentlyDeleteEntity,
} from '@queries/storage/entity-mutations';
import { databasesKeys, formsKeys } from '@queries/storage/keys';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type { ListedDatabase } from '@service-storage/generated/schemas/listedDatabase';
import type { ListedForm } from '@service-storage/generated/schemas/listedForm';
import type { EntityRefInput } from '@service-storage/graphql/generated/graphql';
import {
  getEntityGraphqlClient,
  getGraphqlCacheHost,
} from '@service-storage/graphql-soup';
import { refetchResources } from '@service-storage/util/refetchResources';
import {
  type MutationFunctionContext,
  onlineManager,
  useMutation,
  useQueryClient,
} from '@tanstack/solid-query';
import { batch } from 'solid-js';
import { type EntityData, getEntityProjectId } from '../types/entity';
import { BulkDeleteFailure } from './bulk-delete-result';

function invalidateDeletedDssItems(
  entities: EntityData[],
  writer: QueryAccount | undefined
): void {
  // A deleted folder's databases and forms return to the root on the server.
  if (entities.some((e) => e.type === 'project')) {
    queryClient.invalidateQueries({ queryKey: databasesKeys.list.queryKey });
    queryClient.invalidateQueries({ queryKey: formsKeys.list.queryKey });
  }
  const channelIds = entities.flatMap((e) =>
    e.type === 'channel' ? [e.id] : []
  );
  if (channelIds.length > 0) {
    const deleted = new Set(channelIds);
    // A deletion settling after another sign-in leaves that sign-in's
    // channel reads alone: it reads everything again itself.
    if (!writer || isCurrentQueryAccount(writer))
      queryClient.invalidateQueries({
        queryKey: channelKeys._def,
        // The deleted channels' own reads. The directory refresh below reads
        // the directory again itself, and Quick Access rereads its cached
        // channels when the cache drops them: both are account-wide reads one
        // deletion should not repeat.
        predicate: ({ queryKey }) =>
          typeof queryKey[2] === 'string' && deleted.has(queryKey[2]),
      });
    // The channel directory rereads its pages, or waits for the soup update:
    // the deleted channels come out at once, with no read of each.
    fireAndForget(
      refreshChannelDirectory([], { removed: channelIds, writer }),
      'channel-delete'
    );
  }
  if (entities.some((e) => e.type === 'call')) {
    queryClient.invalidateQueries({ queryKey: callKeys._def });
  }
  if (entities.some((e) => e.type === 'routine')) {
    const deletedIds = new Set(
      entities.filter((e) => e.type === 'routine').map((e) => e.id)
    );
    queryClient.setQueryData(
      scheduledActionKeys.list.queryKey,
      (current: unknown) => {
        if (!Array.isArray(current)) return current;
        return current.filter(
          (item: { id?: string }) => !item.id || !deletedIds.has(item.id)
        );
      }
    );
    // A sub-routine is listed under its parent, and goes with it.
    queryClient.setQueryData(
      scheduledActionKeys.subRoutines.queryKey,
      (current: unknown) => {
        if (!Array.isArray(current)) return current;
        return current.filter(
          (item: { id?: string; sub_routine?: { parent_id?: string } }) =>
            !(item.id && deletedIds.has(item.id)) &&
            !(
              item.sub_routine?.parent_id &&
              deletedIds.has(item.sub_routine.parent_id)
            )
        );
      }
    );
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.list.queryKey,
    });
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.subRoutines.queryKey,
    });
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.children._def,
    });
    for (const scheduleId of deletedIds) {
      queryClient.removeQueries({
        queryKey: scheduledActionKeys.detail({ scheduleId }).queryKey,
      });
      queryClient.removeQueries({
        queryKey: scheduledActionKeys.history({ scheduleId }).queryKey,
      });
    }
  }
}

async function settleDssDeletes(
  entities: EntityData[],
  deletions: Promise<boolean>[],
  writer: QueryAccount | undefined,
  acknowledgements: Map<string, Promise<boolean>>
) {
  const outcomes = await Promise.allSettled(deletions);
  const results = outcomes.map(
    (outcome) => outcome.status === 'fulfilled' && outcome.value
  );
  // Process confirmed successes before surfacing sibling failures. Never remove
  // failed schedules or skip call invalidation because another API threw.
  try {
    invalidateDeletedDssItems(
      entities.filter((_, index) => results[index]),
      writer
    );
  } catch (error) {
    console.error('Failed to reconcile deleted item caches', error);
  }
  const failure = outcomes.find((outcome) => outcome.status === 'rejected');
  if (results.some((success) => !success)) {
    if (failure && !results.some(Boolean)) throw failure.reason;
    throw new BulkDeleteFailure(
      entities,
      results,
      failure?.reason,
      acknowledgements
    );
  }
  return { results, acknowledgements };
}

function isHistoryList(body: object): boolean {
  const params = 'params' in body ? body.params : undefined;
  if (typeof params !== 'object' || params === null) return false;
  const sort = 'sort_method' in params ? params.sort_method : undefined;
  return (
    sort === undefined || sort === 'viewed_at' || sort === 'viewed_updated'
  );
}

function excludesAllAgentSessions(filter: unknown): boolean {
  if (typeof filter !== 'object' || filter === null) return false;
  if ('&' in filter && Array.isArray(filter['&']))
    return filter['&'].some(excludesAllAgentSessions);
  const literal = 'l' in filter ? filter.l : undefined;
  return (
    typeof literal === 'object' &&
    literal !== null &&
    'id' in literal &&
    literal.id === NIL_UUID
  );
}

function removeDssEntityCaches(entities: EntityData[]) {
  const ids = new Set(entities.map((entity) => entity.id));
  const keys = new Set(
    entities.flatMap((entity) => {
      const key = soupEntityKey(entity);
      return key ? [key] : [];
    })
  );
  return {
    keys,
    soupSnapshot: removeSoupEntities(ids, (item, id) =>
      keys.has(soupEntityKey({ type: item.tag, id }) ?? '')
    ),
    searchSnapshot: removeSearchEntities(ids, (item, id) =>
      keys.has(soupEntityKey({ type: item.type, id }) ?? '')
    ),
  };
}

export function createBulkDeleteDssItemsMutation() {
  const mutationClient = useQueryClient();
  const isDeletable = (entity: EntityData) => {
    const type = entity.type;
    return (
      type === 'agent_session' ||
      type === 'channel' ||
      type === 'chat' ||
      type === 'document' ||
      type === 'project' ||
      type === 'call' ||
      type === 'routine' ||
      type === 'database'
    );
  };
  const isCurrentContext = (context: { accountSession: number }) =>
    context.accountSession === queryAccountSession() &&
    mutationClient
      .getMutationCache()
      .getAll()
      .some((mutation) => mutation.state.context === context);
  // TanStack passes the same function context to onMutate and mutationFn.
  const overlays = new WeakMap<
    MutationFunctionContext,
    ReturnType<typeof createGraphqlSoupDeletion>
  >();
  return useMutation(() => ({
    mutationKey: GRAPHQL_SOUP_DELETE_MUTATION_KEY,
    gcTime: GRAPHQL_SOUP_DELETE_RETENTION_MS,
    meta: { accountSession: queryAccountSession() },
    mutationFn: async (entities: EntityData[], context) => {
      if (context.meta?.accountSession !== queryAccountSession())
        throw new QueryAccountChangedError();
      // The sign-in that deletes: a deletion settling after another sign-in
      // holds nothing in its directory.
      const writer = currentQueryAccount();
      const deletable = entities.filter(isDeletable);
      const acknowledgements = new Map<string, Promise<boolean>>();
      const overlay = overlays.get(context);
      const deletions = deletable.map(async (e) => {
        const key = soupEntityKey(e);
        const acknowledge: OnSoupDeletion | undefined = key
          ? {
              onDispatched: (at) => overlay?.markDispatched(key, at),
              onAcknowledged: (ready) => acknowledgements.set(key, ready),
            }
          : undefined;
        if (e.type === 'agent_session') {
          await deleteAgentSession(e.id);
          return true;
        }
        if (e.type === 'channel') {
          await permanentlyDeleteEntity(
            { type: 'CHANNEL', id: e.id },
            acknowledge
          );
          return true;
        }
        if (e.type === 'call') {
          await permanentlyDeleteEntity(
            { type: 'CALL', id: e.id },
            acknowledge
          );
          return true;
        }
        if (e.type === 'routine') {
          return throwOnErr(() =>
            scheduledActionClient.deleteSchedule({ scheduleId: e.id })
          ).then(() => true);
        }
        if (e.type === 'database') {
          await throwOnErr(() =>
            trashDatabase(getEntityGraphqlClient(), e.id).mapErr((failure) => [
              {
                code: failure.kind,
                message: databaseEntityMessage(failure, 'delete'),
              },
            ])
          );
          return true;
        }
        return deleteItem({ id: e.id, itemType: e.type }, acknowledge);
      });
      return settleDssDeletes(deletable, deletions, writer, acknowledgements);
    },
    onMutate: async (entities: EntityData[], context) => {
      if (context.meta?.accountSession !== queryAccountSession())
        throw new QueryAccountChangedError();
      const deletable = entities.filter(isDeletable);
      const { keys, ...snapshots } = removeDssEntityCaches(deletable);
      const graphqlDeletion = createGraphqlSoupDeletion(
        [...keys],
        mutationClient
      );
      overlays.set(context, graphqlDeletion);
      return {
        ...snapshots,
        accountSession: queryAccountSession(),
        graphqlDeletion,
      };
    },
    onSettled: (outcome, error, entities, context) => {
      if (!context) return;
      const { graphqlDeletion: deletion, accountSession } = context;
      // Logout/cache clearing can outlive an in-flight API call. Do not
      // repopulate session-local tombstones after their mutation was cleared.
      if (!isCurrentContext(context)) {
        deletion.release();
        return;
      }
      const result = error instanceof BulkDeleteFailure ? error : outcome;
      const deletedKeys = entities
        .filter(isDeletable)
        .flatMap((entity, index) => {
          const key = soupEntityKey(entity);
          return result?.results[index] === true && key ? [key] : [];
        });
      const acknowledgements = new Map(result?.acknowledgements);
      const legacyKeys = deletedKeys.filter(
        (key) => !acknowledgements.has(key)
      );
      const historyOnlyKeys = new Set(
        legacyKeys.filter((key) => !key.startsWith('GraphqlSoupAgentSession:'))
      );
      if (legacyKeys.length > 0) {
        // History removals and agent-session deletes have no GraphQL result
        // for the exchange to apply or revalidate. Share one read for them.
        const hasAgentSessionDeletes = legacyKeys.length > historyOnlyKeys.size;
        const ready = recoverActiveGraphqlSoupQueries({
          isPending: () =>
            accountSession === queryAccountSession() &&
            legacyKeys.some((key) => deletion.keys().includes(key)),
          where: (body) =>
            typeof body === 'object' &&
            body !== null &&
            ((hasAgentSessionDeletes &&
              'asf' in body &&
              !!body.asf &&
              !excludesAllAgentSessions(body.asf)) ||
              (historyOnlyKeys.size > 0 && isHistoryList(body))),
        });
        for (const key of legacyKeys) acknowledgements.set(key, ready);
      }
      deletion.settle(deletedKeys, acknowledgements, historyOnlyKeys);
    },
    onError: (error, entities, context) => {
      if (context && !isCurrentContext(context)) {
        context.graphqlDeletion.release();
        return;
      }
      if (error instanceof QueryAccountChangedError) return;
      const partialFailure =
        error instanceof BulkDeleteFailure && error.deletedEntities.length > 0;
      if (partialFailure) {
        // The legacy transactions hold whole snapshots. Restore failed rows,
        // then reapply confirmed removals in one reactive batch so successes
        // never reappear in REST fallback lists or search results.
        batch(() => {
          context?.soupSnapshot.rollback();
          context?.searchSnapshot.rollback();
          removeDssEntityCaches(error.deletedEntities);
        });
      } else {
        context?.soupSnapshot.rollback();
        context?.searchSnapshot.rollback();
      }
      console.error(`Failed to delete dss items`, entities, error);
      toast.failure(partialFailure ? error.message : 'Failed to delete items');
    },
  }));
}

type FolderMovableType =
  | 'document'
  | 'chat'
  | 'project'
  | 'email'
  | 'database'
  | 'form';

const isFolderMovable = (
  entity: EntityData
): entity is EntityData & { type: FolderMovableType } =>
  entity.type === 'document' ||
  entity.type === 'chat' ||
  entity.type === 'project' ||
  entity.type === 'email' ||
  entity.type === 'database' ||
  entity.type === 'form';

const FOLDER_ENTITY_TYPES = {
  document: 'DOCUMENT',
  chat: 'CHAT',
  project: 'PROJECT',
  email: 'EMAIL_THREAD',
  database: 'DATABASE',
  form: 'FORM',
} satisfies Record<FolderMovableType, EntityRefInput['type']>;

// The entity mutation schema accepts at most 100 inputs per request.
const ENTITY_MUTATION_BATCH_SIZE = 100;

async function runEntityBatches<T>(
  entities: readonly T[],
  write: (chunk: T[]) => Promise<boolean>,
  action: DssAction,
  chunkSize = ENTITY_MUTATION_BATCH_SIZE
): Promise<boolean> {
  let succeeded = true;
  for (let offset = 0; offset < entities.length; offset += chunkSize) {
    assertDssAction(action);
    try {
      const chunk = entities.slice(offset, offset + chunkSize);
      if (!(await action.span.run(() => write(chunk)))) succeeded = false;
    } catch (error) {
      if (error instanceof QueryAccountChangedError) throw error;
      console.error('Entity mutation batch failed', error);
      succeeded = false;
    }
  }
  assertDssAction(action);
  return succeeded;
}

type DssAction = { session: number; span: Span };

function startDssAction(
  name: string,
  entities: readonly EntityData[],
  parent?: TraceContext
): DssAction {
  const session = queryAccountSession();
  const span = (parent ?? Telemetry.captureContext()).run(() =>
    Telemetry.span(name)
  );
  span.setAttr('entity.count', entities.length);
  if (entities.length === 1) span.setAttr('entity.id', entities[0].id);
  return { session, span };
}

function assertDssAction(
  action: DssAction | undefined
): asserts action is DssAction {
  if (!action || action.session !== queryAccountSession())
    throw new QueryAccountChangedError();
}

type DssMoveAction = DssAction & {
  moved: EntityData[];
  previous?: Promise<void>;
  finish: () => void;
};

let lastDssMove: { session: number; done: Promise<void> } | undefined;

function startDssMove(
  entities: EntityData[],
  projectId: string | null,
  parent?: TraceContext
): DssMoveAction {
  const action = startDssAction(
    projectId === null ? 'drive.remove_from_folder' : 'drive.move_to_folder',
    entities,
    parent
  );
  const previous =
    lastDssMove?.session === action.session ? lastDssMove.done : undefined;
  let release: (() => void) | undefined;
  const done = new Promise<void>((resolve) => {
    release = resolve;
  });
  const tail = { session: action.session, done };
  lastDssMove = tail;
  return {
    ...action,
    previous,
    moved: [],
    finish() {
      if (lastDssMove === tail) lastDssMove = undefined;
      action.span.end();
      release?.();
    },
  };
}

function trackMove(
  entity: Pick<EntityData, 'id' | 'type'>,
  projectId: string | null
) {
  analytics.track('update_entity', {
    entityType: entity.type,
    entityId: entity.id,
    property: 'parent_project',
    newProjectId: projectId,
  });
}

async function moveDssEntities(
  entities: EntityData[],
  projectId: string | null,
  action: DssMoveAction
) {
  if (!entities.every(isFolderMovable)) {
    throw new Error('Unsupported entity type provided');
  }

  const soup = entities.filter(
    (entity) => entity.type !== 'project' && soupEntityKey(entity)
  );
  const folders = entities.filter(({ type }) => type === 'project');
  const listed = entities.filter((entity) => !soupEntityKey(entity));
  // A selection with listed rows is one online action, even if its first
  // chunk starts connected. None of its chunks can outlive it in the queue.
  const queueable = listed.length === 0;
  const whenOnline = <T>(write: () => Promise<T>) =>
    onlineManager.isOnline()
      ? write()
      : queryClient
          .getMutationCache()
          .build(queryClient, { mutationFn: write, networkMode: 'online' })
          .execute(undefined);
  const move = (chunk: typeof entities, chunkSize?: number) =>
    runEntityBatches(
      chunk,
      async (items) => {
        const send = () => {
          assertDssAction(action);
          return action.span.run(() =>
            moveEntities(
              items.map(({ id, type }) => ({
                entity: { id, type: FOLDER_ENTITY_TYPES[type] },
                projectId,
              })),
              action.span.traceparent(),
              queueable
            )
          );
        };
        const results = await (queueable ? send() : whenOnline(send));
        assertDssAction(action);
        for (const [index, result] of results.entries()) {
          if (result.__typename === 'GraphqlMutationSuccess') {
            const entity = items[index];
            action.moved.push(entity);
            trackMove(entity, projectId);
          }
        }
        return results.every(
          (result) => result.__typename === 'GraphqlMutationSuccess'
        );
      },
      action,
      chunkSize
    );

  const write = async () => {
    const movedSoup = await move(soup);
    // A folder move locks its sharing subtree. Keep one root per request,
    // as before batching, while batching leaf moves.
    const movedFolders = await move(folders, 1);
    const movedListed = await move(listed);
    assertDssAction(action);
    if (action.moved.some((entity) => soupEntityKey(entity)))
      action.span.run(() => refetchResources({ refreshFolders: false }));
    if (!movedSoup || !movedFolders || !movedListed)
      throw new Error('One or more DSS items failed to move');
    return { success: true };
  };
  return queueable ? write() : whenOnline(write);
}

/**
 * Databases and forms reach Drive through their own lists, not Soup: refile
 * them there at once, answering how to put them back.
 */
function refileListedEntities(
  entities: readonly EntityData[],
  projectId: string | null
) {
  const databaseIds = new Set(
    entities.flatMap((e) => (e.type === 'database' ? [e.id] : []))
  );
  const formIds = new Set(
    entities.flatMap((e) => (e.type === 'form' ? [e.id] : []))
  );
  const databases = queryClient.getQueryData<ListedDatabase[]>(
    databasesKeys.list.queryKey
  );
  const forms = queryClient.getQueryData<ListedForm[]>(formsKeys.list.queryKey);
  if (databases && databaseIds.size > 0) {
    queryClient.setQueryData<ListedDatabase[]>(
      databasesKeys.list.queryKey,
      databases.map((listed) =>
        databaseIds.has(listed.database.id)
          ? {
              ...listed,
              database: { ...listed.database, project_id: projectId },
            }
          : listed
      )
    );
  }
  if (forms && formIds.size > 0) {
    queryClient.setQueryData<ListedForm[]>(
      formsKeys.list.queryKey,
      forms.map((listed) =>
        formIds.has(listed.form.id)
          ? { ...listed, form: { ...listed.form, projectId } }
          : listed
      )
    );
  }
  return {
    rollback: () => {
      if (databases && databaseIds.size > 0)
        queryClient.setQueryData(databasesKeys.list.queryKey, databases);
      if (forms && formIds.size > 0)
        queryClient.setQueryData(formsKeys.list.queryKey, forms);
    },
  };
}

/** Re-read the database and form lists after their entities moved. */
function invalidateListedEntities(entities: readonly EntityData[]) {
  if (entities.some((e) => e.type === 'database'))
    fireAndForget(
      queryClient.invalidateQueries({ queryKey: databasesKeys.list.queryKey }),
      'entity-move'
    );
  if (entities.some((e) => e.type === 'form'))
    fireAndForget(
      queryClient.invalidateQueries({ queryKey: formsKeys.list.queryKey }),
      'entity-move'
    );
}

function invalidateAfterMove(
  entityIds: string[],
  destinationProjectId: string,
  hasProjects: boolean,
  failed?: boolean
) {
  if (failed) {
    toast.failure('Failed to move item');
  }

  // Covers queries already containing the entities (including the source folder's list)
  for (const id of entityIds) {
    invalidateSoupEntity(id);
  }
  // Destination folder's list queries don't contain the entities yet, so match by project id in the key
  invalidateSoupQueriesReferencing([destinationProjectId]);
  queryClient.invalidateQueries({ queryKey: ['entity'] });
  // If moving a project, invalidate all project queries since nested projects' breadcrumbs change too
  if (hasProjects) {
    queryClient.invalidateQueries({
      queryKey: ['project'],
    });
  }
}

function optimisticFolderMove(
  entities: EntityData[],
  projectId: string | null,
  sourceProjectIds: string[]
) {
  const txns = entities.flatMap((entity) => {
    if (
      entity.type !== 'document' &&
      entity.type !== 'chat' &&
      entity.type !== 'email'
    )
      return [];
    const current = getSoupEntityById(entity.id);
    return [
      optimisticUpdateSoupEntity({
        tag: entity.type === 'email' ? 'emailThread' : entity.type,
        data: { id: entity.id, projectId },
        frecency_score: current?.frecency_score ?? 0,
        touched_at: ownTouchStamp(entity.id),
      }),
    ];
  });
  if (projectId === null)
    txns.push(
      removeSoupEntitiesFromQueriesReferencing(
        new Set(entities.map((entity) => entity.id)),
        sourceProjectIds
      )
    );
  txns.push(refileListedEntities(entities, projectId));
  return txns;
}

function useDssFolderMove<Variables extends object>(
  describe: (variables: Variables) => {
    entities: EntityData[];
    projectId: string | null;
    parentSpan?: TraceContext;
  }
) {
  const admissions = new WeakMap<Variables, DssMoveAction>();
  return useMutation(() => ({
    networkMode: getGraphqlCacheHost() ? 'always' : 'online',
    mutationFn: (variables: Variables) => {
      const action = admissions.get(variables);
      assertDssAction(action);
      const { entities, projectId } = describe(variables);
      return moveDssEntities(entities, projectId, action);
    },
    onMutate: async (variables: Variables) => {
      const { entities, projectId, parentSpan } = describe(variables);
      const action = startDssMove(entities, projectId, parentSpan);
      admissions.set(variables, action);
      if (action.previous) await action.previous;
      assertDssAction(action);
      const sourceProjectIds =
        projectId === null
          ? [
              ...new Set(
                entities.flatMap((entity) => {
                  const source =
                    getEntityProjectId(entity) ||
                    getSoupEntityProjectId(entity.id);
                  return source ? [source] : [];
                })
              ),
            ]
          : [];
      const txns = optimisticFolderMove(entities, projectId, sourceProjectIds);
      return { txns, sourceProjectIds };
    },
    onSettled: (data, error, variables, context) => {
      const action = admissions.get(variables);
      try {
        if (action?.session !== queryAccountSession()) return;
        const { entities, projectId } = describe(variables);
        const failed = data?.success === false || !!error;
        if (failed) {
          batch(() => {
            // A successful sibling is already committed (or durably queued).
            // Restore the original legacy snapshots, then apply those rows again.
            context?.txns.toReversed().forEach((txn) => txn.rollback());
            if (action.moved.length)
              optimisticFolderMove(
                action.moved,
                projectId,
                context?.sourceProjectIds ?? []
              );
          });
          action.span.error(error);
          console.error('Failed to move DSS items', error);
        }
        action.span.run(() => {
          invalidateListedEntities(entities);
          const ids = entities.map(({ id }) => id);
          const hasProjects = entities.some(({ type }) => type === 'project');
          if (projectId !== null)
            return invalidateAfterMove(ids, projectId, hasProjects, failed);
          if (failed) toast.failure('Failed to remove items from folder');
          for (const id of ids) invalidateSoupEntity(id);
          invalidateSoupQueriesReferencing(context?.sourceProjectIds ?? []);
          queryClient.invalidateQueries({ queryKey: ['entity'] });
          if (hasProjects)
            queryClient.invalidateQueries({ queryKey: ['project'] });
        });
      } finally {
        admissions.delete(variables);
        action?.finish();
      }
    },
  }));
}

export function createMoveToProjectDssEntityMutation() {
  return useDssFolderMove(
    ({
      entity,
      project,
    }: {
      entity: EntityData & { type: 'document' | 'chat' | 'project' };
      project: { id: string };
    }) => ({ entities: [entity], projectId: project.id })
  );
}

export function createBulkRemoveFromProjectDssEntityMutation() {
  return useDssFolderMove(({ entities }: { entities: EntityData[] }) => ({
    entities,
    projectId: null,
  }));
}

export function createBulkMoveToProjectDssEntityMutation() {
  return useDssFolderMove(
    ({
      entities,
      project,
      parentSpan,
    }: {
      entities: (EntityData & { name: string })[];
      project: { id: string; name: string };
      parentSpan?: TraceContext;
    }) => ({ entities, projectId: project.id, parentSpan })
  );
}

/** Source project of a soup-cached entity ('project' items nest it as parentId). */
function getSoupEntityProjectId(entityId: string): string | undefined {
  const cached = getSoupEntityById(entityId);
  if (!cached) return undefined;
  if (cached.tag === 'project') return cached.data.parentId ?? undefined;
  if ('projectId' in cached.data) return cached.data.projectId ?? undefined;
  return undefined;
}

type DssCopyVariables = {
  entities: (EntityData & { name: string })[];
  name: string | ((oldName: string) => string);
};

export function createBulkCopyDssEntityMutation() {
  const admissions = new WeakMap<DssCopyVariables, DssAction>();
  return useMutation(() => ({
    // Copies have server-assigned identities and the base waits in this tab.
    networkMode: 'online',
    mutationFn: async (variables: DssCopyVariables) => {
      const action = admissions.get(variables);
      assertDssAction(action);
      const { entities, name } = variables;
      if (!entities.every((entity) => canDuplicateItemType(entity.type)))
        throw new Error('Unsupported entity type provided');

      const displayName = (original: string) =>
        `${typeof name === 'function' ? name(original) : name} copy`;
      let copied = false;
      const copy = async (items: typeof entities) => {
        const { copies } = await duplicateEntities(
          items.map(({ id, type, name: original }) => ({
            entity: { id, type: type === 'project' ? 'PROJECT' : 'DOCUMENT' },
            displayName: displayName(original),
          }))
        );
        assertDssAction(action);
        for (const [index, result] of copies.entries()) {
          if (result.__typename !== 'GraphqlMutationSuccess') continue;
          const source = items[index];
          copied = true;
          analytics.track('create_entity', {
            entityType: source.type,
            entityId: result.copyId,
            via: 'duplicate',
            sourceEntityId: source.id,
          });
        }
        return copies.every(
          (result) => result.__typename === 'GraphqlMutationSuccess'
        );
      };

      const documents = entities.filter(({ type }) => type === 'document');
      const folders = entities.filter(({ type }) => type === 'project');
      const databases = entities.filter(({ type }) => type === 'database');
      const copiedDocuments = await runEntityBatches(documents, copy, action);
      // A folder can create 100 descendants. Keep their mutation response
      // bounded to one root and its descendants per request.
      const copiedFolders = await runEntityBatches(folders, copy, action, 1);
      // The legacy database route returns its copy ID and updates its own
      // REST-backed list. Soup has no database row.
      const copiedDatabases = await runEntityBatches(
        databases,
        async ([source]) => {
          const result = await duplicateDatabase({
            id: source.id,
            name: displayName(source.name),
          });
          assertDssAction(action);
          if (result.isErr()) return false;
          copied = true;
          analytics.track('create_entity', {
            entityType: source.type,
            entityId: result.value,
            via: 'duplicate',
            sourceEntityId: source.id,
          });
          return true;
        },
        action,
        1
      );
      if (copied)
        action.span.run(() => refetchResources({ refreshFolders: false }));
      if (!copiedDocuments || !copiedFolders || !copiedDatabases)
        throw new Error('One or more DSS items failed to copy');
      return { success: true };
    },

    onMutate: async (variables: DssCopyVariables) => {
      admissions.set(
        variables,
        startDssAction('drive.copy_items', variables.entities)
      );
      // No optimistic row: the IDs are assigned by the server.
      await queryClient.cancelQueries({ queryKey: soupKeys.items._def });
      await queryClient.cancelQueries({ queryKey: soupKeys.astItems._def });
    },

    onSettled: (_data, error, variables) => {
      const action = admissions.get(variables);
      try {
        if (action?.session !== queryAccountSession()) return;
        if (error) {
          action.span.error(error);
          console.error('Failed bulk copy', error);
        }
        queryClient.invalidateQueries({ queryKey: soupKeys.items._def });
        queryClient.invalidateQueries({ queryKey: soupKeys.astItems._def });
        queryClient.invalidateQueries({ queryKey: ['entity'] });
      } finally {
        admissions.delete(variables);
        action?.span.end();
      }
    },
  }));
}
