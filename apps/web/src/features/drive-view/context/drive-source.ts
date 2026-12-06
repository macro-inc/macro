import type { ListDataSource } from '@app/components/list';
import type { SoupEntityRow } from '@app/features/soup/collection/types';
import type { DatabaseEntity, EntityData } from '@entity';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { Accessor } from 'solid-js';
import type { DriveShareProvenance } from '../core/drive-share-provenance';
import type { DriveTrashItem } from '../core/drive-trash';
import type { DriveFolder, DriveState } from '../core/types';
import type { DriveAccount, DriveTrashRef } from './drive-services';

export type DriveListItem = SoupEntityRow<EntityData>;

/**
 * One section of the redesign's Shared with me (All): its own server query,
 * filtered on how items were shared, with its own pages.
 */
export type DriveSharedSection = {
  scope: 'direct' | 'team_or_channel';
  /** The section's server pages list this item. */
  has: (id: string) => boolean;
  hasMore: Accessor<boolean>;
  isLoading: Accessor<boolean>;
  isLoadingMore: Accessor<boolean>;
  /** The section's last read failed; `loadMore` asks for it again. */
  failed: Accessor<boolean>;
  /**
   * Loads the section's next page, or its first again after that failed;
   * rejects when the read failed.
   */
  loadMore: () => Promise<void>;
};

/** Query results consumed by Drive's list controller and renderer. */
export type DriveListSource = ListDataSource<DriveListItem> & {
  hasData: Accessor<boolean>;
  featuredIds: Accessor<readonly string[]>;
  deferInteractions: Accessor<boolean>;
  /**
   * Shared with me's sections, when the list reads one query per section
   * (the redesign's All tab without a search); otherwise none. Each section
   * pages on its own, so the list's own `hasMore` is then false and its
   * `loadMore` only reads a failed section again.
   */
  sharedSections?: Accessor<readonly DriveSharedSection[] | undefined>;
};

export type DriveSelection = Pick<
  DriveState,
  'location' | 'scope' | 'sort' | 'search' | 'facets'
>;

export type DriveFolderMetadata = DriveFolder & {
  userId: string;
  createdAt?: string;
  updatedAt?: string;
};

export type DriveSidebarSource = {
  folders: Accessor<DriveFolderMetadata[]>;
  favorites: Accessor<Favorite[]>;
  databases: Accessor<DatabaseEntity[]>;
  /** A page of databases failed: the list above it is incomplete. */
  databasesError: Accessor<boolean>;
  retryDatabases: () => Promise<void>;
  foldersLoading: Accessor<boolean>;
  foldersError: Accessor<boolean>;
  retryFolders: () => Promise<void>;
};

/** Trash's list, read reactively by the queries layer. */
export type DriveTrashReads = {
  items: Accessor<DriveTrashItem[]>;
  isLoading: Accessor<boolean>;
  isFetching: Accessor<boolean>;
  isLoadingMore: Accessor<boolean>;
  hasMore: Accessor<boolean>;
  error: Accessor<unknown>;
  loadMore: () => Promise<void>;
  refresh: () => Promise<void>;
};

export type DriveTrashSource = DriveTrashReads & {
  restoreItems: (
    items: readonly DriveTrashRef[],
    expectedAccount?: DriveAccount
  ) => Promise<{ restored: number; failed: number }>;
  permanentlyDeleteItems: (
    items: readonly DriveTrashRef[],
    expectedAccount?: DriveAccount
  ) => Promise<{ deleted: number; failed: number }>;
};

/** How each Shared with me row reached the viewer. */
export type DriveShareProvenanceSource = {
  byKey: Accessor<ReadonlyMap<string, DriveShareProvenance>>;
  get: (
    entity: Pick<EntityData, 'type' | 'id'>
  ) => DriveShareProvenance | undefined;
  isLoading: Accessor<boolean>;
  /** A row on screen has no answer because its last read failed. */
  hasError: Accessor<boolean>;
  /** Read every row on screen again, as a refreshed list does. */
  refresh: () => void;
};
