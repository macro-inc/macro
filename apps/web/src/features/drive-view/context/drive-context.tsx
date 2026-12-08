import type { OpenCreatedItem } from '@app/features/command/types';
import type { TutorialId } from '@app/features/video-tutorials';
import type { EntityData, ProjectEntity, SearchLocation } from '@entity';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { DriveListState } from '../primitives/drive-list';
import type { createDriveState } from '../primitives/drive-state';
import type { DriveShareProvenanceSource } from '../queries/drive-share-provenance';
import type { DriveListSource, DriveSidebarSource } from './drive-source';

export type DriveHostActions = {
  userId: Accessor<string | undefined>;
  canOpenNewSplit: Accessor<boolean>;
  openEntity: (
    entity: EntityData,
    event?: MouseEvent,
    location?: SearchLocation,
    newSplit?: boolean
  ) => void;
  /** Opens a sidebar shortcut at My Files, naming no location. */
  openShortcut: (entity: EntityData, event: MouseEvent) => void;
  openFavorite: (favorite: Favorite, name: string, event: MouseEvent) => void;
  openCreated: OpenCreatedItem;
  openFolderInNewSplit: (folder: ProjectEntity) => void;
  shareFolder: (folder: ProjectEntity) => void;
  uploadFiles: () => void;
  uploadFolder: () => void;
  dropFiles: (
    files: FileSystemFileEntry[],
    folders: FileSystemDirectoryEntry[]
  ) => void;
};

export type DriveContext = {
  state: ReturnType<typeof createDriveState>;
  source: DriveListSource;
  list: DriveListState;
  sidebar: DriveSidebarSource;
  /** How Shared with me rows reached the viewer; absent outside the app. */
  shareProvenance?: DriveShareProvenanceSource;
  actions: DriveHostActions;
  /** The Block tutorials Drive's sidebar offers: Docs, plus rolled-out Blocks listed in Drive. */
  tutorials: Accessor<readonly TutorialId[]>;
  /** Whether the redesigned Drive workspace flag is enabled. */
  redesignEnabled?: Accessor<boolean>;
  /** Whether projects appear as containers in Drive (`enable-project-folders`). */
  projectFoldersEnabled?: Accessor<boolean>;
};

const Context = createContext<DriveContext>();

export const DriveProvider = Context.Provider;

export function useOptionalDriveView(): DriveContext | undefined {
  return useContext(Context);
}

export function useDriveView(): DriveContext {
  const context = useOptionalDriveView();

  if (!context) throw new Error('DriveProvider is required');

  return context;
}
