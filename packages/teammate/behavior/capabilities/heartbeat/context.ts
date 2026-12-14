/**
 * What the heartbeat adds to the agent's context: its paths, and the few
 * things it needs from the machine that the base context doesn't have (a
 * lock other processes respect, a directory listing that says what is a
 * directory, a hash, a scratch directory).
 */

import { dlopen, FFIType } from 'bun:ffi';
import { closeSync, mkdirSync, openSync } from 'node:fs';
import { mkdir, mkdtemp, readdir, rm, stat } from 'node:fs/promises';
import { dirname, join as joinPath } from 'node:path';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import type { Bucket } from '../../context/state.ts';
import { limits, owner, type Paths, paths, settings } from './config.ts';
import type { Entry, Rule, Tree } from './prune.ts';
import { remoteHandler, routeName, scriptGit } from './remote.ts';
import { agentGit, type Git, type Held } from './repository.ts';
import type { StuckCheck } from './stuck.ts';

/** What other areas hand the heartbeat when the behavior is composed. */
export type Extras = {
  /**
   * What the tick watches. Each returns a section of the snapshot (a
   * `## Heading` and lines, with nothing in it that changes on its own), or
   * empty when there is nothing to say. A change in one wakes the agent.
   */
  readonly sections?: readonly (() => Promise<string>)[];
  /** What else to prune: an area with per-run files, histories or day files to fold of its own adds a rule for them. */
  readonly prune?: readonly Rule[];
  /**
   * Restarts the agent onto code that landed (`restarter` in `restart.ts`).
   * Only a supervised agent has one; without it, landed code takes effect
   * when the agent is next started.
   */
  readonly restart?: () => Promise<void>;
  /**
   * What a restart would cut off: each says, in a few words, what of its
   * area is running (wakes, a call), or undefined when nothing is. The
   * restart onto landed code waits for all of them (`idle-restart.ts`).
   */
  readonly busy?: readonly (() => Promise<string | undefined>)[];
};

/** A lock that other processes respect, and that the system drops if its holder dies. */
export type Lock = (file: string, waitMs: number) => Promise<Held | undefined>;

const exclusive = 2;
const nonBlocking = 4;
const libc = 'libc.so.6';
const scratchPrefix = 'agent-heartbeat-';

/**
 * flock(2): commits come from the library's committer in the running
 * agent and from the agent's own git calls and landings in its scripts, so
 * the lock has to hold across processes, and a holder that crashes must not leave it taken.
 */
const flockLock = (sleep: (milliseconds: number) => Promise<void>): Lock => {
  let flock: ((descriptor: number, operation: number) => number) | undefined;
  return async (file, waitMs) => {
    flock ??= dlopen(libc, {
      flock: { args: [FFIType.i32, FFIType.i32], returns: FFIType.i32 },
    }).symbols.flock;
    mkdirSync(dirname(file), { recursive: true });
    const descriptor = openSync(file, 'w');
    for (let waited = 0; flock(descriptor, exclusive | nonBlocking) !== 0; ) {
      if (waited >= waitMs) {
        closeSync(descriptor);
        return undefined;
      }
      await sleep(limits.lockPoll);
      waited += limits.lockPoll;
    }
    let held = true;
    return {
      release: () => {
        if (held) closeSync(descriptor);
        held = false;
      },
    };
  };
};

const tree: Tree = {
  entries: async (directory) => {
    const names = await readdir(directory).catch((): string[] => []);
    const entries = await Promise.all(
      names.sort().map(async (name): Promise<readonly Entry[]> => {
        const stats = await stat(joinPath(directory, name)).catch(
          () => undefined
        );
        return stats === undefined
          ? []
          : [
              {
                name,
                directory: stats.isDirectory(),
                modified: Temporal.Instant.fromEpochMilliseconds(
                  Math.round(stats.mtimeMs)
                ),
              },
            ];
      })
    );
    return entries.flat();
  },
};

/**
 * Git in the live checkout, as the agent: its identity from its settings,
 * never git config. In a script's process, what reaches the remote goes to
 * the agent's process (`remote.ts`): only that one can read the
 * credentials the remote takes.
 */
export const gitOf = (base: Base): Git => {
  const local = agentGit(base);
  const side = base.side;
  if (side.kind === 'script')
    return scriptGit({
      local,
      relay: base.relay,
      keyHeader,
      send: (request) => fetch(request),
      trace: base.trace,
    });
  side.serve(
    routeName,
    remoteHandler({
      git: local,
      remote: settings.remote,
      main: settings.main,
      trace: base.trace,
    })
  );
  return local;
};

/** HEAD's SHA, or undefined when git can't say. */
const headOf = async (git: Git): Promise<string | undefined> => {
  try {
    const parsed = await git(['rev-parse', '--verify', '-q', 'HEAD']);
    return parsed.code === 0 ? parsed.stdout.trim() : undefined;
  } catch {
    return undefined;
  }
};

export type HeartbeatPorts = {
  /** Git in the live checkout, as the agent (`gitOf`). */
  readonly git: Git;
  readonly paths: Paths;
  /** The state directory and its buckets. */
  readonly stateRoot: string;
  readonly buckets: Readonly<Record<Bucket, string>>;
  readonly lock: Lock;
  readonly tree: Tree;
  /** sha256 of a text, as hex. */
  readonly digest: (text: string) => string;
  /** A fresh empty directory under `.worktrees/`, for a worktree to check or rebase in. */
  readonly scratch: {
    readonly make: () => Promise<string>;
    readonly remove: (path: string) => Promise<void>;
  };
  readonly sections: readonly (() => Promise<string>)[];
  readonly prune: readonly Rule[];
  readonly restart: (() => Promise<void>) | undefined;
  readonly busy: readonly (() => Promise<string | undefined>)[];
  /** When this process started: a landing before it is already running. */
  readonly startedAt: Temporal.Instant;
  /**
   * The HEAD this process booted on, read as it starts: in the agent's
   * supervised process, the launcher's `boot-head`, written just before
   * it started this one. Undefined elsewhere, or when HEAD can't be read.
   */
  readonly booted: Promise<string | undefined>;
  /** The last reason a pending restart waited, so a wait is logged once. */
  readonly restartSaid: Map<'wait', string>;
  /** Why the tick that is running now woke the agent. Undefined between ticks. */
  readonly awake: Map<'reason', string>;
};

export const heartbeatContext = (base: Base, extras: Extras = {}) => {
  const { state, clock, join, config } = base;
  const worktrees = join(config.root, settings.worktrees);
  const memory = dirname(state.memory(owner));
  const buckets: Readonly<Record<Bucket, string>> = {
    memory,
    private: dirname(state.private(owner)),
    run: dirname(state.run(owner)),
    log: dirname(state.log(owner)),
    jobs: state.jobs,
  };
  // The checks a tick decided on: a source of their own, so each wakes as
  // its own event, with its own short profile.
  const checks = channel<StuckCheck>('dependent');
  const git = gitOf(base);
  return behavior<Base>()
    .decorate({
      stuckChecks: { push: checks.push },
      heartbeat: {
        /** Git in the live checkout, as the agent (`gitOf`). */
        git,
        paths: paths({ state, join }),
        /** The state directory and its buckets. */
        stateRoot: dirname(memory),
        buckets,
        lock: flockLock(clock.sleep),
        tree,
        /** sha256 of a text, as hex. */
        digest: (text: string): string =>
          new Bun.CryptoHasher('sha256').update(text).digest('hex'),
        /** A fresh empty directory under `.worktrees/`, for a worktree to check or rebase in. */
        scratch: {
          make: async () => {
            await mkdir(worktrees, { recursive: true });
            return mkdtemp(joinPath(worktrees, scratchPrefix));
          },
          remove: (path: string) => rm(path, { recursive: true, force: true }),
        },
        sections: extras.sections ?? [],
        prune: extras.prune ?? [],
        restart: extras.restart,
        busy: extras.busy ?? [],
        /** When this process started: a landing before it is already running. */
        startedAt: clock.now(),
        /**
         * The HEAD this process booted on, read as it starts: in the agent's
         * supervised process, the launcher's `boot-head`, written just before
         * it started this one. Undefined elsewhere, or when HEAD can't be read.
         */
        booted:
          base.side.kind === 'agent' && extras.restart !== undefined
            ? headOf(git)
            : Promise.resolve(undefined),
        /** The last reason a pending restart waited, so a wait is logged once. */
        restartSaid: new Map<'wait', string>(),
        /** Why the tick that is running now woke the agent. Undefined between ticks. */
        awake: new Map<'reason', string>(),
      },
    })
    .source({ stuckChecks: checks.source });
};

export type HeartbeatContext = ContextOf<ReturnType<typeof heartbeatContext>>;
