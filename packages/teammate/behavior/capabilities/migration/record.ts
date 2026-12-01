/**
 * What a move to the thin template (`migrate/thin.ts`) left out, written in
 * the migration commit itself, so the teammate can tell its owner and
 * itself once it runs on the package.
 */
import { z } from 'zod';

/** The memory directory the record lives in. */
export const migrationOwner = 'migration';
/** The record, in the migration commit. */
export const movedFile = 'moved.json';
/** The record's `from` once its owner was told; committed, so a restart doesn't tell again. */
export const noticedFile = 'noticed';

export const movedRecord = z.object({
  /** The commit before the move, which still holds everything it dropped. */
  from: z.string().regex(/^[0-9a-f]{40,64}$/),
  /** The `@macro-inc/teammate` version it moved to. */
  version: z.string(),
  /** Files someone had changed, dropped with the old template. */
  dropped: z.array(z.string()),
  /** Own capabilities that would not load as they were, so not moved. */
  unloadable: z.array(z.string()),
});

export type MovedRecord = z.infer<typeof movedRecord>;

/** The record's path in a repository, from its root. */
export const movedPath = `state/memory/${migrationOwner}/${movedFile}`;
