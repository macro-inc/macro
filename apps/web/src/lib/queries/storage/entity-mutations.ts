import { fireAndForget } from '@core/util/fireAndForget';
import { isTransientRequestError } from '@core/util/request-error';
import { catchToResult, thrownResultErrorHasCode } from '@core/util/result';
import { recordExternalWrite } from '@graphql-cache/exchange/external-writes';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { queryAccountSession } from '@queries/auth/account-scope';
import { storageServiceClient } from '@service-storage/client';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import type { UpdateSharePermissionRequestV2 } from '@service-storage/generated/schemas/updateSharePermissionRequestV2';
import type {
  DuplicateEntityInput,
  EntityMutationResultFieldsFragment,
  EntityRefInput,
  EntitySharePolicyInput,
  GraphqlEntityAccessLevel,
  GraphqlSharePolicyOperation,
  MoveEntityInput,
} from '@service-storage/graphql/generated/graphql';
import {
  duplicateGraphqlEntities,
  duplicateGraphqlEntity,
  moveGraphqlEntities,
  moveGraphqlEntity,
  permanentlyDeleteGraphqlEntity,
  restoreGraphqlEntity,
  trashGraphqlEntity,
  updateGraphqlEntitySharePolicy,
} from '@service-storage/graphql-entity-mutations';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
import { CombinedError } from '@urql/core';
import { match } from 'ts-pattern';
import {
  getUnmaintainedGraphqlSoupRevalidations,
  refreshActiveGraphqlSoupQueries,
} from '../soup/graphql/active-queries';
import { soupEntityKey } from '../soup/graphql/entity-input';
import {
  prepareGraphqlSoupRestore,
  soupOperationTime,
} from '../soup/graphql/optimistic-deletions';
import { soupItemKey } from '../soup/graphql/reconciliation';
import {
  publishGraphqlFolderEffects,
  refreshActiveGraphqlFoldersQueries,
} from './graphql-folders';

type EntityWriteResult = {
  effectsResolved: boolean;
  listsReadAgain: boolean;
};

async function confirmListRefresh(read: Promise<void>): Promise<boolean> {
  try {
    await read;
    return true;
  } catch {
    return false;
  }
}

/** Reads again the lists a committed write left stale. Without a live cache
 * the client's exchange reads every mounted list before the write settles;
 * when it did, each successfully, nothing is read here, and when one of its
 * reads failed every list is read in its own cursor order. With a live cache
 * the write's returned rows update every list the cache keeps current, so only
 * the others are read. A write whose rows never came back leaves every list
 * stale. A failed read must not turn a committed write into a retryable
 * failure. */
function refreshAfterWrite(
  result: EntityWriteResult,
  trace?: TraceContext
): void;
function refreshAfterWrite(
  result: EntityWriteResult,
  trace: TraceContext | undefined,
  strict: true
): Promise<boolean>;
function refreshAfterWrite(
  result: EntityWriteResult,
  trace?: TraceContext,
  strict = false
) {
  if (result.listsReadAgain) return strict ? Promise.resolve(true) : undefined;
  const unmaintainedOnly =
    result.effectsResolved && getGraphqlCacheHost() !== undefined;
  const refresh = refreshActiveGraphqlSoupQueries({
    unmaintainedOnly,
    ...(strict ? { throwOnError: true } : {}),
    ...(trace ? { trace } : {}),
  });
  if (strict) return confirmListRefresh(refresh);
  fireAndForget(refresh, 'entity-mutation');
}

export type OnSoupDeletion = {
  onDispatched: (dispatchedAt: number) => void;
  onAcknowledged: (acknowledgement: Promise<boolean>) => void;
};

async function deleteEntity(
  entity: EntityRefInput,
  write: typeof trashGraphqlEntity,
  onDeletion: OnSoupDeletion | undefined,
  trace?: TraceContext
) {
  const generation = cacheSessionGeneration.capture();
  const host = onDeletion ? getGraphqlCacheHost() : undefined;
  let result: Awaited<ReturnType<typeof write>>;
  try {
    onDeletion?.onDispatched(soupOperationTime());
    result = await write(entity);
  } catch (error) {
    if (
      host &&
      getGraphqlCacheHost() === host &&
      cacheSessionGeneration.isCurrent(generation) &&
      error instanceof CombinedError &&
      isTransientRequestError(error)
    ) {
      // The server may have trashed the item and its descendants before the
      // response was lost. Restore the failed overlay and read for recovery.
      refreshAfterWrite(
        { effectsResolved: false, listsReadAgain: false },
        trace
      );
    }
    throw error;
  }
  if (!cacheSessionGeneration.isCurrent(generation)) {
    onDeletion?.onAcknowledged(Promise.resolve(false));
    return;
  }
  if (!onDeletion) {
    refreshAfterWrite(result, trace);
    return;
  }
  const key = soupEntityKey(entity);
  const hasTombstone =
    result.cacheEffectsApplied &&
    result.effects.some(
      (effect) =>
        effect.__typename === 'GraphqlCacheDeletion' &&
        `${effect.graphqlTypeName}:${effect.entityId}` === key
    );
  if (hasTombstone) {
    // Raw list snapshots gate release separately. A failed reread of an
    // unrelated unmaintained list must not veto this tombstone.
    refreshAfterWrite(result, trace);
    onDeletion.onAcknowledged(Promise.resolve(true));
    return;
  }
  onDeletion.onAcknowledged(
    refreshAfterWrite({ ...result, effectsResolved: false }, trace, true)
  );
}

export async function moveEntity(
  entity: EntityRefInput,
  projectId: string | null
) {
  // A move the cache queued carries the lists to read once it commits. One
  // sent directly (no live cache, or the queue refused it) reads here, as
  // does one whose rows never came back.
  const result = await moveGraphqlEntity(
    { entity, projectId },
    getUnmaintainedGraphqlSoupRevalidations()
  );
  if (result.queued && result.effectsResolved) return;
  refreshAfterWrite(result);
}

/**
 * `queued` says the durable queue holds the move: it hasn't committed and
 * can still be rejected.
 */
export async function moveEntities(
  inputs: MoveEntityInput[],
  admissionTraceparent?: string,
  queueable = true
) {
  // Database and form metadata lives outside Soup. The GraphQL resolver
  // applies their moves directly, so there is no queue to revalidate readers.
  const soupCount = inputs.filter(({ entity }) => soupEntityKey(entity)).length;
  const session = queryAccountSession();
  const generation = cacheSessionGeneration.capture();
  const trace = Telemetry.captureContext();
  const result = await moveGraphqlEntities(
    inputs,
    queueable && soupCount === inputs.length
      ? getUnmaintainedGraphqlSoupRevalidations()
      : [],
    admissionTraceparent,
    queueable
  );
  if (
    soupCount > 0 &&
    session === queryAccountSession() &&
    cacheSessionGeneration.isCurrent(generation)
  ) {
    const missing = result.results.flatMap((outcome, index) => {
      const { entity } = inputs[index];
      return soupEntityKey(entity) &&
        outcome.__typename === 'GraphqlMutationSuccess' &&
        (!result.effectsResolved ||
          !outcome.effects.some(
            (effect) =>
              effect.__typename === 'SoupUpdated' &&
              effect.item.id === entity.id &&
              effect.item.entityType === entity.type
          ))
        ? [entity]
        : [];
    });
    if (!result.queued || !result.effectsResolved)
      refreshAfterWrite(
        {
          effectsResolved: result.effectsResolved && missing.length === 0,
          listsReadAgain: result.listsReadAgain,
        },
        trace
      );
    if (!result.queued) {
      publishFolderEffects(result.results, generation);
      if (
        missing.some(({ type }) => type === 'PROJECT') &&
        !result.listsReadAgain
      )
        fireAndForget(refreshActiveGraphqlFoldersQueries(trace), 'folder-move');
    }
  }
  return { results: result.results, queued: result.queued };
}

/** `trace` parents the list reads that follow the write. A document the
 * server no longer has refuses the trash; then this device's stale copy is
 * dropped instead, and the trash counts as done. */
export async function trashEntity(
  entity: EntityRefInput,
  onDeletion?: OnSoupDeletion,
  trace?: TraceContext
) {
  const session = queryAccountSession();
  const generation = cacheSessionGeneration.capture();
  const isCurrent = () =>
    session === queryAccountSession() &&
    cacheSessionGeneration.isCurrent(generation);
  try {
    await deleteEntity(entity, trashGraphqlEntity, onDeletion, trace);
  } catch (error) {
    if (
      !(await forgetRefusedMissingDocument(entity, error, onDeletion, {
        isCurrent,
        generation,
      }))
    )
      throw error;
  }
}

/** Only for the account and cache that sent the trash: a sign-out or account
 * switch while it ran leaves the refusal for the caller. */
async function forgetRefusedMissingDocument(
  entity: EntityRefInput,
  error: unknown,
  onDeletion: OnSoupDeletion | undefined,
  {
    isCurrent,
    generation,
  }: { isCurrent: () => boolean; generation: CacheGeneration }
): Promise<boolean> {
  if (entity.type !== 'DOCUMENT' || !isCurrent()) return false;
  const refused = [...MISSING_DOCUMENT_CODES, ...REFUSED_DOCUMENT_CODES].some(
    (code) => thrownResultErrorHasCode(error, code)
  );
  if (!refused) return false;
  const access = await readDocumentDeleteAccess(String(entity.id));
  if (access.kind !== 'missing' || !isCurrent()) return false;
  return forgetMissingEntity(entity, onDeletion, generation);
}

const MISSING_DOCUMENT_CODES = new Set(['NOT_FOUND', 'GONE']);
const REFUSED_DOCUMENT_CODES = new Set(['FORBIDDEN', 'UNAUTHORIZED']);

export type DocumentDeleteAccess =
  | { kind: 'level'; level: AccessLevel }
  /** The server no longer has it (404, 410). */
  | { kind: 'missing' }
  /** The caller may not open it (401, 403). */
  | { kind: 'refused' }
  /** The read failed for another reason (offline, a server error), which
   * says nothing about ownership. */
  | { kind: 'unknown' };

/** A document's access as a delete needs it. */
export async function readDocumentDeleteAccess(
  id: string
): Promise<DocumentDeleteAccess> {
  const metadata = await storageServiceClient.getDocumentMetadata({
    documentId: id,
  });
  if (metadata.isOk())
    return { kind: 'level', level: metadata.value.userAccessLevel };
  const codes = metadata.error.map((error) => error.code);
  if (codes.some((code) => MISSING_DOCUMENT_CODES.has(code)))
    return { kind: 'missing' };
  if (codes.some((code) => REFUSED_DOCUMENT_CODES.has(code)))
    return { kind: 'refused' };
  return { kind: 'unknown' };
}

type CacheGeneration = ReturnType<typeof cacheSessionGeneration.capture>;

/** Drops this device's copy of an entity the server no longer has, which no
 * delete can reach: a device that missed its trashing, or a permanent delete,
 * keeps listing it. The lists the cache does not keep current (all of them
 * without a live cache) read again, and the server leaves the entity out.
 * `generation` is the cache the caller's reads answered for; when it has been
 * replaced since, nothing is dropped. False when the cache refused to drop it
 * or the cache changed meanwhile. */
export async function forgetMissingEntity(
  entity: EntityRefInput,
  onDeletion?: OnSoupDeletion,
  generation: CacheGeneration = cacheSessionGeneration.capture()
): Promise<boolean> {
  const key = soupEntityKey(entity);
  if (!key) return true;
  if (!cacheSessionGeneration.isCurrent(generation)) return false;
  const host = getGraphqlCacheHost();
  onDeletion?.onDispatched(soupOperationTime());
  if (!host) {
    const unread = { effectsResolved: false, listsReadAgain: false };
    if (onDeletion)
      onDeletion.onAcknowledged(refreshAfterWrite(unread, undefined, true));
    else refreshAfterWrite(unread);
    return true;
  }
  // Fence reads already in flight, so a response read before the drop cannot
  // write the record back.
  recordExternalWrite(host, [key.slice(0, key.indexOf(':'))]);
  const forgotten = await catchToResult(() => host.deleteRecords([key]));
  if (forgotten.isErr() || !cacheSessionGeneration.isCurrent(generation)) {
    onDeletion?.onAcknowledged(Promise.resolve(false));
    return false;
  }
  // Dropping the record updates the lists the cache maintains; read the rest.
  refreshAfterWrite({ effectsResolved: true, listsReadAgain: false });
  onDeletion?.onAcknowledged(Promise.resolve(true));
  return true;
}

/** A restore can also update the enclosing folder. Only the target and its
 * restored subtree can supersede previous delete intents. */
function restoredEntityKeys(
  entity: EntityRefInput,
  effects: Awaited<ReturnType<typeof restoreGraphqlEntity>>['effects']
): string[] {
  const key = soupEntityKey(entity);
  if (!key) return [];
  if (entity.type !== 'PROJECT') return [key];

  const leaves = new Set<string>();
  const children = new Map<string, { key: string; projectId: string }[]>();
  for (const effect of effects) {
    if (effect.__typename !== 'SoupUpdated') continue;
    const item = effect.item;
    if (
      item.__typename === 'GraphqlSoupDocument' ||
      item.__typename === 'GraphqlSoupChat'
    ) {
      // A folder restore returns only restored documents and chats. Their
      // intermediate folder may be missing from a partial effects response.
      if (!item.deletedAt) leaves.add(soupItemKey(item));
      continue;
    }
    if (
      item.__typename !== 'GraphqlSoupProject' ||
      !item.parentId ||
      item.deletedAt
    )
      continue;
    const child = { key: soupItemKey(item), projectId: item.id };
    const siblings = children.get(item.parentId);
    if (siblings) siblings.push(child);
    else children.set(item.parentId, [child]);
  }

  const restored = new Set([key]);
  const projects = [String(entity.id)];
  for (const projectId of projects) {
    for (const child of children.get(projectId) ?? []) {
      if (restored.has(child.key)) continue;
      restored.add(child.key);
      projects.push(child.projectId);
    }
  }
  return [...restored, ...leaves];
}

export async function restoreEntity(entity: EntityRefInput) {
  const confirmRestore = prepareGraphqlSoupRestore();
  const result = await restoreGraphqlEntity(entity);
  confirmRestore(restoredEntityKeys(entity, result.effects));
  refreshAfterWrite(result);
}

export function permanentlyDeleteEntity(
  entity: EntityRefInput,
  onDeletion?: OnSoupDeletion
) {
  return deleteEntity(entity, permanentlyDeleteGraphqlEntity, onDeletion);
}

export async function duplicateEntity(
  entity: EntityRefInput,
  displayName?: string
): Promise<string> {
  const result = await duplicateGraphqlEntity({ entity, displayName });
  refreshAfterWrite(result);
  const copyId = duplicatedEntityId(
    entity,
    result.effects,
    result.effectsIncomplete
  );
  if (copyId) return copyId;
  throw new Error(
    'Duplication succeeded but returned no copy identity; do not retry automatically'
  );
}

type EntityMutationEffects = Extract<
  EntityMutationResultFieldsFragment,
  { __typename?: 'GraphqlMutationSuccess' }
>['effects'];

function duplicatedEntityId(
  entity: EntityRefInput,
  effects: EntityMutationEffects,
  effectsIncomplete: boolean | undefined
) {
  // When a folder effect failed, the first returned folder can be a descendant.
  if (entity.type === 'PROJECT' && effectsIncomplete) return;
  for (const effect of effects) {
    if (effect.__typename !== 'SoupUpdated' || effect.item.id === entity.id)
      continue;
    if (
      (entity.type === 'DOCUMENT' &&
        effect.item.__typename === 'GraphqlSoupDocument') ||
      (entity.type === 'CHAT' &&
        effect.item.__typename === 'GraphqlSoupChat') ||
      (entity.type === 'PROJECT' &&
        effect.item.__typename === 'GraphqlSoupProject')
    )
      return effect.item.id;
  }
}

export async function duplicateEntities(inputs: DuplicateEntityInput[]) {
  const session = queryAccountSession();
  const generation = cacheSessionGeneration.capture();
  const trace = Telemetry.captureContext();
  const result = await duplicateGraphqlEntities(inputs);
  let effectsResolved = result.effectsResolved;
  let copied = false;
  let missingFolder = false;
  const copies = result.results.map((outcome, index) => {
    if (outcome.__typename === 'GraphqlMutationError') return outcome;
    copied = true;
    const { entity } = inputs[index];
    // The batch UI only needs the outcome; a database has no Soup identity.
    const copyId = duplicatedEntityId(
      entity,
      outcome.effects,
      result.effectsIncomplete
    );
    if (entity.type !== 'DATABASE' && copyId === undefined)
      effectsResolved = false;
    // Older servers return just the root, the same shape as an empty folder.
    if (
      entity.type === 'PROJECT' &&
      (!result.effectsResolved ||
        copyId === undefined ||
        outcome.effects.length < 2)
    )
      missingFolder = true;
    return { ...outcome, copyId };
  });
  if (
    copied &&
    session === queryAccountSession() &&
    cacheSessionGeneration.isCurrent(generation)
  ) {
    refreshAfterWrite(
      {
        effectsResolved: effectsResolved && !missingFolder,
        listsReadAgain: result.listsReadAgain,
      },
      trace
    );
    if (!result.listsReadAgain) {
      publishFolderEffects(result.results, generation);
      if (missingFolder)
        fireAndForget(refreshActiveGraphqlFoldersQueries(trace), 'folder-copy');
    }
  }
  return { copies, listsReadAgain: result.listsReadAgain };
}

function publishFolderEffects(
  results: readonly EntityMutationResultFieldsFragment[],
  generation: string
) {
  publishGraphqlFolderEffects(
    results.flatMap((result) =>
      result.__typename === 'GraphqlMutationSuccess'
        ? result.effects.flatMap((effect) =>
            effect.__typename === 'SoupUpdated' &&
            effect.item.__typename === 'GraphqlSoupProject'
              ? [effect.item]
              : []
          )
        : []
    ),
    generation
  );
}

function shareEntityType(itemType: string) {
  return match(itemType)
    .with('document', () => 'DOCUMENT' as const)
    .with('project', () => 'PROJECT' as const)
    .with('chat', () => 'CHAT' as const)
    .with('email', () => 'EMAIL_THREAD' as const)
    .with('call', () => 'CALL' as const)
    .otherwise(() => undefined);
}

export function usesGraphqlSharePolicy(itemType: string): boolean {
  return shareEntityType(itemType) !== undefined;
}

const ACCESS_LEVELS: Record<AccessLevel, GraphqlEntityAccessLevel> = {
  view: 'VIEW',
  comment: 'COMMENT',
  edit: 'EDIT',
  owner: 'OWNER',
};
const SHARE_OPERATIONS: Record<
  'add' | 'remove' | 'replace',
  GraphqlSharePolicyOperation
> = {
  add: 'ADD',
  remove: 'REMOVE',
  replace: 'REPLACE',
};

/** Preserve omission versus explicit null: null revokes, omission leaves unchanged. */
function sharePolicy(
  request: UpdateSharePermissionRequestV2
): EntitySharePolicyInput {
  const level = (value: AccessLevel | null | undefined) =>
    value == null ? value : ACCESS_LEVELS[value];
  return {
    linkShare: request.linkShare,
    linkShareAccessLevel: level(request.linkShareAccessLevel),
    teamShareAccessLevel: level(request.teamShareAccessLevel),
    channelSharePermissions: request.channelSharePermissions?.map((entry) => ({
      channelId: entry.channelId,
      operation: SHARE_OPERATIONS[entry.operation],
      accessLevel: level(entry.accessLevel),
    })),
  };
}

export function updateEntitySharePolicy(
  itemType: string,
  id: string,
  request: UpdateSharePermissionRequestV2
) {
  return catchToResult(async () => {
    const type = shareEntityType(itemType);
    if (!type) throw new Error(`Unsupported GraphQL share policy: ${itemType}`);
    refreshAfterWrite(
      await updateGraphqlEntitySharePolicy({
        entity: { type, id },
        policy: sharePolicy(request),
      })
    );
  });
}
