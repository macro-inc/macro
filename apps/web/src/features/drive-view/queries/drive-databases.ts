import type { DatabaseEntity } from '@entity';
import type { ListedDatabase } from '@service-storage/generated/schemas/listedDatabase';
import type { DriveSelection } from '../context/drive-source';

/**
 * Databases have no view history; list them in file tabs and in the folder
 * they are filed in. `hidden` names databases made for a form kept out of
 * Drive, like a poll's. A database an artifact keeps stays out too: Drive
 * lists the artifact, which opens it.
 */
export function selectDriveDatabases(
  listed: readonly ListedDatabase[],
  selection: DriveSelection,
  userId: string | undefined,
  hidden: ReadonlySet<string>
): DatabaseEntity[] {
  const { location, scope } = selection;
  if (!userId || scope === 'attachments') return [];
  if (location.kind === 'tab' && location.tab === 'recent') return [];
  if (location.kind === 'folder' && !location.id) return [];

  const search = selection.search.trim().toLocaleLowerCase();
  return listed.flatMap(({ database, grant, kept_by_artifact }) => {
    if (database.trashed_at || kept_by_artifact || hidden.has(database.id))
      return [];
    if (location.kind === 'folder' && database.project_id !== location.id)
      return [];
    if (
      location.kind === 'tab' &&
      location.tab === 'shared' &&
      database.owner_id === userId
    )
      return [];
    if (
      location.kind === 'tab' &&
      location.tab === 'owned' &&
      scope === 'default' &&
      database.owner_id !== userId
    )
      return [];
    if (search && !database.name.toLocaleLowerCase().includes(search))
      return [];
    return [
      {
        type: 'database',
        id: database.id,
        name: database.name,
        appearance: database.appearance,
        ownerId: database.owner_id,
        createdAt: database.created_at,
        grant,
        projectId: database.project_id ?? undefined,
      },
    ];
  });
}

/**
 * Every database the viewer can open, owned or shared, for the sidebar,
 * alphabetical; without the ones a poll or an artifact keeps.
 */
export function selectSidebarDatabases(
  listed: readonly ListedDatabase[],
  hidden: ReadonlySet<string>
): DatabaseEntity[] {
  return listed
    .flatMap(({ database, grant, kept_by_artifact }): DatabaseEntity[] =>
      database.trashed_at || kept_by_artifact || hidden.has(database.id)
        ? []
        : [
            {
              type: 'database',
              id: database.id,
              name: database.name,
              appearance: database.appearance,
              ownerId: database.owner_id,
              createdAt: database.created_at,
              grant,
              projectId: database.project_id ?? undefined,
            },
          ]
    )
    .sort((a, b) => a.name.localeCompare(b.name));
}
