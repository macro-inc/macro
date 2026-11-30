import type { FileDiffMetadata } from '@pierre/diffs';

/** Present one captured hunk with line indices relative to its excerpt. */
export function capturedDiffExcerpt(
  file: FileDiffMetadata,
  hunk: FileDiffMetadata['hunks'][number]
): FileDiffMetadata {
  const next = file.hunks[file.hunks.indexOf(hunk) + 1];
  return {
    ...file,
    hunks: [
      {
        ...hunk,
        collapsedBefore: 0,
        hunkContent: hunk.hunkContent.map((content) => ({
          ...content,
          additionLineIndex: content.additionLineIndex - hunk.additionLineIndex,
          deletionLineIndex: content.deletionLineIndex - hunk.deletionLineIndex,
        })),
        additionLineIndex: 0,
        deletionLineIndex: 0,
        splitLineStart: 0,
        unifiedLineStart: 0,
      },
    ],
    additionLines: file.additionLines.slice(
      hunk.additionLineIndex,
      next?.additionLineIndex
    ),
    deletionLines: file.deletionLines.slice(
      hunk.deletionLineIndex,
      next?.deletionLineIndex
    ),
    unifiedLineCount: hunk.unifiedLineCount,
    splitLineCount: hunk.splitLineCount,
  };
}
