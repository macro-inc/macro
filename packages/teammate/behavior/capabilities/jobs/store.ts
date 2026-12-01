/**
 * The job digests on disk: `state/jobs/<id>.json`, committed with the rest
 * of the agent's repository. Any process may change a digest (a script's
 * `doLater` creates one, its `reportProgress` adds a report, the agent's own
 * process claims and ends runs), so every change is a read, change, write
 * under the job's lock: a lock other processes respect, which the system
 * drops if its holder dies. A digest that doesn't parse is reported, never
 * rewritten: it is the record of someone's work.
 */
import type { Disk } from '../../context/disk.ts';
import type { Held } from '../heartbeat/repository.ts';
import { Digest, safeId } from './digest.ts';

/** A lock other processes respect (the heartbeat's flock). */
export type Lock = (file: string, waitMs: number) => Promise<Held | undefined>;

const extension = '.json';
const lockExtension = '.lock';
/** How long a change waits for a job's lock before giving up. */
export const lockWaitMs = 30_000;

export type Listing = {
  readonly digests: readonly Digest[];
  /** Files that aren't digests this version can read, by job id. */
  readonly invalid: readonly string[];
};

export type JobStore = ReturnType<typeof jobStore>;

export const jobStore = ({
  disk,
  join,
  directory,
  locks,
  lock,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'list'>;
  readonly join: (...parts: readonly string[]) => string;
  /** Where the digests are: committed. */
  readonly directory: string;
  /** Where their locks are: never committed. */
  readonly locks: string;
  readonly lock: Lock;
}) => {
  const file = (id: string): string => {
    if (!safeId(id)) throw new Error(`jobId: not a job id: ${id}`);
    return join(directory, `${id}${extension}`);
  };
  const parse = (text: string | undefined): Digest | undefined => {
    if (text === undefined || text.trim() === '') return undefined;
    try {
      const parsed = Digest.safeParse(JSON.parse(text));
      return parsed.success ? parsed.data : undefined;
    } catch {
      return undefined;
    }
  };
  const read = async (id: string): Promise<Digest | undefined> => {
    const digest = parse(await disk.read(file(id)));
    return digest?.id === id ? digest : undefined;
  };
  const write = (digest: Digest): Promise<void> =>
    disk.write(file(digest.id), `${JSON.stringify(digest, null, 2)}\n`);

  return {
    read,
    /** Every digest, and the ids of files that aren't readable digests. */
    list: async (): Promise<Listing> => {
      const ids = (await disk.list(directory))
        .filter((name) => name.endsWith(extension))
        .map((name) => name.slice(0, -extension.length))
        .filter(safeId);
      const read_ = await Promise.all(
        ids.map(async (id) => {
          const digest = await read(id);
          // A file whose digest names another job (renamed or edited by
          // hand) is not that job: it is listed as unreadable, never run.
          return { id, digest: digest?.id === id ? digest : undefined };
        })
      );
      return {
        digests: read_.flatMap(({ digest }) =>
          digest === undefined ? [] : [digest]
        ),
        invalid: read_.flatMap(({ id, digest }) =>
          digest === undefined ? [id] : []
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
        const before = await read(id);
        const after = change(before);
        if (after !== undefined && after !== before) await write(after);
        return after ?? before;
      } finally {
        held.release();
      }
    },
  };
};
