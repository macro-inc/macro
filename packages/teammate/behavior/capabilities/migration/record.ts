/**
 * What a move to the thin template (`migrate/thin.ts`) left out, written in
 * the migration commit itself, so the teammate can tell its owner and
 * itself once it runs on the package.
 */
/** The memory directory the record lives in. */
export const migrationOwner = 'migration';
/** The record, in the migration commit. */
export const movedFile = 'moved.json';
/** The record's `from` once its owner was told; committed, so a restart doesn't tell again. */
export const noticedFile = 'noticed';

/** The record; `migrate/thin.ts` writes it and imports only this file. */
export type MovedRecord = {
  /** The commit before the move, which still holds everything it dropped. */
  readonly from: string;
  /** The `@macro-inc/teammate` version it moved to. */
  readonly version: string;
  /** Files someone had changed, dropped with the old template. */
  readonly dropped: readonly string[];
  /** Own capabilities that would not load as they were, so not moved. */
  readonly unloadable: readonly string[];
};

/** The record's path in a repository, from its root. */
export const movedPath = `state/memory/${migrationOwner}/${movedFile}`;
