import type { EntityData } from '@entity';
import type { Span, TraceContext } from '@macro-inc/observability';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import * as Context from 'effect/Context';
import type * as Effect from 'effect/Effect';
import type { Accessor } from 'solid-js';
import type { DriveReadError, DriveWriteError } from '../core/drive-errors';
import type { DriveNotice } from '../core/drive-host-rules';
import type {
  DriveUndoAction,
  DriveUndoResult,
  MoveUndoItem,
  UndoableEntityRef,
} from '../core/drive-undo';
import type { DriveFolderMetadata } from './drive-source';

/**
 * Drive's capabilities as Effect services: the contracts its programs in
 * `primitives/` depend on. Views build the live layers from real adapters;
 * tests provide in-memory ones. Nothing here imports production code.
 */

/** An item a write addresses by its type and id. */
export type DriveEntityRef = Pick<EntityData, 'id' | 'type'>;

/** A destination folder; `null` is Drive root. */
export type DriveFolderRef = { id: string; name: string } | null;

/** The server writes Drive makes. Each fails with a `DriveWriteError`. */
export class DriveWrites extends Context.Service<
  DriveWrites,
  {
    /** Files items into a folder, or Drive root, in one request. */
    readonly moveBatch: (
      entities: readonly EntityData[],
      folder: DriveFolderRef
    ) => Effect.Effect<void, DriveWriteError>;
    /** Moves one item (an undo, or a new item filed away) into a folder. */
    readonly moveItem: (
      entity: UndoableEntityRef,
      folder: DriveFolderRef
    ) => Effect.Effect<void, DriveWriteError>;
    /** Renames an item; a rename the server refuses fails. */
    readonly rename: (
      entity: Pick<EntityData, 'id' | 'type' | 'name'>,
      name: string
    ) => Effect.Effect<void, DriveWriteError>;
    /** Moves an item Trash can hold (`isTrashableType`) to Trash. */
    readonly trash: (
      entity: DriveEntityRef
    ) => Effect.Effect<void, DriveWriteError>;
    readonly restore: (
      entity: DriveEntityRef
    ) => Effect.Effect<void, DriveWriteError>;
    /** Creates a folder and answers its id; no id fails. */
    readonly createFolder: (
      name: string,
      parentId: string | null
    ) => Effect.Effect<string, DriveWriteError>;
    readonly duplicate: (
      entities: readonly EntityData[]
    ) => Effect.Effect<void, DriveWriteError>;
    readonly unstar: (
      favorite: Favorite
    ) => Effect.Effect<void, DriveWriteError>;
    /**
     * The bulk delete for items Trash can't hold: what it can delete, and
     * the delete, which reports its own outcome.
     */
    readonly canDeleteDirectly: (entity: EntityData) => boolean;
    readonly deleteDirectly: (
      entities: readonly EntityData[]
    ) => Effect.Effect<void>;
  }
>()('drive/DriveWrites') {}

/** Reads Drive repeats after a write. Best effort: they never fail. */
export class DriveRefresh extends Context.Service<
  DriveRefresh,
  {
    readonly lists: Effect.Effect<void>;
    readonly folders: Effect.Effect<void>;
    readonly trash: Effect.Effect<void>;
  }
>()('drive/DriveRefresh') {}

export class DriveNotifier extends Context.Service<
  DriveNotifier,
  {
    readonly notify: (notice: DriveNotice) => Effect.Effect<void>;
    /**
     * Shows a notice with an Undo button that runs `undo`. The button lives
     * as long as Drive does: leaving Drive dismisses it.
     */
    readonly offerUndo: (
      notice: DriveNotice,
      undo: Effect.Effect<void>
    ) => Effect.Effect<void>;
  }
>()('drive/DriveNotifier') {}

/** One traced user interaction: its span and the end of its window. */
export type DriveInteraction = { readonly span: Span; end(): void };

export class DriveTelemetry extends Context.Service<
  DriveTelemetry,
  {
    readonly beginInteraction: (
      name: string,
      attributes: Record<string, string | number>
    ) => DriveInteraction;
    /** The trace a read started now belongs to (the flow's, or the active one). */
    readonly captureContext: () => TraceContext;
  }
>()('drive/DriveTelemetry') {}

/**
 * The running Drive operation's span. Fiber-local, so it survives every
 * `await` inside the operation, which the browser's async context does not.
 */
export const CurrentDriveSpan = Context.Reference<Span | undefined>(
  'drive/CurrentDriveSpan',
  { defaultValue: () => undefined }
);

/** What the viewer sees right now, read without tracking. */
export class DriveObserved extends Context.Service<
  DriveObserved,
  {
    readonly viewerId: () => string | undefined;
    /** The item's name and folder as Drive lists it now, if it lists it. */
    readonly entity: (
      entity: DriveEntityRef
    ) => { name: string; projectId: string | null } | undefined;
    readonly folderName: (folderId: string) => string | undefined;
  }
>()('drive/DriveObserved') {}

/** The local folder overlay, so folder writes show before the server answers. */
export class DriveFolderOverlay extends Context.Service<
  DriveFolderOverlay,
  {
    readonly beginCreate: (folder: DriveFolderMetadata) => void;
    readonly confirmCreate: (tempId: string, realId: string) => void;
    readonly rollbackCreate: (id: string) => void;
    readonly beginMove: (
      folderIds: readonly string[],
      parentId: string | null
    ) => void;
    readonly rollbackMove: (folderIds: readonly string[]) => void;
    readonly beginRename: (folderId: string, nextName: string) => void;
    readonly rollbackRename: (folderId: string) => void;
    readonly beginTrash: (folderIds: readonly string[]) => void;
    readonly rollbackTrash: (folderIds: readonly string[]) => void;
  }
>()('drive/DriveFolderOverlay') {}

/** Opens an agent chat seeded with Drive's context. */
export class DriveChat extends Context.Service<
  DriveChat,
  {
    /** The @mention token for an item, if chat can attach it. */
    readonly mention: (entity: EntityData) => string | undefined;
    readonly open: (
      input: string,
      instructions: string
    ) => Effect.Effect<void, DriveWriteError>;
  }
>()('drive/DriveChat') {}

/** The writes that undo a recorded action. */
export class DriveUndoExecutors extends Context.Service<
  DriveUndoExecutors,
  {
    /** Moves items back; answers those it could not move. */
    readonly undoMove: (
      items: readonly MoveUndoItem[],
      destinationFolderId: string | null
    ) => Effect.Effect<
      { failedItems: MoveUndoItem[]; skipped: boolean },
      DriveWriteError
    >;
    /** Restores items; answers those it could not restore. */
    readonly undoTrash: (
      items: readonly UndoableEntityRef[]
    ) => Effect.Effect<{ failedItems: UndoableEntityRef[] }, DriveWriteError>;
    /** Renames back, unless the item no longer has the name it was given. */
    readonly undoRename: (
      entity: UndoableEntityRef,
      previousName: string,
      expectedCurrentName: string
    ) => Effect.Effect<'undone' | 'skipped', DriveWriteError>;
  }
>()('drive/DriveUndoExecutors') {}

export type { DriveNotice, DriveUndoResult };

/** Drive's undo history, shared by toast Undo buttons and Cmd+Z. */
export class DriveUndoStack extends Context.Service<
  DriveUndoStack,
  {
    readonly canUndo: Accessor<boolean>;
    readonly isUndoing: Accessor<boolean>;
    readonly latest: Accessor<DriveUndoAction | undefined>;
    readonly size: Accessor<number>;
    readonly recordMove: (params: {
      items: MoveUndoItem[];
      destinationFolderId: string | null;
      destinationName: string;
    }) => Effect.Effect<string>;
    readonly recordTrash: (items: UndoableEntityRef[]) => Effect.Effect<string>;
    readonly recordRename: (params: {
      entity: UndoableEntityRef;
      previousName: string;
      nextName: string;
    }) => Effect.Effect<string>;
    /** Undoes the newest action; `busy` while another undo runs. */
    readonly undoLatest: Effect.Effect<DriveUndoResult>;
    /** Undoes one action, skipping items a newer action changed again. */
    readonly undoById: (id: string) => Effect.Effect<DriveUndoResult>;
    readonly clear: Effect.Effect<void>;
  }
>()('drive/DriveUndoStack') {}

/** Answers for one batch of share provenance rows. */
export type DriveShareProvenanceAnswer<Data> = {
  data?: Data;
  /** The read failed; rows without an answer stay unsettled. */
  error?: unknown;
};

/** Reads why items were shared with the viewer, a batch at a time. */
export class DriveShareProvenanceReader extends Context.Service<
  DriveShareProvenanceReader,
  {
    readonly read: <Input, Data>(
      input: Input
    ) => Effect.Effect<DriveShareProvenanceAnswer<Data>, DriveReadError>;
  }
>()('drive/DriveShareProvenanceReader') {}
