import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { accessRequestsClient } from '@service-storage/access-requests';
import type { AccessRequest } from '@service-storage/generated/schemas/accessRequest';
import type { ShareEntity } from '@service-storage/generated/schemas/shareEntity';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { useQueries, useQuery } from '@tanstack/solid-query';
import { ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { revalidateActivityQueries } from '../activity/push-registry';
import { readAgentSessionAgain } from '../agent-session/session';
import { queryAccountSession } from '../auth/account-scope';
import { callKeys } from '../call/keys';
import { queryClient } from '../client';
import { invalidateExternalChat } from '../external-chats';
import { harnessKeys } from '../harnesses/keys';
import { refreshActiveGraphqlPreviewQueries } from '../preview/active-queries';
import { refreshActiveGraphqlSoupQueries } from '../soup/graphql/active-queries';
import { refreshInitiativeReaders } from '../soup/graphql/initiative-list-revalidation';
import { soupKeys } from '../soup/keys';
import { invalidateAllSoup } from '../soup/normalized-cache';
import { databasesKeys, entityKeys } from '../storage/keys';
import { accessRequestKeys } from './keys';

type AccessRequestState = Awaited<ReturnType<typeof fetchAccessRequestState>>;

export function fetchAccessRequestState(entity: ShareEntity, offset = 0) {
  return throwOnErr(() => accessRequestsClient.state(entity, offset));
}
/**
 * When an observer reads the state again: `mount` on every mount, since a
 * cached state can predate an access change; `caller` only when the caller
 * asks, for one that knows whether the cached state is current.
 */
export type AccessRequestStateRead = 'mount' | 'caller';

const ACCESS_REQUEST_STATE_READS: Record<
  AccessRequestStateRead,
  { staleTime: number; refetchOnMount: boolean | 'always' }
> = {
  mount: { staleTime: 0, refetchOnMount: 'always' },
  caller: { staleTime: Infinity, refetchOnMount: false },
};

function accessRequestStateOptions(
  target: ShareEntity | undefined,
  enabled: boolean,
  offset: number,
  read: AccessRequestStateRead
) {
  return {
    queryKey: accessRequestKeys
      .entity(target?.entityType ?? '', target?.entityId ?? '')
      ._ctx.state(offset).queryKey,
    queryFn: () => {
      if (!target) throw new Error('No item selected');
      return fetchAccessRequestState(target, offset);
    },
    enabled: !!target && enabled,
    ...ACCESS_REQUEST_STATE_READS[read],
    refetchOnWindowFocus: 'always' as const,
    // The access_requests_changed push keeps it current; nothing polls it.
    refetchOnReconnect: 'always' as const,
    throwOnError: false,
  };
}
const requestStateKey = (entity: ShareEntity) =>
  accessRequestKeys.entity(entity.entityType, entity.entityId).queryKey;

/**
 * A read of the state already running may have started before the change,
 * and an invalidation joins a first read rather than replacing it, so it is
 * cancelled first.
 */
function cancelRequestStateReads(entity: ShareEntity) {
  return queryClient.cancelQueries({ queryKey: requestStateKey(entity) });
}

/** Reads `entity`'s access-request state again. */
export async function invalidateAccessRequests(entity: ShareEntity) {
  await cancelRequestStateReads(entity);
  return queryClient.invalidateQueries({ queryKey: requestStateKey(entity) });
}

/** Publish an acknowledged submit before reconciling it with the server. */
export async function acknowledgeAccessRequest(
  entity: ShareEntity,
  request: AccessRequest,
  session: number
) {
  if (session !== queryAccountSession()) return;
  await cancelRequestStateReads(entity);
  if (session !== queryAccountSession()) return;
  const key = accessRequestStateOptions(entity, true, 0, 'mount').queryKey;
  queryClient.setQueryData<AccessRequestState>(key, (state) => {
    if (
      !state ||
      state.accessLevel != null ||
      state.canReview ||
      (state.mine && state.mine.revision >= request.revision)
    )
      return state;
    return { ...state, mine: request };
  });
  fireAndForget(
    queryClient.invalidateQueries({ queryKey: requestStateKey(entity) }),
    'access-requests'
  );
}
/**
 * Someone asked for, withdrew or was refused access to `entity`
 * (`access_requests_changed`, or the viewer's own request): only the entity's
 * access-request state changed. External chats and runtimes show their
 * requests in their own queries.
 */
export function refreshAccessRequests(entity: ShareEntity) {
  fireAndForget(invalidateAccessRequests(entity), 'access-requests');
  refreshRequestListings(entity);
}

/** External chats and runtimes list their requests in their own queries. */
function refreshRequestListings(entity: ShareEntity) {
  if (entity.entityType === 'external_chat') {
    invalidateExternalChat(entity.entityId);
    return;
  }
  // A runtime appears in no list but the runtime queries.
  if (entity.entityType === 'harness') {
    queryClient.invalidateQueries({ queryKey: harnessKeys.list.queryKey });
    queryClient.invalidateQueries({ queryKey: harnessKeys.directory.queryKey });
  }
}

/**
 * Access to `entity` was granted or changed (the viewer's own grant, or a
 * request the viewer approved). External chats and runtimes show access only
 * in the queries `refreshAccessRequests` reads.
 */
export function refreshGrantedAccess(entity: ShareEntity) {
  refreshAccessRequests(entity);
  if (entity.entityType === 'external_chat' || entity.entityType === 'harness')
    return;
  refreshAccessDependentReads(entity);
}

/**
 * The viewer's own access to `entity` changed. A grant or revocation made
 * through access requests publishes no Soup patch, and a Drive folder changes
 * access to everything under it, so every mounted list, search, the entity's
 * preview and its activity read again. This runs only when the viewer's own
 * access moved, never for a reviewer.
 */
function refreshAccessDependentReads(entity: ShareEntity) {
  invalidateAllSoup();
  queryClient.invalidateQueries({ queryKey: soupKeys.search._def });
  fireAndForget(refreshActiveGraphqlSoupQueries(), 'access-requests');
  const includesDescendants = entity.entityType === 'project';
  fireAndForget(
    refreshActiveGraphqlPreviewQueries(
      includesDescendants ? undefined : entity.entityId
    ),
    'access-requests'
  );
  fireAndForget(
    revalidateActivityQueries(
      getGraphqlSoupClient(),
      includesDescendants ? null : new Set([entity.entityId])
    ),
    'access-requests'
  );
  if (entity.entityType === 'database') {
    queryClient.invalidateQueries({
      queryKey: databasesKeys.detail(entity.entityId).queryKey,
    });
    queryClient.invalidateQueries({
      queryKey: databasesKeys.list.queryKey,
    });
  }
  if (entity.entityType === 'call')
    queryClient.invalidateQueries({ queryKey: callKeys._def });
  if (entity.entityType === 'initiative')
    // A chip that showed the project as missing reads it again.
    fireAndForget(
      refreshInitiativeReaders({
        updated: new Set([entity.entityId]),
        deleted: false,
        taskProjects: new Set(),
      }),
      'access-requests'
    );
  if (entity.entityType === 'agent_session')
    fireAndForget(
      readAgentSessionAgain(queryClient, entity.entityId),
      'access-requests'
    );
  if (entity.entityType === 'project') {
    // A folder grant changes effective access on its descendants too.
    queryClient.invalidateQueries({ queryKey: accessRequestKeys._def });
    queryClient.invalidateQueries({ queryKey: entityKeys._def });
  }
  if (entity.entityType === 'document') {
    queryClient.invalidateQueries({
      queryKey: entityKeys.documentMetadata(entity.entityId).queryKey,
    });
    queryClient.invalidateQueries({
      queryKey: entityKeys.documentAccessLevel(entity.entityId).queryKey,
    });
  }
}

/** The viewer's request state for `entity` read again; undefined if the read fails. */
async function readRequestStateAgain(
  entity: ShareEntity
): Promise<AccessRequestState | undefined> {
  const read = await ResultAsync.fromPromise(
    queryClient.fetchQuery(accessRequestStateOptions(entity, true, 0, 'mount')),
    () => undefined
  );
  return read.isOk() ? read.value : undefined;
}

/**
 * `access_requests_changed` reaches the entity's reviewers and the person a
 * change is about, without saying what changed. The request state reads again
 * for everyone; the reads that depend on access read again only when the
 * viewer's own access changed: never for a reviewer, and for anyone else when
 * the state's effective level moved, or when there was none to compare or the
 * read failed. Access request notifications refresh nothing: this push comes
 * with each of them.
 */
export async function refreshAfterAccessRequestsChanged(entity: ShareEntity) {
  const queryKey = accessRequestStateOptions(entity, true, 0, 'mount').queryKey;
  const before = queryClient.getQueryData<AccessRequestState>(queryKey);
  await cancelRequestStateReads(entity);
  // Mounted states start their read now, which the comparison below joins.
  queryClient.invalidateQueries({ queryKey: requestStateKey(entity) });
  refreshRequestListings(entity);
  if (entity.entityType === 'external_chat' || entity.entityType === 'harness')
    return;
  // A request, withdrawal or answer about someone else leaves a reviewer's
  // own access as it was.
  if (before?.canReview) return;
  // Joins the read the invalidation started for a mounted state; none read
  // from before the push survives the cancel.
  const after = await readRequestStateAgain(entity);
  if (after?.canReview) return;
  if (before && after && before.accessLevel === after.accessLevel) return;
  refreshAccessDependentReads(entity);
}

export function useAccessRequestState(
  entity: Accessor<ShareEntity | undefined>,
  enabled: Accessor<boolean> = () => true,
  offset: Accessor<number> = () => 0,
  read: AccessRequestStateRead = 'mount'
) {
  return useQuery(() =>
    accessRequestStateOptions(entity(), enabled(), offset(), read)
  );
}
/**
 * The first page of each entity's access-request state, sharing the cache
 * the entity's own Share menu and rows read.
 */
export function useAccessRequestStates(
  entities: Accessor<ShareEntity[]>,
  enabled: Accessor<boolean> = () => true
) {
  return useQueries(() => ({
    queries: entities().map((entity) =>
      accessRequestStateOptions(entity, enabled(), 0, 'mount')
    ),
  }));
}
export { accessRequestsClient };
