import { createUrqlQuery, type UrqlQueryResult } from '@app/lib/urql-solid';
import { queryAccountSession } from '@queries/auth/account-scope';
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
  createdAt: string;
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
type PublishedFolder = GraphqlDriveFolder & { updatedAt: number };
const activeFolderQueries = new Map<
  GraphqlFoldersQuery,
  (folders: PublishedFolder[], session: number) => void
>();

function acknowledgesFolder(
  server: DriveFoldersQuery['user']['folders'][number],
  row: PublishedFolder
) {
  const time = Date.parse(server.updatedAt);
  return (
    time > row.updatedAt ||
    (time === row.updatedAt &&
      (server.parentId ?? null) === row.parentId &&
      server.name === row.name)
  );
}

/** Apply committed Soup project rows to the mounted Drive catalogs. */
export function publishGraphqlFolderEffects(folders: readonly FolderEffect[]) {
  if (folders.length === 0) return;
  const session = queryAccountSession();
  const updates = folders.map((folder) => ({
    id: folder.id,
    name: folder.projectName,
    parentId: folder.parentId ?? null,
    userId: folder.ownerId,
    createdAt: folder.createdAt,
    updatedAt: Date.parse(folder.updatedAt),
  }));
  for (const publish of activeFolderQueries.values()) publish(updates, session);
}

function selectFolders(data: DriveFoldersQuery): GraphqlDriveFolder[] {
  return data.user.folders
    .filter((folder) => !folder.deletedAt)
    .map((folder) => ({
      id: folder.id,
      name: folder.name,
      parentId: folder.parentId ?? null,
      userId: folder.ownerId,
      createdAt: folder.createdAt,
    }));
}

/** Live urql-solid folders query for the Drive sidebar. */
export function createGraphqlFoldersQuery(): GraphqlFoldersQuery {
  const [published, setPublished] = createSignal<{
    session: number;
    folders: ReadonlyMap<string, PublishedFolder>;
  }>();
  const currentUpdates = () => {
    const local = published();
    return local?.session === queryAccountSession() ? local.folders : undefined;
  };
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
    select: (data) => {
      const local = currentUpdates();
      if (!local?.size) return selectFolders(data);
      const rows = new Map(selectFolders(data).map((row) => [row.id, row]));
      const acknowledged = new Set(
        data.user.folders.flatMap((server) => {
          const update = local.get(server.id);
          return update && acknowledgesFolder(server, update)
            ? [server.id]
            : [];
        })
      );
      for (const [id, row] of local)
        if (!acknowledged.has(id)) rows.set(id, row);
      return [...rows.values()];
    },
    onResult: ({ data, error, stale }) => {
      const local = currentUpdates();
      if (!data || error || stale || !local?.size) return;
      const remaining = new Map(local);
      for (const folder of data.user.folders) {
        const update = remaining.get(folder.id);
        if (update && acknowledgesFolder(folder, update))
          remaining.delete(folder.id);
      }
      if (remaining.size !== local.size)
        setPublished({ session: queryAccountSession(), folders: remaining });
    },
  }));

  activeFolderQueries.set(query, (updates, session) => {
    const folders = new Map(currentUpdates());
    for (const row of updates) {
      const previous = folders.get(row.id);
      if (!previous || previous.updatedAt <= row.updatedAt)
        folders.set(row.id, row);
    }
    setPublished({ session, folders });
  });
  onCleanup(() => activeFolderQueries.delete(query));
  return query;
}

/** Refetch every mounted GraphQL folders query (e.g. after local create). */
export async function refreshActiveGraphqlFoldersQueries(): Promise<void> {
  await Promise.all(
    [...activeFolderQueries.keys()].map((query) =>
      query.refetch({ requestPolicy: 'cache-and-network' })
    )
  );
}
