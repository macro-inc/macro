/**
 * Migrations Macro asked for. Macro commits a migration's folder to the
 * brain's main with `status: requested`; the heartbeat's pull brings it into
 * the work tree, and this sees it. It scans on its first read (every boot)
 * and again on any change under `.migrations/`, and yields each request once
 * per process: a reminder, which writes a new `requested_at`, yields it again.
 */
import type { Found } from '../../capabilities/migrations/scan.ts';

/** A migration waiting for the agent's answer. */
export type Requested = {
  readonly number: number;
  readonly title: string;
  readonly why: string;
  /** The migration's folder, absolute. */
  readonly path: string;
  readonly askOwner: boolean;
  readonly touches: readonly string[];
};

export const requested = ({
  scan,
  changes,
}: {
  readonly scan: () => Promise<readonly Found[]>;
  readonly changes: AsyncIterable<void>;
}): AsyncIterable<Requested> => ({
  async *[Symbol.asyncIterator]() {
    const seen = new Set<string>();
    const watched = changes[Symbol.asyncIterator]();
    // Asked before the first scan, so the watch is on before anything is read.
    let changed = watched.next();
    for (;;) {
      // A scan that fails (the disk, say) finds nothing; the next change scans again.
      const found = await scan().catch((): readonly Found[] => []);
      for (const one of found) {
        if (one.kind !== 'valid' || one.manifest.status !== 'requested')
          continue;
        const { manifest } = one;
        const key = `${manifest.number}@${manifest.requestedAt ?? ''}`;
        if (seen.has(key)) continue;
        seen.add(key);
        yield {
          number: manifest.number,
          title: manifest.title,
          why: manifest.why,
          path: one.path,
          askOwner: manifest.askOwner,
          touches: manifest.touches,
        };
      }
      await changed;
      changed = watched.next();
    }
  },
});
