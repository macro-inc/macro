import type { StatePaths } from '@macro-inc/muppet/core/state';

/**
 * Where the agent records anything. Everything is under one state directory, in
 * one of four buckets, and the bucket is the rule for whether git keeps it:
 * a path says whether it survives, so nothing new is committed by accident.
 *
 * - memory: committed. What the agent knows, and its own durable records.
 * - private: committed, beside memory: people, their messages, screenshots.
 *   Kept apart so it can move to another store later.
 * - run: never committed, volatile. Queues, cursors, locks, per-run records.
 * - log: never committed. Logs and recordings, pruned.
 * - jobs: committed. The library's own records about jobs (the wakes
 *   digest) and a tests digest (`tests/<day>.jsonl`,
 *   `capabilities/jobs/tests.ts`) of each check land ran. Only the library
 *   writes it; it has no owners.
 *
 * The jobs themselves are not state: each is a page of its own,
 * `.jobs/<id>.md` at the top of the repository (`capabilities/jobs/file.ts`),
 * which Macro indexes for the owner's dashboard.
 *
 * Each capability or area has its own directory in each bucket, which only
 * it writes. `capability` is its memory directory, and `shared` is the
 * memory any of them may use: notes, asks, and the like.
 */
export type State = StatePaths & {
  readonly memory: (owner: string) => string;
  readonly private: (owner: string) => string;
  readonly run: (owner: string) => string;
  readonly log: (owner: string) => string;
  /** A file in the shared memory, e.g. `notes.md`. */
  readonly sharedFile: (name: string) => string;
  /** The library's records about jobs (`state/jobs`): the wakes digest. */
  readonly jobs: string;
  /** The jobs, one file each: `.jobs/` at the top of the repository. */
  readonly jobFiles: string;
};

export const buckets = {
  memory: { committed: true },
  private: { committed: true },
  run: { committed: false },
  log: { committed: false },
  jobs: { committed: true },
} as const;

export type Bucket = keyof typeof buckets;

const stateDirectory = 'state';
const sharedDirectory = 'shared';
const jobsDirectory = 'jobs';
const jobFilesDirectory = '.jobs';

export const state = ({
  root,
  join,
}: {
  readonly root: string;
  readonly join: (...parts: readonly string[]) => string;
}): State => {
  const bucket = (name: Bucket) => (owner: string) =>
    join(root, stateDirectory, name, owner);
  const memory = bucket('memory');
  return {
    shared: memory(sharedDirectory),
    sharedFile: (name) => join(memory(sharedDirectory), name),
    capability: memory,
    memory,
    private: bucket('private'),
    run: bucket('run'),
    log: bucket('log'),
    jobs: join(root, stateDirectory, jobsDirectory),
    jobFiles: join(root, jobFilesDirectory),
  };
};
