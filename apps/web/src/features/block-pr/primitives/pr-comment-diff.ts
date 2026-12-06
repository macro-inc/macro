import { capturedDiffExcerpt } from '@app/components/diff-view/captured-diff-excerpt';
import type { FileDiffMetadata } from '@pierre/diffs';
import type { PrPageComment } from '../context/pr-page-read-model';

export type PrCommentDiffContext = {
  diff: FileDiffMetadata;
  path: string;
  line: number;
  side?: 'additions' | 'deletions';
  long: boolean;
};

export function prCommentIsOutdated(comment: PrPageComment): boolean {
  return (
    comment.source === 'review_comment' &&
    comment.line == null &&
    comment.originalLine != null
  );
}

/** Only captured lines are anchors; a GitHub review comment has no stored hunk. */
export function prCommentDiffContext(
  comment: PrPageComment,
  diffs: ReadonlyMap<string, FileDiffMetadata>
): PrCommentDiffContext | undefined {
  if (comment.source !== 'review_comment' || !comment.path) return;
  const file =
    diffs.get(comment.path) ??
    [...diffs.values()].find((diff) => diff.prevName === comment.path);
  if (!file || (file.name !== comment.path && file.prevName !== comment.path))
    return;

  // A missing side cannot be inferred from originalLine. Prefer the current
  // line; if both sides cover it, only a single shared hunk is unambiguous.
  for (const line of [comment.line, comment.originalLine]) {
    if (line == null || line < 1) continue;
    const sides = comment.diffSide
      ? [comment.diffSide]
      : (['additions', 'deletions'] as const);
    const matches = sides.flatMap((side) =>
      file.hunks
        .filter((hunk) => {
          const start =
            side === 'additions' ? hunk.additionStart : hunk.deletionStart;
          const count =
            side === 'additions' ? hunk.additionCount : hunk.deletionCount;
          return line >= start && line < start + count;
        })
        .map((hunk) => ({ hunk, side }))
    );
    if (!matches.length) continue;
    const hunk = matches[0].hunk;
    if (matches.some((match) => match.hunk !== hunk)) return;
    return {
      path: file.name,
      line,
      side: matches.length === 1 ? matches[0].side : undefined,
      long: hunk.unifiedLineCount > 12,
      diff: capturedDiffExcerpt(file, hunk),
    };
  }
}
