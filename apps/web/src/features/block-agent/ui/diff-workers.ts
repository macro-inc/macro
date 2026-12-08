import { createDiffWorkers } from '@app/components/diff-view/pierre/diff-workers';

/**
 * Highlights agent diffs, which have no word-level changes. Callers never let
 * Pierre fall back to main-thread highlighting when the pool fails.
 */
export const useDiffWorkers = createDiffWorkers(
  'agent-diff-workers',
  { lineDiffType: 'none' },
  // No start timeout: without a fallback, a slow start renders late rather
  // than not at all.
  { cacheSize: 20 }
);
