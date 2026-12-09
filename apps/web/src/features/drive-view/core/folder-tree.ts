import { ancestorIds } from '@app/util/tree';
import { isOptimisticFolderId } from './drive-optimistic-folders';
import type { DriveFolder, DriveFolderNode } from './types';

const compareFolderNames = (a: DriveFolder, b: DriveFolder) =>
  a.name.localeCompare(b.name, undefined, {
    numeric: true,
    sensitivity: 'base',
  });

/** Missing parents become roots; inaccessible ancestors must not hide folders. */
export function buildFolderTree(
  folders: readonly DriveFolder[]
): DriveFolderNode[] {
  const nodes = new Map(
    folders.map((folder) => [
      folder.id,
      { ...folder, children: [] as DriveFolderNode[] },
    ])
  );
  const roots: DriveFolderNode[] = [];
  for (const node of nodes.values()) {
    const ancestors = new Set([node.id]);
    let parentId = node.parentId;
    let cycle = false;
    while (parentId && nodes.has(parentId)) {
      if (ancestors.has(parentId)) {
        cycle = true;
        break;
      }
      ancestors.add(parentId);
      parentId = nodes.get(parentId)?.parentId;
    }
    const parent =
      node.parentId && !cycle ? nodes.get(node.parentId) : undefined;
    if (parent) parent.children.push(node);
    else roots.push(node);
  }
  const sort = (items: DriveFolderNode[]) => {
    items.sort(compareFolderNames);
    items.forEach((node) => sort(node.children));
  };
  sort(roots);
  return roots;
}

/**
 * Keep ancestors of matching descendants, including when their branch is
 * closed. A folder still being created stays whatever its name: its row
 * stands in for the name field it replaced.
 */
export function filterFolderTree(
  nodes: readonly DriveFolderNode[],
  search: string
): DriveFolderNode[] {
  const term = search.trim().toLocaleLowerCase();
  if (!term) return [...nodes];
  return nodes.flatMap((node) => {
    if (
      isOptimisticFolderId(node.id) ||
      node.name.toLocaleLowerCase().includes(term)
    )
      return [node];
    const children = filterFolderTree(node.children, term);
    return children.length ? [{ ...node, children }] : [];
  });
}

export function folderAncestors(
  folders: readonly DriveFolder[],
  id: string
): DriveFolder[] {
  return ancestry(new Map(folders.map((folder) => [folder.id, folder])), id);
}

/** The ids of the folders above `id`, nearest first; cycle-safe. */
function folderAncestorIds(
  byId: ReadonlyMap<string, DriveFolder>,
  id: string
): string[] {
  return ancestorIds(id, (current) => {
    const parentId = byId.get(current)?.parentId;
    return parentId && byId.has(parentId) ? parentId : undefined;
  });
}

/** The folder and the folders above it, outermost first; cycle-safe. */
function ancestry<T extends DriveFolder>(
  byId: ReadonlyMap<string, T>,
  id: string
): T[] {
  if (!byId.has(id)) return [];
  return [id, ...folderAncestorIds(byId, id)]
    .map((folderId) => byId.get(folderId)!)
    .reverse();
}

export type FlatFolderResult<T extends DriveFolder> = {
  folder: T;
  /**
   * The folders above it, outermost first. Empty at a root, and below a
   * parent the viewer cannot see.
   */
  ancestors: T[];
  /** Another listed folder has the same name, so the row needs its path. */
  sharesName: boolean;
};

/**
 * Every folder as one flat list by name, nested or not, each with the folders
 * above it. A folder still being created is left out: it has no name to find
 * yet.
 */
export function flatFolderList<T extends DriveFolder>(
  folders: readonly T[]
): FlatFolderResult<T>[] {
  const byId = new Map(folders.map((folder) => [folder.id, folder]));
  const listed = folders
    .filter((folder) => !isOptimisticFolderId(folder.id))
    .toSorted(compareFolderNames);
  const nameCounts = new Map<string, number>();
  for (const folder of listed) {
    const key = folder.name.toLocaleLowerCase();
    nameCounts.set(key, (nameCounts.get(key) ?? 0) + 1);
  }
  return listed.map((folder) => ({
    folder,
    ancestors: ancestry(byId, folder.id).slice(0, -1),
    sharesName: (nameCounts.get(folder.name.toLocaleLowerCase()) ?? 0) > 1,
  }));
}

/**
 * Returns true if `candidateId` equals `ancestorId` or has `ancestorId` in its
 * ancestor chain. Used for cycle prevention before moving a folder or project.
 */
export function isDescendantFolder(
  folders: readonly DriveFolder[],
  ancestorId: string,
  candidateId: string | null | undefined
): boolean {
  if (!candidateId) return false;
  if (candidateId === ancestorId) return true;
  const byId = new Map(folders.map((folder) => [folder.id, folder]));
  return folderAncestorIds(byId, candidateId).includes(ancestorId);
}

/** Hides project-backed folders when `enable-project-folders` is disabled. */
export function filterBackingFolders<
  T extends { initiativeId?: string | null },
>(folders: readonly T[], projectFoldersEnabled: boolean): T[] {
  if (projectFoldersEnabled) return [...folders];
  return folders.filter((folder) => !folder.initiativeId);
}
