/**
 * The heartbeat's own settings: every name, place and limit it uses, so
 * nothing else in the area holds a path or an id of its own.
 */
import type { State } from '../../context/state.ts';

/** The owner of the heartbeat's state directories. */
export const owner = 'heartbeat';

/** The streams the heartbeat logs to, read back with `clockReport`. */
export const logs = { heartbeat: 'heartbeat', schedules: 'schedules' } as const;

/**
 * What the library commits by itself: only the paths it writes. Everything
 * else in the repository (the agent's notes and shared memory, `AGENT.md`,
 * its code and skills) is the agent's, committed only by the agent with
 * git's `commit`.
 */
export const libraryPaths = {
  /** The library's own: jobs, the job digests and wakes, each area's own memory and private records, and the brain migrations it staged or answered. */
  owned: [
    '.jobs/',
    'state/jobs/',
    'state/memory/',
    'state/private/',
    '.migrations/',
  ],
  /** Inside those, the agent's own: its notes and shared memory. */
  agents: ['state/memory/shared/'],
} as const;

export const settings = {
  /** Where the agent's own repository is pulled from and pushed to, and the only branch that is. */
  remote: 'origin',
  main: 'main',
  /** With GitHub, the CI job that must have passed on a commit for it to land. */
  checkJob: 'check',
  /** The script that must pass on a commit for it to land. */
  checkScript: 'check',
  /** Where checks and rebases get their worktrees, inside the repository so they resolve its packages. */
  worktrees: '.worktrees',
  /** The programs the heartbeat runs. */
  git: 'git',
  gh: 'gh',
  bun: 'bun',
} as const;

/** How long things may take, in milliseconds. */
export const limits = {
  /** How long a land's check may take to lay its checkout's patches. */
  patches: 120_000,
  /** A commit waits this long for the git lock, then leaves its change for the next commit. */
  commitLockWait: 60_000,
  landLockWait: 30 * 60_000,
  ciTimeout: 15 * 60_000,
  ciPoll: 10_000,
  mergedTimeout: 30_000,
  mergedPoll: 3_000,
  gh: 30_000,
  lockPoll: 100,
  /** How long the restart file's lock is waited for; after that the file is read and written anyway. */
  restartLockWait: 30_000,
} as const;

/** When the agent restarts onto code that landed (`idle-restart.ts`). */
export const restartLimits = {
  /** No restart within this long of the last one. */
  guard: Temporal.Duration.from({ minutes: 10 }),
  /** Then restart even if something still runs, so a wake that never ends can't keep the old code. */
  maxWait: Temporal.Duration.from({ minutes: 30 }),
} as const;

const cursorFile = 'tick.json';
const snapshotFile = 'snapshot.md';
const gitLockFile = 'git.lock';
const conflictFile = 'conflict';
const mergesFile = 'merges.md';
const notesFile = 'notes.md';
const watchesFile = 'watches.json';
const checksFile = 'checks.json';
const restartFile = 'restart.json';
const restartLockFile = 'restart.lock';

/** Every file the heartbeat reads or writes, or names in a prompt. */
export const paths = ({
  state,
  join,
}: {
  readonly state: State;
  readonly join: (...parts: readonly string[]) => string;
}) => ({
  /** The last tick that woke the agent: the snapshot's hash, and when it ran. */
  cursor: join(state.run(owner), cursorFile),
  /** The snapshot of the last tick that woke the agent, to diff the next against. */
  snapshot: join(state.run(owner), snapshotFile),
  /** Held by anything that commits, lands or compares with the remote. */
  gitLock: join(state.run(owner), gitLockFile),
  /** When the heartbeat first saw each watch (a wait for a file), by schedule name. */
  watches: join(state.run(owner), watchesFile),
  /** When each stuck check was decided, for its limits: the last two days. */
  checks: join(state.run(owner), checksFile),
  /** A landing not restarted onto yet, and when a restart was last asked for. */
  restart: join(state.run(owner), restartFile),
  /** Held while the restart file is read and written. */
  restartLock: join(state.run(owner), restartLockFile),
  /** Holds the remote SHA a pull conflicted on, once the owner was told. */
  conflict: join(state.run(owner), conflictFile),
  /** The merge log: one row per merged PR or landing. */
  merges: join(state.memory(owner), mergesFile),
  /** The agent's notes from one wake to the next. */
  notes: state.sharedFile(notesFile),
});

export type Paths = ReturnType<typeof paths>;
