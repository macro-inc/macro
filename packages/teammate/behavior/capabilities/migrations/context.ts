import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import type { Base } from '../../context/index.ts';
import type { Ran } from '../../context/shell.ts';
import type { Repository } from '../heartbeat/repository.ts';
import { limits, settings } from './config.ts';
import type { Available } from './pending.ts';
import { type OwnerTelling, ownerTelling } from './tell.ts';

const runnerFile = 'runner.ts';
/** This package's root, from this file: `behavior/capabilities/migrations/`. */
const packageRoot = [import.meta.dir, '..', '..', '..'] as const;
/**
 * How Bun runs a migration: never installing anything, and with no
 * bunfig.toml, so the brain's preloads (which need its node_modules) don't
 * apply. A migration imports only `node:` modules.
 */
export const runnerFlags = ['--no-install', '--config=/dev/null'] as const;

/** What the migrations area works with. */
export type Migrations = {
  /** The brain's root, which a migration's `apply` is given. */
  readonly root: string;
  /** `.migrations/` in the brain: staged copies and the records of answers. */
  readonly directory: string;
  /** `.migrations/` in the runtime package: every migration this runtime carries. */
  readonly catalog: string;
  /** When each pending migration was raised and asked about (the memory bucket). */
  readonly notes: string;
  readonly repository: () => Repository;
  /** Runs a migration's `main.ts` on the brain, in a process of its own. */
  readonly run: (main: string) => Promise<Ran>;
  readonly lockWaitMs: number;
  /** Raises `migrationsAvailable`. */
  readonly raise: (available: Available) => void;
  /** DMs the owner what the agent decided on its own, one DM per batch. */
  readonly tell: OwnerTelling;
  /**
   * Records that the agent restarts onto an answer it committed, once
   * nothing runs (the heartbeat's `restartPending`). Undefined where nothing
   * supervises the agent; the answer then takes effect at its next start.
   */
  readonly restartPending:
    | ((landed: {
        readonly sha: string;
        readonly branch: string;
      }) => Promise<void>)
    | undefined;
};

/** The migrations area's context, and its source: the pending migrations, when some are due. */
export const migrationsContext = (
  base: Pick<
    Base,
    'config' | 'join' | 'shell' | 'sandbox' | 'state' | 'log' | 'trace'
  >,
  /** The agent's repository, as the heartbeat commits it. */
  repository: () => Repository,
  /** The heartbeat's `restartPending`, or undefined where nothing supervises the agent. */
  restartPending: Migrations['restartPending']
) => {
  const root = base.config.root;
  // Replayable: what is pending is worked out again on every boot.
  const available = channel<Available>('replayable');
  // Resolves once the event is handled; a push that fails is logged.
  const deliver = async (pending: Available): Promise<void> => {
    try {
      await available.push(pending);
    } catch (error) {
      await base.log.event(settings.log, { raise: String(error) });
    }
  };
  const migrations: Migrations = {
    root,
    directory: base.join(root, settings.folder),
    // The runtime's own folder, never the brain's: a runtime update brings
    // its migrations with it.
    catalog: base.join(...packageRoot, settings.folder),
    notes: base.join(base.state.memory(settings.owner), settings.notes),
    repository,
    // Under the agent's sandbox, from a cleared environment: the code gets
    // nothing but the brain.
    run: (main) =>
      base.shell.run(
        [
          ...base.sandbox,
          process.execPath,
          ...runnerFlags,
          base.join(import.meta.dir, runnerFile),
          main,
          root,
        ],
        { cwd: root, timeoutMs: limits.runTimeout }
      ),
    lockWaitMs: limits.lockWait,
    raise: (pending) => {
      // Handled by the agent's own process; the check doesn't wait on it.
      void deliver(pending);
    },
    tell: ownerTelling({
      outbox: base.join(base.state.run(settings.owner), settings.outbox),
      dm: (text) => repository().dm(text),
      trace: base.trace,
      failed: (error) => base.log.event(settings.log, { tell: String(error) }),
      afterMs: limits.tellAfter,
    }),
    restartPending,
  };
  return behavior()
    .decorate({ migrations })
    .source({ migrationsAvailable: available.source });
};

export type MigrationsArea = ContextOf<ReturnType<typeof migrationsContext>>;
