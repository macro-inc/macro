import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { Base } from '../../context/index.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';
import type { Ran } from '../../context/shell.ts';
import { directoryChanges } from '../../context/watch.ts';
import { requested } from '../../events/sources/migrations.ts';
import type { Repository } from '../heartbeat/repository.ts';
import { limits, settings } from './config.ts';
import { scan } from './scan.ts';

const runnerFile = 'runner.ts';
/**
 * How Bun runs a migration: never installing anything, and with no
 * bunfig.toml, so the brain's preloads (which need its node_modules) don't
 * apply. A migration imports only `node:` modules.
 */
export const runnerFlags = ['--no-install', '--config=/dev/null'] as const;

/** What the migrations area works with: the brain's folder of migrations, its repository, and a way to run a migration's code. */
export type Migrations = {
  /** The repository's root, which a migration's `apply` is given. */
  readonly root: string;
  /** `.migrations/` under it. */
  readonly directory: string;
  readonly repository: () => Repository;
  /** Runs a migration's `main.ts` on the repository, in a process of its own. */
  readonly run: (main: string) => Promise<Ran>;
  readonly lockWaitMs: number;
  /** Says "look again" whenever anything under `directory` changes. */
  readonly changes: AsyncIterable<void>;
};

/** The migrations area's context, and its source: each migration Macro requested. */
export const migrationsContext = (
  base: Pick<
    Base,
    'config' | 'disk' | 'join' | 'shell' | 'sandbox' | 'clock' | 'trace'
  >,
  /** The agent's repository, as the heartbeat commits it. */
  repository: () => Repository
) => {
  const root = base.config.root;
  const directory = base.join(root, settings.folder);
  const runner = base.join(import.meta.dir, runnerFile);
  const migrations: Migrations = {
    root,
    directory,
    repository,
    // Under the agent's sandbox, from a cleared environment: the code is
    // the brain's, and gets nothing but the brain.
    run: (main) =>
      base.shell.run(
        [...base.sandbox, process.execPath, ...runnerFlags, runner, main, root],
        { cwd: root, timeoutMs: limits.runTimeout }
      ),
    lockWaitMs: limits.lockWait,
    changes: directoryChanges(directory, { recursive: true }),
  };
  return (
    behavior()
      .decorate({ migrations })
      // Read only by the agent's own process (sources are lazy). Replayable:
      // the state is the repository's, rescanned on every boot.
      .source({
        migrationRequested: maintenanceSource(
          source(
            requested({
              scan: () =>
                scan({ disk: base.disk, join: base.join, migrations }),
              changes: migrations.changes,
            })
          ),
          'replayable'
        ),
      })
  );
};

export type MigrationsArea = ContextOf<ReturnType<typeof migrationsContext>>;
