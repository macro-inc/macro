import { usePendingEntityAppearance } from '@app/features/entity-appearance/queries/pending-appearance';
import { fireAndForget } from '@core/util/fireAndForget';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { OptimisticResponse } from '@graphql-cache/exchange/optimistic';
import type { CacheHost } from '@graphql-cache/host/types';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { Telemetry } from '@macro-inc/observability';
import { createQueryAuthorization } from '@queries/authorization';
import { refetchGraphqlInitiativeProperties } from '@queries/properties/graphql/entity';
import { registerInitiativeListReader } from '@queries/soup/graphql/initiative-list-revalidation';
import {
  InitiativeDocument,
  InitiativeIdentityDocument,
  type InitiativeIdentityQuery,
  type InitiativeQuery,
  type InitiativeQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import {
  mapInitiativeDetail,
  mapInitiativeIdentity,
} from '@service-storage/initiative';
import {
  type Client,
  createRequest,
  type DocumentInput,
  getOperationName,
  type OperationResult,
  type RequestPolicy,
  stringifyDocument,
} from '@urql/core';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';
import type { ProjectIdentity } from '../core/project';
import { toProjectDetail } from './project-model';
import { projectProperties } from './project-properties';
import {
  registerProjectRevalidation,
  withoutLiveCache,
} from './project-revalidation';

type InitiativeDetail = ReturnType<typeof mapInitiativeDetail>;

export const projectDetailData = (project: InitiativeDetail) => ({
  project: toProjectDetail(project),
  properties: projectProperties(project.properties),
});

/** Seeds the detail and identity reads from a create response, so neither needs a request. */
export async function seedProjectDetail(
  userId: string | undefined,
  project: InitiativeDetail,
  generation: string,
  host?: Pick<CacheHost, 'writeQuery' | 'disabled'>
) {
  if (!host || host.disabled || !userId) return;
  // The create response already normalized the complete record. Establish its
  // query edges without copying a second snapshot over those live fields.
  const data = {
    user: {
      id: userId,
      visibleInitiative: {
        __typename: 'GraphqlSoupInitiative',
        id: project.id,
      },
    },
  } satisfies OptimisticResponse<InitiativeQuery> &
    OptimisticResponse<InitiativeIdentityQuery>;
  try {
    await Promise.all(
      [
        { document: InitiativeDocument, operationName: 'Initiative' },
        {
          document: InitiativeIdentityDocument,
          operationName: 'InitiativeIdentity',
        },
      ].map(({ document, operationName }) =>
        host.writeQuery({
          generation,
          query: stringifyDocument(document),
          operationName,
          variables: { initiativeId: project.id },
          data,
        })
      )
    );
  } catch (error) {
    console.warn(
      'Created project could not be seeded in the local cache',
      error
    );
  }
}

type ProjectOf<QueryData extends { user: { visibleInitiative: unknown } }> =
  NonNullable<QueryData['user']['visibleInitiative']>;

/** A successful answer from the server rather than the cache, as the access latch reads it. */
function isServerAnswer(
  result: Pick<OperationResult, 'extensions'> & { error?: unknown }
) {
  const source = normalizedCacheResultMetadata(result)?.source;
  return !result.error && (!source || source === 'live-network');
}

function createAuthorizedProjectQuery<
  QueryData extends { user: { id: string; visibleInitiative: unknown } },
  Result,
>(
  document: DocumentInput<QueryData, InitiativeQueryVariables>,
  select: (project: ProjectOf<QueryData>, failedRead: boolean) => Result,
  client: () => Client,
  userId: Accessor<string | undefined>,
  projectId: Accessor<string>,
  enabled: Accessor<boolean>,
  options: {
    requestPolicy?: RequestPolicy;
    /** Whether activity about this project reads it again now. */
    revalidates?: () => boolean;
  } = {}
) {
  const { requestPolicy = 'cache-and-network', revalidates = () => true } =
    options;
  const operationName = getOperationName(
    createRequest(document, { initiativeId: '' }).query
  );
  const currentClient = createMemo(client);
  const currentViewer = createMemo(userId);
  const currentProject = createMemo(projectId);
  const readEnabled = createMemo(enabled);
  const scope = createMemo(() => ({
    client: currentClient(),
    viewerId: currentViewer(),
    projectId: currentProject(),
    active: readEnabled() && Boolean(currentViewer() && currentProject()),
  }));
  const active = () => scope().active;
  const authorization = createMemo(() => {
    const current = scope();
    const key = JSON.stringify([
      operationName,
      current.viewerId,
      current.projectId,
    ]);
    return createQueryAuthorization(() => key, current.client);
  });
  // The scope whose missing project the server has confirmed, or failed to
  // answer, during this read.
  const [confirmedScope, setConfirmedScope] =
    createSignal<ReturnType<typeof scope>>();
  const query = createLiveQuery(
    document,
    () => (active() ? { initiativeId: scope().projectId } : undefined),
    () => {
      const current = scope();
      const auth = authorization();
      return {
        client: current.client,
        requestPolicy: untrack(() =>
          auth.error() ? 'network-only' : requestPolicy
        ),
        context: auth.requestContext(),
        keepPreviousData: false,
        onResult: (result) => {
          if (result.data && result.data.user.id !== current.viewerId) return;
          if (result.error || isServerAnswer(result))
            setConfirmedScope(() => current);
          auth.onResult(result);
        },
        select: (data) => ({ viewerId: data.user.id, value: data }),
      };
    }
  );
  const refetch: typeof query.refetch = (options = {}) =>
    query.refetch({
      ...options,
      context: { ...options.context, ...authorization().requestContext() },
    });
  registerProjectRevalidation(
    client,
    () => active() && revalidates(),
    () => [scope().projectId],
    () => refetch({ requestPolicy: 'cache-and-network' })
  );
  let recoveredScope: ReturnType<typeof scope> | undefined;
  createEffect(() => {
    const current = scope();
    const result = query.data;
    if (
      !current.active ||
      !result ||
      result.viewerId === current.viewerId ||
      recoveredScope === current
    )
      return;
    recoveredScope = current;
    fireAndForget(
      refetch({ requestPolicy: 'network-only' }),
      'project-identity.viewer-recovery'
    );
  });
  // A project the viewer cannot load (deleted, or never shared with them)
  // reads as null. The cache keeps that null, and a stored null outranks the
  // project's record when the record arrives later, as it does when the
  // project is shared with the viewer again. So a cached null is shown only
  // after the server has said it during this read, or after asking it failed;
  // a request that was cancelled confirms nothing.
  const unconfirmedMissing = createMemo(() => {
    const result = query.data;
    return (
      active() &&
      !authorization().error() &&
      result !== undefined &&
      result.viewerId === userId() &&
      result.value.user.visibleInitiative === null &&
      !isServerAnswer(query) &&
      confirmedScope() !== scope()
    );
  });
  let confirmingScope: ReturnType<typeof scope> | undefined;
  createEffect(() => {
    const current = scope();
    if (
      !unconfirmedMissing() ||
      query.isFetching ||
      confirmingScope === current
    )
      return;
    confirmingScope = current;
    fireAndForget(
      refetch({ requestPolicy: 'network-only' }),
      'project-identity.missing-confirmation'
    );
  });
  // A project shared with the viewer after their read said it was missing
  // arrives as a Soup patch, but the cached null outranks its record: read
  // the project again from the server. So does one shared while the read is
  // still out, which can answer from before the share.
  onCleanup(
    registerInitiativeListReader(async (patches) => {
      const current = untrack(scope);
      const result = untrack(() => query.data);
      if (
        !current.active ||
        !patches.updated.has(current.projectId) ||
        result?.value.user.visibleInitiative
      )
        return;
      await refetch({ requestPolicy: 'network-only' });
    })
  );
  // An errored field is omitted rather than nulled, so a failed read can also
  // lack `visibleInitiative` despite the generated type.
  const data = createMemo(() => {
    const result = query.data;
    const project = result?.value.user.visibleInitiative;
    if (
      !active() ||
      authorization().error() ||
      result?.viewerId !== userId() ||
      !project
    )
      return undefined;
    return select(project, Boolean(query.error));
  });
  return {
    get data() {
      return data();
    },
    get error() {
      return active() ? (authorization().error() ?? query.error) : null;
    },
    get isSuccess() {
      return (
        active() &&
        !authorization().error() &&
        query.isSuccess &&
        query.data?.viewerId === userId() &&
        !unconfirmedMissing()
      );
    },
    get isPending() {
      return (
        !active() ||
        query.isPending ||
        (query.isFetching && query.data?.viewerId !== scope().viewerId) ||
        unconfirmedMissing()
      );
    },
    get isError() {
      return active() && Boolean(authorization().error() || query.isError);
    },
    refetch,
  };
}

/** Rereads a project's tags after an activity push, as its own trace phase. */
function refreshProjectTags(projectId: string) {
  return Telemetry.span('project.tags.refresh', async (span) => {
    span.setAttr('project.id', projectId);
    const error = await refetchGraphqlInitiativeProperties(projectId);
    if (error) span.error(error);
  });
}

/** The project view's read: counts, task ids, members, sharing, and properties. */
export function createProjectDetailQuery(
  client: () => Client,
  userId: Accessor<string | undefined>,
  projectId: Accessor<string>,
  enabled: Accessor<boolean> = () => true
) {
  const pendingAppearance = usePendingEntityAppearance();
  // The project's tags are read with its other entity properties, not with
  // this record, so another member's tag edit refreshes them separately.
  registerProjectRevalidation(
    client,
    () => enabled() && Boolean(userId() && projectId()),
    () => [projectId()],
    () => refreshProjectTags(projectId())
  );
  return createAuthorizedProjectQuery(
    InitiativeDocument,
    (project, failedRead) => {
      const result = projectDetailData(mapInitiativeDetail(project));
      const appearance = pendingAppearance(
        'initiative',
        result.project.id,
        failedRead
      );
      return appearance
        ? { ...result, project: { ...result.project, appearance } }
        : result;
    },
    client,
    userId,
    projectId,
    enabled
  );
}

/**
 * Chips, previews, and labels read only identity and viewer access. Soup
 * patches update every identity field in the normalized cache, so activity
 * reads it again only while there is no cache to patch, and then only for
 * this project.
 */
export function createProjectIdentityQuery(
  client: () => Client,
  userId: Accessor<string | undefined>,
  projectId: Accessor<string>,
  enabled: Accessor<boolean> = () => true
) {
  const pendingAppearance = usePendingEntityAppearance();
  return createAuthorizedProjectQuery(
    InitiativeIdentityDocument,
    (identity, failedRead): ProjectIdentity => {
      const project = mapInitiativeIdentity(identity);
      return {
        id: project.id,
        name: project.name,
        ownerId: project.ownerId,
        appearance:
          pendingAppearance('initiative', project.id, failedRead) ??
          project.appearance,
        access: project.userAccessLevel,
      };
    },
    client,
    userId,
    projectId,
    enabled,
    { requestPolicy: 'cache-first', revalidates: withoutLiveCache }
  );
}

/**
 * Whether the viewer can open the project: its identity read, answered from
 * the cache when a label already read it. A hidden or missing project reads
 * as null, so nothing opens for it.
 */
export async function projectIsVisible(projectId: string): Promise<boolean> {
  const result = await getGraphqlSoupClient()
    .query(
      InitiativeIdentityDocument,
      { initiativeId: projectId },
      { requestPolicy: 'cache-first' }
    )
    .toPromise();
  return Boolean(result.data?.user.visibleInitiative);
}

/** Authorizes native project previews without exposing backing document identity. */
export function useProjectIdentityQuery(
  id: Accessor<string>,
  userId: Accessor<string | undefined>
) {
  return createProjectIdentityQuery(getGraphqlSoupClient, userId, id);
}
