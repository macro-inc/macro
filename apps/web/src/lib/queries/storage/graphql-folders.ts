import {
  type EntityAppearance,
  readEntityAppearance,
} from '@app/features/entity-appearance/core/appearance';
import { createUrqlQuery, type UrqlQueryResult } from '@app/lib/urql-solid';
import {
  firstRequestIn,
  TRACE_PARENT_CONTEXT_KEY,
} from '@app/lib/urql-solid/trace-parent-exchange';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { TraceContext } from '@macro-inc/observability';
import { queryAccountSession } from '@queries/auth/account-scope';
import {
  DRIVE_FOLDERS_READ_REVISION,
  nextDriveFoldersRevision,
} from '@service-storage/drive-folders-network';
import {
  DriveFoldersDocument,
  type DriveFoldersQuery,
  type DriveFoldersQueryVariables,
  type SoupItemFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { createSignal, onCleanup } from 'solid-js';

/** Folder row returned by the GraphQL `user.folders` query. */
export type GraphqlDriveFolder = {
  id: string;
  name: string;
  parentId: string | null;
  userId: string;
  initiativeId?: string | null;
  appearance?: EntityAppearance | null;
  createdAt: string;
  updatedAt: string;
};

type GraphqlFoldersQuery = UrqlQueryResult<
  GraphqlDriveFolder[],
  DriveFoldersQueryVariables,
  DriveFoldersQuery
>;
type FolderEffect = Extract<
  SoupItemFieldsFragment,
  { __typename: 'GraphqlSoupProject' }
>;
type PublishedFolder = GraphqlDriveFolder & {
  updatedAtMs: number;
  revision: number;
};
const activeFolderQueries = new Set<GraphqlFoldersQuery>();
// Share pending catalog rows across Drive views in this client, including
// views mounted offline. The normalized catalog remains server-owned.
const [published, setPublished] = createSignal<{
  session: number;
  generation: string;
  folders: ReadonlyMap<string, PublishedFolder>;
}>();
cacheSessionGeneration.onChanged(() => setPublished(undefined));

function currentPublication() {
  const state = published();
  return state?.session === queryAccountSession() &&
    cacheSessionGeneration.isCurrent(state.generation)
    ? state
    : undefined;
}

function acknowledgesFolder(
  server: DriveFoldersQuery['user']['folders'][number],
  row: PublishedFolder
) {
  const time = Date.parse(server.updatedAt);
  return (
    time > row.updatedAtMs ||
    (time === row.updatedAtMs &&
      (server.parentId ?? null) === row.parentId &&
      server.name === row.name)
  );
}

/** Apply committed project effects to the shared Drive catalog view. */
export function publishGraphqlFolderEffects(
  effects: readonly FolderEffect[],
  generation: string
) {
  if (!effects.length || !cacheSessionGeneration.isCurrent(generation)) return;
  const folders = new Map(currentPublication()?.folders);
  const revision = nextDriveFoldersRevision();
  for (const folder of effects) {
    const updatedAtMs = Date.parse(folder.updatedAt);
    const previous = folders.get(folder.id);
    if (previous && previous.updatedAtMs > updatedAtMs) continue;
    folders.set(folder.id, {
      id: folder.id,
      name: folder.projectName,
      parentId: folder.parentId ?? null,
      userId: folder.ownerId,
      initiativeId: folder.initiativeId ?? null,
      appearance: readEntityAppearance(folder.appearance),
      createdAt: folder.createdAt,
      updatedAt: folder.updatedAt,
      updatedAtMs,
      revision,
    });
  }
  setPublished({ session: queryAccountSession(), generation, folders });
}

function selectFolders(data: DriveFoldersQuery): GraphqlDriveFolder[] {
  const rows = new Map<string, GraphqlDriveFolder>();
  const pending = new Map(currentPublication()?.folders);
  for (const folder of data.user.folders) {
    const local = pending.get(folder.id);
    if (local && !acknowledgesFolder(folder, local)) continue;
    pending.delete(folder.id);
    if (folder.deletedAt) continue;
    rows.set(folder.id, {
      id: folder.id,
      name: folder.name,
      parentId: folder.parentId ?? null,
      userId: folder.ownerId,
      initiativeId: folder.initiativeId ?? null,
      appearance: readEntityAppearance(folder.appearance),
      createdAt: folder.createdAt,
      updatedAt: folder.updatedAt,
    });
  }
  for (const [id, row] of pending) rows.set(id, row);
  return [...rows.values()];
}

/** Live urql-solid folders query for the Drive sidebar. */
export function createGraphqlFoldersQuery(): GraphqlFoldersQuery {
  const query = createUrqlQuery<
    DriveFoldersQuery,
    DriveFoldersQueryVariables,
    GraphqlDriveFolder[]
  >(() => ({
    query: DriveFoldersDocument,
    client: getGraphqlSoupClient(),
    variables: {},
    requestPolicy: 'cache-and-network',
    keepPreviousData: false,
    select: selectFolders,
    onResult: ({ data, error, stale, operation }) => {
      const state = currentPublication();
      if (!data || error || stale || !state?.folders.size) return;
      const revision = operation.context[DRIVE_FOLDERS_READ_REVISION];
      const remaining = new Map(state.folders);
      if (typeof revision === 'number') {
        // A full read started after a patch is authoritative for removals
        // too: the catalog omits inaccessible and deleted rows.
        for (const [id, row] of remaining)
          if (revision > row.revision) remaining.delete(id);
      }
      for (const folder of data.user.folders) {
        const row = remaining.get(folder.id);
        if (row && acknowledgesFolder(folder, row)) remaining.delete(folder.id);
      }
      if (remaining.size !== state.folders.size)
        setPublished({ ...state, folders: remaining });
    },
  }));

  activeFolderQueries.add(query);
  onCleanup(() => activeFolderQueries.delete(query));
  return query;
}

/** Refetch every mounted GraphQL folders query (e.g. after local create). */
export async function refreshActiveGraphqlFoldersQueries(
  trace?: TraceContext
): Promise<void> {
  await Promise.all(
    [...activeFolderQueries].map((query) =>
      query.refetch({
        requestPolicy: trace ? 'network-only' : 'cache-and-network',
        ...(trace
          ? { context: { [TRACE_PARENT_CONTEXT_KEY]: firstRequestIn(trace) } }
          : {}),
      })
    )
  );
}
