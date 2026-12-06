import * as Data from 'effect/Data';

/** The Drive writes a failure can name, as traces and tests see them. */
export type DriveWriteOperation =
  | 'move'
  | 'remove_from_folder'
  | 'rename'
  | 'trash'
  | 'restore'
  | 'delete'
  | 'create_folder'
  | 'duplicate'
  | 'unstar'
  | 'save_tags'
  | 'upload'
  | 'open_chat';

/** A write the server refused, or one that never reached it. */
export class DriveWriteError extends Data.TaggedError('DriveWriteError')<{
  readonly operation: DriveWriteOperation;
  readonly cause?: unknown;
}> {}

/** A read whose answer is missing, so its rows stay unsettled. */
export class DriveReadError extends Data.TaggedError('DriveReadError')<{
  readonly read: 'share_provenance';
  readonly cause?: unknown;
}> {}

/** The signed-in account changed while a write ran: its answer is stale. */
export class DriveStaleAccountError extends Data.TaggedError(
  'DriveStaleAccountError'
)<Record<never, never>> {}

/** A folder can't be made under a parent that only exists locally. */
export class DriveOptimisticParentError extends Data.TaggedError(
  'DriveOptimisticParentError'
)<{ readonly parentId: string }> {}
