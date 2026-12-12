import type { EntityAppearance } from '@app/features/entity-appearance/core/appearance';
import type { FacetSelection } from '@app/features/soup/filters/facets/types';
import { t } from '@app/lib/i18n';

export type DriveTab = 'owned' | 'recent' | 'shared' | 'starred' | 'trash';
export type DriveScope = 'default' | 'all' | 'attachments';
export type DriveSort = 'updated_at' | 'created_at' | 'viewed_at' | 'name';

export type DriveLocation =
  | { kind: 'tab'; tab: DriveTab }
  | { kind: 'folder'; id: string | null };

export type DriveFolder = {
  id: string;
  name: string;
  parentId?: string | null;
  /** Present when this folder is the backing container of a native project. */
  initiativeId?: string | null;
  /** Custom project appearance forwarded from the linked initiative. */
  appearance?: EntityAppearance | null;
};

export type DriveFolderNode = DriveFolder & { children: DriveFolderNode[] };

export type DriveState = {
  location: DriveLocation;
  scope: DriveScope;
  sort: DriveSort;
  search: string;
  facets: FacetSelection;
  expandedFolderIds: string[];
  favoritesOpen: boolean;
  databasesOpen: boolean;
  rootOpen: boolean;
};

export const DRIVE_TABS = [
  {
    id: 'owned',
    get label() {
      return t('drive.myFiles');
    },
  },
  {
    id: 'recent',
    get label() {
      return t('drive.recent');
    },
  },
  {
    id: 'shared',
    get label() {
      return t('drive.sharedWithMe');
    },
  },
] satisfies { id: DriveTab; label: string }[];

export const DRIVE_SORT_OPTIONS = [
  {
    id: 'updated_at',
    get label() {
      return t('drive.sortLastModified');
    },
  },
  {
    id: 'created_at',
    get label() {
      return t('drive.sortCreated');
    },
  },
  {
    id: 'viewed_at',
    get label() {
      return t('drive.sortLastViewed');
    },
  },
  {
    id: 'name',
    get label() {
      return t('viewMenus.sortName');
    },
  },
] satisfies { id: DriveSort; label: string }[];
