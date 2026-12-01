/**
 * What an Undo brought back to a feed, keyed by row, with a copy of how it
 * looked and the filter it was undone under. Until the reversal is in the
 * feed's pages and a read of them lists it, the feed's query can still lack
 * it (the done's change, read late), so the feed shows it from the copy.
 * `queued` once the reversal is queued for the pages: a change that arrives
 * after that is newer than it. `landedAt` counts the feed's page results when
 * the reversal was written.
 */
export type AttentionFeedRestores<Copy> = ReadonlyMap<
  string,
  { copy: Copy; scope: string; queued?: boolean; landedAt?: number }
>;

/**
 * Hold `copies`, each under its key, until their reversal lands; `progress`
 * when it is already queued or landed.
 */
export function holdRestored<Copy>(
  restores: AttentionFeedRestores<Copy>,
  copies: readonly (readonly [string, Copy])[],
  scope: string,
  progress: { queued?: boolean; landedAt?: number } = {}
): AttentionFeedRestores<Copy> {
  const next = new Map(restores);
  for (const [key, copy] of copies) next.set(key, { copy, scope, ...progress });
  return next;
}

/** The reversal of these keys is queued for the pages. */
export function queueRestored<Copy>(
  restores: AttentionFeedRestores<Copy>,
  keys: readonly string[]
): AttentionFeedRestores<Copy> {
  if (!keys.some((key) => restores.has(key))) return restores;
  const next = new Map(restores);
  for (const key of keys) {
    const restore = next.get(key);
    if (restore) next.set(key, { ...restore, queued: true });
  }
  return next;
}

/**
 * The keys a change supersedes: those its reversal was queued before, and
 * which `supersedes` says the change takes away.
 */
export function supersededRestores<Copy>(
  restores: AttentionFeedRestores<Copy>,
  supersedes: (copy: Copy, key: string) => boolean
): string[] {
  return [...restores].flatMap(([key, { copy, queued, landedAt }]) =>
    (queued || landedAt !== undefined) && supersedes(copy, key) ? [key] : []
  );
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

/** Which restored keys show from their copy, and which keys it has seen. */
export type HeldRestores = {
  held: readonly string[];
  known: readonly string[];
};

export const NO_HELD_RESTORES: HeldRestores = { held: [], known: [] };

/**
 * The keys under `scope` to show from their copy: each whose reversal has
 * not landed, and a landed one until a page result after the landing
 * (`reads` counts them) lists it. A result from before can be a read that
 * lacks it, or one from before the done. A key `previous` released stays
 * released: from the listing on, the feed decides.
 */
export function heldRestoreKeys<Copy>(
  previous: HeldRestores,
  restores: AttentionFeedRestores<Copy>,
  scope: string,
  reads: number,
  listed: (key: string) => boolean
): HeldRestores {
  if (restores.size === 0) return NO_HELD_RESTORES;
  const held = [...restores].flatMap(
    ([key, { scope: heldUnder, landedAt }]) => {
      if (heldUnder !== scope) return [];
      if (landedAt === undefined) return [key];
      const holding =
        previous.held.includes(key) || !previous.known.includes(key);
      return holding && !(reads > landedAt && listed(key)) ? [key] : [];
    }
  );
  return { held, known: [...restores.keys()] };
}

const sameKeys = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((key, index) => key === b[index]);

/** Whether two answers of `heldRestoreKeys` are the same. */
export const sameHeldRestores = (a: HeldRestores, b: HeldRestores) =>
  sameKeys(a.held, b.held) && sameKeys(a.known, b.known);
