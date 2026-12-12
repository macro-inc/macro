import { t } from '@app/lib/i18n';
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
    return (
      folders.find((folder) => folder.id === location.id)?.name ??
      t('drive.driveRoot')
    );
  }
  if (location.tab === 'starred') return t('drive.starred');
  if (location.tab === 'trash') return t('drive.trash');
  return (
    DRIVE_TABS.find((tab) => tab.id === location.tab)?.label ??
    t('drive.myFiles')
  );
}

/** Where Drive's New menu creates items: the open folder, else the root. */
export function driveCreateDestinationLabel(
  projectId: string | undefined,
  folders: readonly DriveFolder[] = []
): string {
  if (!projectId) return t('drive.driveRoot');
  return driveFolderName(projectId, folders) ?? t('drive.kindFolder');
}

/**
 * The open folder's name, for create flows that keep it in split params;
 * undefined at the root or for an unknown folder, so the composer labels
 * those in the current interface language.
 */
export function driveFolderName(
  projectId: string | undefined,
  folders: readonly DriveFolder[] = []
): string | undefined {
  if (!projectId) return undefined;
  return folders.find((folder) => folder.id === projectId)?.name;
}
