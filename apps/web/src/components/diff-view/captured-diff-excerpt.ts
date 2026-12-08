import type { FileDiffMetadata } from '@pierre/diffs';

type Hunk = FileDiffMetadata['hunks'][number];

// A crop is cached per parsed file and hunk, so recomputing a comment's
// context returns the same object: the excerpt keeps its highlight, and
// comments on one hunk share a single highlight in the worker pool.
const crops = new WeakMap<FileDiffMetadata, WeakMap<Hunk, FileDiffMetadata>>();

/** Present one captured hunk with line indices relative to its excerpt. */
export function capturedDiffExcerpt(
  file: FileDiffMetadata,
  hunk: Hunk
): FileDiffMetadata {
  let byHunk = crops.get(file);
  if (!byHunk) {
    byHunk = new WeakMap();
    crops.set(file, byHunk);
  }
  const cached = byHunk.get(hunk);
  if (cached) return cached;
  const crop = cropHunk(file, hunk);
  byHunk.set(hunk, crop);
  return crop;
}

function cropHunk(file: FileDiffMetadata, hunk: Hunk): FileDiffMetadata {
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
