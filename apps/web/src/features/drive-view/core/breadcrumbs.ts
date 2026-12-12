import { t } from '@app/lib/i18n';
import { folderAncestors } from './folder-tree';
import { driveLocationLabel } from './location-label';
import type { DriveFolder, DriveLocation } from './types';

export const DRIVE_VIEW_BREADCRUMB = 'drive-view';
export function driveCallBreadcrumbValue(callId: string) {
  return `drive-call:${callId}`;
}

export type DriveLocationBreadcrumb = {
  type: 'drive-location';
  value: string;
  label: string;
  location: DriveLocation;
};

function folderBreadcrumbValue(id: string) {
  return `drive-folder:${id}`;
}

export function driveLocationBreadcrumbs(
  location: DriveLocation,
  folders: DriveFolder[]
): DriveLocationBreadcrumb[] {
  if (location.kind === 'tab') {
    return [
      {
        type: 'drive-location',
        value: DRIVE_VIEW_BREADCRUMB,
        label: driveLocationLabel(location, folders),
        location,
      },
    ];
  }

  return [
    {
      type: 'drive-location',
      value: DRIVE_VIEW_BREADCRUMB,
      label: t('drive.driveRoot'),
      location: { kind: 'folder', id: null },
    },
    ...(location.id
      ? folderAncestors(folders, location.id).map((folder) => ({
          type: 'drive-location' as const,
          value: folderBreadcrumbValue(folder.id),
          label: folder.name,
          location: { kind: 'folder' as const, id: folder.id },
        }))
      : []),
  ];
}

export type CollapsedBreadcrumbs<T> = {
  leading: T[];
  hidden: T[];
  trailing: T[];
};

/**
 * Collapses long breadcrumb trails while always keeping the root segment and
 * the most recent trailing segments visible. Middle segments move into
 * `hidden` for an interactive `…` overflow menu.
 */
export function collapseBreadcrumbs<T>(
  entries: readonly T[],
  maxVisible = 4
): CollapsedBreadcrumbs<T> {
  const limit = Math.max(2, maxVisible);
  if (entries.length <= limit) {
    return { leading: [...entries], hidden: [], trailing: [] };
  }

  const trailingCount = limit - 1;
  return {
    leading: entries.slice(0, 1),
    hidden: entries.slice(1, entries.length - trailingCount),
    trailing: entries.slice(entries.length - trailingCount),
  };
}
