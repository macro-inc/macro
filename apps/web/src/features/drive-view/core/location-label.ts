import { DRIVE_TABS, type DriveFolder, type DriveLocation } from './types';

/** One string per Drive place: a tab, or a folder (the root included). */
export function driveLocationKey(location: DriveLocation): string {
  return location.kind === 'folder'
    ? `folder:${location.id ?? 'root'}`
    : `tab:${location.tab}`;
}

export function driveLocationLabel(
  location: DriveLocation,
  folders: readonly DriveFolder[] = []
): string {
  if (location.kind === 'folder') {
    return folders.find((folder) => folder.id === location.id)?.name ?? 'Drive';
  }
  if (location.tab === 'starred') return 'Starred';
  if (location.tab === 'trash') return 'Trash';
  return DRIVE_TABS.find((tab) => tab.id === location.tab)?.label ?? 'My Files';
}

/** Where Drive's New menu creates items: the open folder, else the root. */
export function driveCreateDestinationLabel(
  projectId: string | undefined,
  folders: readonly DriveFolder[] = []
): string {
  if (!projectId) return 'Drive';
  return folders.find((folder) => folder.id === projectId)?.name ?? 'Folder';
}
