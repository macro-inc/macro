/**
 * The jobs on disk: `.jobs/<id>.md` (`file.ts`), committed with the rest
 * of the agent's repository. Any process may change a digest (a script's
 * `doLater` creates one, its `reportProgress` adds a report, the agent's own
 * process claims and ends runs), so every change is a read, change, write
 * under the job's lock: a lock other processes respect, which the system
 * drops if its holder dies. A digest that doesn't parse is reported, never
 * rewritten: it is the record of someone's work.
 */
import type { Disk } from '../../context/disk.ts';
import type { Held } from '../heartbeat/repository.ts';
import { type Digest, safeId } from './digest.ts';
import { fromFile, toFile } from './file.ts';

/** A lock other processes respect (the heartbeat's flock). */
export type Lock = (file: string, waitMs: number) => Promise<Held | undefined>;

const extension = '.md';
const lockExtension = '.lock';
/** How long a change waits for a job's lock before giving up. */
export const lockWaitMs = 30_000;

/** A job file that holds no job this version can read, and why. */
export type Invalid = { readonly id: string; readonly error: string };

export type Listing = {
  readonly digests: readonly Digest[];
  /** Files that aren't jobs this version can read. */
  readonly invalid: readonly Invalid[];
};

export type JobStore = {
  readonly read: (id: string) => Promise<Digest | undefined>;
  /** Every job, and the files that hold none (and why). */
  readonly list: () => Promise<Listing>;
  /**
   * Changes one job under its lock: `change` gets the digest as it is
   * now (undefined if there is none) and returns the next one, or
   * undefined to leave it. Throws if the lock stays busy, or if `change`
   * does.
   */
  readonly change: (
    id: string,
    change: (digest: Digest | undefined) => Digest | undefined
  ) => Promise<Digest | undefined>;
};

export const jobStore = ({
  disk,
  join,
  directory,
  locks,
  lock,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'list'>;
  readonly join: (...parts: readonly string[]) => string;
  /** Where the jobs are: `.jobs/`, committed. */
  readonly directory: string;
  /** Where their locks are: never committed. */
  readonly locks: string;
  readonly lock: Lock;
}): JobStore => {
  const file = (id: string): string => {
    if (!safeId(id)) throw new Error(`jobId: not a job id: ${id}`);
    return join(directory, `${id}${extension}`);
  };
  /** The job in a file, nothing if there is no file, or why it holds none. */
  const load = async (
    id: string
  ): Promise<
    | { readonly kind: 'ok'; readonly digest: Digest }
    | { readonly kind: 'missing' }
    | { readonly kind: 'invalid'; readonly error: string }
  > => {
    const text = await disk.read(file(id));
    if (text === undefined || text.trim() === '') return { kind: 'missing' };
    return fromFile(text, id);
  };
  const read = async (id: string): Promise<Digest | undefined> => {
    const loaded = await load(id);
    return loaded.kind === 'ok' ? loaded.digest : undefined;
  };
  const write = (digest: Digest): Promise<void> =>
    disk.write(file(digest.id), toFile(digest));
  const ids = async (where: string, ending: string): Promise<string[]> =>
    (await disk.list(where))
      .filter((name) => name.endsWith(ending))
      .map((name) => name.slice(0, -ending.length))
      .filter(safeId);

  return {
    read,
    /** Every job, and the files that hold none (and why). */
    list: async (): Promise<Listing> => {
      const loaded = await Promise.all(
        (await ids(directory, extension)).map(async (id) => ({
          id,
          loaded: await load(id),
        }))
      );
      return {
        digests: loaded.flatMap(({ loaded }) =>
          loaded.kind === 'ok' ? [loaded.digest] : []
        ),
        invalid: loaded.flatMap(({ id, loaded }) =>
          loaded.kind === 'invalid' ? [{ id, error: loaded.error }] : []
        ),
      };
    },
    /**
     * Changes one job under its lock: `change` gets the digest as it is
     * now (undefined if there is none) and returns the next one, or
     * undefined to leave it. Throws if the lock stays busy, or if `change`
     * does.
     */
    change: async (
      id: string,
      change: (digest: Digest | undefined) => Digest | undefined
    ): Promise<Digest | undefined> => {
      const held = await lock(join(locks, `${id}${lockExtension}`), lockWaitMs);
      if (held === undefined)
        throw new Error(`job ${id}: its lock stayed busy`);
      try {
        const loaded = await load(id);
        // A file that holds no job is someone's record: reported, never overwritten.
        if (loaded.kind === 'invalid')
          throw new Error(`job ${id}: its file can't be read: ${loaded.error}`);
        const before = loaded.kind === 'ok' ? loaded.digest : undefined;
        const after = change(before);
        if (after !== undefined && after !== before) await write(after);
        return after ?? before;
      } finally {
        held.release();
      }
    },
  };
};
