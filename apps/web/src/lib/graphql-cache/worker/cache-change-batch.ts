import type { CachePush } from '../protocol';

type CacheChangePush = Extract<
  CachePush,
  { kind: 'cache-changed' | 'cache-hydrated' }
>;

export type CoalescedCacheChange = { push: CacheChangePush; count: number };

// A continuously busy coordinator must still let subscribers catch up. Bound
// completed requests instead of relying on idle time or a transaction timer.
const MAX_REQUESTS_PER_BATCH = 64;

/** What a coalesced write may tell its consumers to skip. */
type RefreshHints = {
  searchChangedBuckets?: string[];
  unchangedViews?: string[];
};

/**
 * The hints of two writes coalesced into one: the search buckets either
 * changed, and the views both proved unchanged. A write without a hint
 * conservatively drops it: missing buckets mean every bucket, and missing
 * views prove nothing.
 */
export function mergeRefreshHints(
  earlier: RefreshHints,
  later: RefreshHints
): RefreshHints {
  const buckets =
    earlier.searchChangedBuckets !== undefined &&
    later.searchChangedBuckets !== undefined
      ? [
          ...new Set([
            ...earlier.searchChangedBuckets,
            ...later.searchChangedBuckets,
          ]),
        ]
      : undefined;
  const kept = new Set(earlier.unchangedViews);
  const unchangedViews =
    earlier.unchangedViews !== undefined && later.unchangedViews !== undefined
      ? later.unchangedViews.filter((view) => kept.has(view))
      : undefined;
  return {
    ...(buckets === undefined ? {} : { searchChangedBuckets: buckets }),
    ...(unchangedViews === undefined ? {} : { unchangedViews }),
  };
}

/** Coalesces broad refresh hints, never write replies or dependency/settlement pushes. */
export class CacheChangeBatch {
  private readonly pending = new Map<
    CacheChangePush['kind'],
    CoalescedCacheChange
  >();
  private requests = 0;

  add(push: CacheChangePush): void {
    if (push.kind === 'cache-changed' && push.reset) {
      // A generation fence supersedes every earlier refresh hint.
      this.pending.clear();
      this.requests = 0;
    }
    const previous = this.pending.get(push.kind);
    if (previous) {
      // Hints are honoured only from the current authority, so a batch keeps
      // its generation when every push shares it, and drops it otherwise.
      const authorityGeneration =
        previous.push.authorityGeneration === push.authorityGeneration
          ? push.authorityGeneration
          : undefined;
      push = {
        ...(authorityGeneration === undefined ? {} : { authorityGeneration }),
        kind: push.kind,
        revision: push.revision,
        ...mergeRefreshHints(previous.push, push),
      };
    }
    // Emit the channels in revision order without promoting hydration to an
    // authoritative foreground invalidation.
    this.pending.delete(push.kind);
    this.pending.set(push.kind, { push, count: (previous?.count ?? 0) + 1 });
  }

  requestCompleted(queueEmpty: boolean): CoalescedCacheChange[] {
    if (this.pending.size === 0) return [];
    this.requests += 1;
    return queueEmpty || this.requests >= MAX_REQUESTS_PER_BATCH
      ? this.flush()
      : [];
  }

  flush(): CoalescedCacheChange[] {
    const changes = [...this.pending.values()];
    this.pending.clear();
    this.requests = 0;
    return changes;
  }
}
