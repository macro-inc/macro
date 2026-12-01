/**
 * How fast a page's requests may go, per artifact and viewer: one bucket per
 * artifact in this app, shared by every surface that shows it, so ten embeds
 * of one widget share one allowance. Writes have a bucket of their own.
 * The server limits the credential each page gets per artifact and viewer.
 */

export type BucketConfig = {
  /** Requests allowed at once. */
  capacity: number;
  /** Requests regained each second. */
  perSecond: number;
};

export const READ_LIMIT: BucketConfig = { capacity: 120, perSecond: 10 };

export const WRITE_LIMIT: BucketConfig = { capacity: 20, perSecond: 2 };

type Bucket = { tokens: number; at: number };

/** A token bucket per key. */
export class RequestLimiter {
  private readonly buckets = new Map<string, Bucket>();

  constructor(
    private readonly config: BucketConfig,
    private readonly now: () => number = () => Date.now()
  ) {}

  /** Take one request for `key`; `false` when it is over the limit. */
  take(key: string): boolean {
    const now = this.now();
    const bucket = this.buckets.get(key) ?? {
      tokens: this.config.capacity,
      at: now,
    };
    const elapsed = Math.max(0, now - bucket.at) / 1000;
    bucket.tokens = Math.min(
      this.config.capacity,
      bucket.tokens + elapsed * this.config.perSecond
    );
    bucket.at = now;
    this.buckets.set(key, bucket);
    if (bucket.tokens < 1) return false;
    bucket.tokens -= 1;
    return true;
  }
}

/** The app's limits, shared by every artifact surface. */
export const artifactLimits = {
  reads: new RequestLimiter(READ_LIMIT),
  writes: new RequestLimiter(WRITE_LIMIT),
};
