import type {
  ChangedFile,
  Changeset,
} from '@app/features/changes/core/changeset';
import { headBlobUrl } from '@app/features/changes/core/code-reference';

/** Whole-view omission needs explicit capture flags, never a guessed byte limit or pending patch. */
export function prDiffTooLarge(changeset: Changeset | undefined): boolean {
  if (!changeset?.truncated) return false;
  if (changeset.files.length === 0) return true;
  return changeset.files.every((file) => !file.binary && file.patchOmitted);
}

/** Deleted files open at the base; other files open at the captured head. */
export function prDiffFileUrl(
  changeset: Changeset | undefined,
  file: ChangedFile,
  pullRequestUrl?: string | null
): string | undefined {
  if (!changeset) return pullRequestUrl ?? undefined;
  return (
    headBlobUrl(
      {
        repository: changeset.repository,
        head: file.kind === 'deleted' ? changeset.base : changeset.head,
      },
      { path: file.path }
    ) ??
    pullRequestUrl ??
    undefined
  );
}
