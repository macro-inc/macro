import { readEntityAppearance } from '@app/features/entity-appearance/core/appearance';
import { catchToResult, ThrownResultError } from '@core/util/result';
import { optimisticMutationDispositionOf } from '@graphql-cache/exchange/optimistic';
import type {
  AnyVariables,
  Client,
  DocumentInput,
  OperationResult,
} from '@urql/core';
import { mapGraphqlProperties } from '../../queries/soup/graphql/record-fields';
import {
  CreateInitiativeDocument,
  type CreateInitiativeInput,
  DeleteInitiativeDocument,
  EnsureInitiativeDescriptionSurfaceDocument,
  EnsureInitiativeFolderDocument,
  type GraphqlEntityAccessLevel,
  type InitiativeDetailFieldsFragment,
  InitiativeDocument,
  type InitiativeIdentityFieldsFragment,
  type InitiativeLinkShare,
  UpdateInitiativeDocument,
  type UpdateInitiativeInput,
} from './graphql/generated/graphql';
import {
  getGraphqlSoupClient,
  getGraphqlSoupNetworkClient,
} from './graphql-soup';

type InitiativeAccess = Lowercase<GraphqlEntityAccessLevel>;
export type InitiativeSharingPatch = {
  linkShare?: InitiativeLinkShare | null;
  linkShareAccessLevel?: InitiativeAccess | null;
  teamShareAccessLevel?: InitiativeAccess | null;
  channelSharePermissions?:
    | {
        channelId: string;
        operation: 'add' | 'remove' | 'replace';
        accessLevel?: InitiativeAccess | null;
      }[]
    | null;
};
export type InitiativeUpdate = Omit<
  UpdateInitiativeInput,
  'sharePermission'
> & {
  sharePermission?: InitiativeSharingPatch | null;
};

const ACCESS_FROM_GRAPHQL = {
  VIEW: 'view',
  COMMENT: 'comment',
  EDIT: 'edit',
  OWNER: 'owner',
} as const;
const ACCESS_TO_GRAPHQL = {
  view: 'VIEW',
  comment: 'COMMENT',
  edit: 'EDIT',
  owner: 'OWNER',
} as const;
const OPERATION_TO_GRAPHQL = {
  add: 'ADD',
  remove: 'REMOVE',
  replace: 'REPLACE',
} as const;

export function mapInitiativeIdentity(
  project: InitiativeIdentityFieldsFragment
) {
  const permission = project.viewerPermission;
  return {
    id: project.id,
    name: project.displayName ?? 'Untitled project',
    appearance: readEntityAppearance(project.appearance),
    ownerId: project.metadata.ownerId ?? '',
    userAccessLevel:
      permission?.__typename === 'GraphqlAccessLevelPermission'
        ? ACCESS_FROM_GRAPHQL[permission.accessLevel]
        : ('view' as const),
  };
}

export function mapInitiativeDetail(project: InitiativeDetailFieldsFragment) {
  const sharing = project.sharePermission;
  return {
    ...mapInitiativeIdentity(project),
    folderId: project.folderId ?? null,
    parentFolderId: project.parentFolderId ?? null,
    updatedAt: project.metadata.updatedAt ?? '',
    taskCount: project.taskCount,
    completedTaskCount: project.completedTaskCount,
    properties: mapGraphqlProperties(project.properties),
    memberIds: project.memberIds,
    taskIds: project.taskIds,
    createdAt: project.metadata.createdAt ?? '',
    sharePermission: {
      id: sharing.id,
      owner: sharing.owner,
      linkShare: sharing.linkShare,
      linkShareAccessLevel: sharing.linkShareAccessLevel
        ? ACCESS_FROM_GRAPHQL[sharing.linkShareAccessLevel]
        : null,
      teamShareAccessLevel: sharing.teamShareAccessLevel
        ? ACCESS_FROM_GRAPHQL[sharing.teamShareAccessLevel]
        : null,
      channelSharePermissions: sharing.channelSharePermissions?.map(
        (grant) => ({
          channel_id: grant.channelId,
          access_level: ACCESS_FROM_GRAPHQL[grant.accessLevel],
        })
      ),
    },
  };
}

export function initiativeUpdateInput(
  input: InitiativeUpdate
): UpdateInitiativeInput {
  const sharing = input.sharePermission;
  return {
    name: input.name,
    memberIds: input.memberIds,
    ...('parentFolderId' in input
      ? { parentFolderId: input.parentFolderId }
      : {}),
    sharePermission: sharing
      ? {
          linkShare: sharing.linkShare,
          linkShareAccessLevel: sharing.linkShareAccessLevel
            ? ACCESS_TO_GRAPHQL[sharing.linkShareAccessLevel]
            : sharing.linkShareAccessLevel,
          teamShareAccessLevel: sharing.teamShareAccessLevel
            ? ACCESS_TO_GRAPHQL[sharing.teamShareAccessLevel]
            : sharing.teamShareAccessLevel,
          channelSharePermissions: sharing.channelSharePermissions?.map(
            (grant) => ({
              channelId: grant.channelId,
              operation: OPERATION_TO_GRAPHQL[grant.operation],
              accessLevel: grant.accessLevel
                ? ACCESS_TO_GRAPHQL[grant.accessLevel]
                : grant.accessLevel,
            })
          ),
        }
      : sharing,
  };
}

function operationData<Data, Variables extends AnyVariables>(
  result: OperationResult<Data, Variables>
): Data {
  if (result.error) {
    if (result.error.graphQLErrors.length) {
      throw new ThrownResultError(
        result.error.graphQLErrors.map((error) => ({
          code:
            typeof error.extensions.code === 'string'
              ? error.extensions.code
              : 'UNKNOWN',
          message: error.message,
        }))
      );
    }
    throw result.error;
  }
  if (!result.data) throw new Error('Initiative request returned no data');
  return result.data;
}

/**
 * Project operations use the authenticated, normalized GraphQL client. `network`
 * is the fetch-only transport, for a write that changes nothing the cache holds.
 */
export function createInitiativeClient(
  client: () => Client,
  network: () => Client
) {
  async function query<Data, Variables extends AnyVariables>(
    document: DocumentInput<Data, Variables>,
    variables: Variables,
    signal?: AbortSignal
  ) {
    signal?.throwIfAborted();
    const result = await client()
      .query(document, variables, {
        requestPolicy: 'network-only',
        ...(signal ? { fetchOptions: { signal } } : {}),
      })
      .toPromise();
    signal?.throwIfAborted();
    return operationData(result);
  }
  async function mutation<Data, Variables extends AnyVariables>(
    document: DocumentInput<Data, Variables>,
    variables: Variables,
    transport = client
  ) {
    return operationData(
      await transport().mutation(document, variables).toPromise()
    );
  }
  return {
    get: (id: string, signal?: AbortSignal) =>
      catchToResult(async () => {
        const project = (
          await query(InitiativeDocument, { initiativeId: id }, signal)
        ).user.visibleInitiative;
        if (!project)
          throw new ThrownResultError([
            { code: 'NOT_FOUND', message: 'initiative not found' },
          ]);
        return mapInitiativeDetail(project);
      }),
    create: (input: CreateInitiativeInput) =>
      catchToResult(async () =>
        mapInitiativeDetail(
          (await mutation(CreateInitiativeDocument, { input })).createInitiative
        )
      ),
    update: (id: string, input: InitiativeUpdate) =>
      catchToResult(async () => {
        const result = await client()
          .mutation(UpdateInitiativeDocument, {
            initiativeId: id,
            input: initiativeUpdateInput(input),
          })
          .toPromise();
        const disposition = optimisticMutationDispositionOf(result);
        if (disposition?.kind === 'queued' || disposition?.kind === 'committed')
          return;
        if (disposition?.kind === 'permanently-failed')
          operationData({ ...result, error: disposition.error });
        // Detail consumers subscribe to the normalized record. A queued partial
        // response is an acknowledgement, never a complete project snapshot.
        operationData(result);
      }),
    /**
     * Ensure the description surface, which has the project's id, before
     * connecting. It changes no cached record, so it skips the normalized
     * cache: a mutation there makes every read in flight stale, and opening
     * a project would send its project read again.
     */
    ensureDescriptionSurface: (id: string) =>
      catchToResult(
        async () =>
          (
            await mutation(
              EnsureInitiativeDescriptionSurfaceDocument,
              { initiativeId: id },
              network
            )
          ).ensureInitiativeDescriptionSurface
      ),
    ensureFolder: (id: string) =>
      catchToResult(
        async () =>
          (
            await mutation(
              EnsureInitiativeFolderDocument,
              { initiativeId: id },
              network
            )
          ).ensureInitiativeFolder
      ),
    delete: (id: string) =>
      catchToResult(
        async () =>
          (await mutation(DeleteInitiativeDocument, { initiativeId: id }))
            .deleteInitiative
      ),
  };
}

export const initiativeClient = createInitiativeClient(
  getGraphqlSoupClient,
  () => getGraphqlSoupNetworkClient()
);
