/**
 * What an Undo brought back to a feed, keyed by row, with a copy of how it
 * looked and the filter it was undone under. Until the reversal is in the
 * feed's pages and a read of them lists it, the feed's query can still lack
 * it (the done's change, read late), so the feed shows it from the copy.
 * `landedAt` counts the feed's page results when the reversal was written.
 */
export type AttentionFeedRestores<Copy> = ReadonlyMap<
  string,
  { copy: Copy; scope: string; landedAt?: number }
>;

/**
 * Hold `copies`, each under its key, until their reversal lands; `landedAt`
 * when it already has.
 */
export function holdRestored<Copy>(
  restores: AttentionFeedRestores<Copy>,
  copies: readonly (readonly [string, Copy])[],
  scope: string,
  landedAt?: number
): AttentionFeedRestores<Copy> {
  const next = new Map(restores);
  for (const [key, copy] of copies) next.set(key, { copy, scope, landedAt });
  return next;
}

/** The reversal of these keys is in the pages as of the `reads`th result. */
export function landRestored<Copy>(
  restores: AttentionFeedRestores<Copy>,
  keys: readonly string[],
  reads: number
): AttentionFeedRestores<Copy> {
  if (!keys.some((key) => restores.has(key))) return restores;
  const next = new Map(restores);
  for (const key of keys) {
    const restore = next.get(key);
    if (restore) next.set(key, { ...restore, landedAt: reads });
  }
  return next;
}

/**
 * Stop holding these keys, or with none every key whose reversal landed:
 * a fresh read of the feed lists those as the server has them.
 */
export function releaseRestored<Copy>(
  restores: AttentionFeedRestores<Copy>,
  keys?: readonly string[]
): AttentionFeedRestores<Copy> {
  if (restores.size === 0) return restores;
  const next = new Map(restores);
  for (const [key, { landedAt }] of restores) {
    if (keys ? keys.includes(key) : landedAt !== undefined) next.delete(key);
  }
  return next.size === restores.size ? restores : next;
}

/**
 * The keys under `scope` to show from their copy: each whose reversal has
 * not landed, and a landed one still held (`held`, the previous answer)
 * until a page result after the landing (`reads` counts them) lists it. A
 * result from before can be a read that lacks it, or one from before the
 * done; from the listing on, the feed decides.
 */
export function heldRestoreKeys<Copy>(
  held: readonly string[],
  restores: AttentionFeedRestores<Copy>,
  scope: string,
  reads: number,
  listed: (key: string) => boolean
): string[] {
  if (restores.size === 0) return [];
  return [...restores].flatMap(([key, { scope: heldUnder, landedAt }]) =>
    heldUnder === scope &&
    (landedAt === undefined ||
      (held.includes(key) && !(reads > landedAt && listed(key))))
      ? [key]
      : []
  );
}

/** Whether two answers of `heldRestoreKeys` hold the same keys. */
export const sameRestoreKeys = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((key, index) => key === b[index]);
