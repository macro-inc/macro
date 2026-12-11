import { type ChildProcess, spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';

/** flagPig's default port, `SERVER_HOSTS.flagpig` without a stack. */
const STANDALONE_PORT = 8486;

const REPO_ROOT = fileURLToPath(new URL('../../../', import.meta.url));

/**
 * Whether this dev server reads flags from a flagPig it must run itself: the
 * build reads flagPig (`VITE_FEATURE_FLAGS_SOURCE=flagpig`) and no local stack
 * started it. A stack (`just run_local`, `just stack up`) runs its own
 * flagPig and sets `MACRO_LOCAL_BACKEND_PROXY` on the Vite it starts.
 */
export function runsStandaloneFlagPig(
  env: Record<string, string | undefined>
): boolean {
  return (
    env.VITE_FEATURE_FLAGS_SOURCE === 'flagpig' && !env.MACRO_LOCAL_BACKEND_PROXY
  );
}

async function answers(port: number): Promise<boolean> {
  try {
    const response = await fetch(`http://localhost:${port}/api/status`, {
      signal: AbortSignal.timeout(1_000),
    });
    return response.ok;
  } catch {
    return false;
  }
}

/** The flagPig this process started, kept on `globalThis` so it survives
 * Vite re-importing its config (and this plugin) on a restart. */
const OWNED = Symbol.for('macro.standaloneFlagPig');

type Owned = { child?: ChildProcess };

/**
 * This process's flagPig slot. The first call also registers the one exit
 * hook that stops it, so Vite restarts don't pile up `exit` listeners.
 */
function owned(): Owned {
  const global = globalThis as typeof globalThis & { [OWNED]?: Owned };
  let slot = global[OWNED];
  if (!slot) {
    const created: Owned = {};
    process.once('exit', () => created.child?.kill('SIGTERM'));
    global[OWNED] = created;
    slot = created;
  }
  return slot;
}

/**
 * The dev server on its own (`VITE_FEATURE_FLAGS_SOURCE=flagpig
 * VITE_LOCAL_SERVERS=flagpig bun run dev`) starts flagPig beside it as a
 * plain bun process on :8486, with its state in
 * `infra/local/generated/.standalone/flagpig.json`, and stops it when the dev
 * server closes. No container, no stack.
 *
 * The first dev server owns flagPig: a second one finds it answering on :8486
 * and uses it as is, and when the first closes, flagPig goes with it and the
 * second reads every flag off until it restarts (and starts its own).
 */
export function standaloneFlagPig(
  env: Record<string, string | undefined> = process.env
): Plugin {
  const slot = owned();
  const stop = () => {
    slot.child?.kill('SIGTERM');
    slot.child = undefined;
  };

  return {
    name: 'standalone-flagpig',
    apply: (_config, { command, isPreview }) =>
      command === 'serve' && !isPreview && runsStandaloneFlagPig(env),
    async configureServer(server) {
      // A browser suite's fake flagPig answers on the dev server itself.
      if (server.config.plugins.some(({ name }) => name === 'fake-flagpig'))
        return;
      if (await answers(STANDALONE_PORT)) return;

      const stateDir = `${REPO_ROOT}infra/local/generated/.standalone`;
      mkdirSync(stateDir, { recursive: true });
      const child = spawn(
        'bun',
        [`${REPO_ROOT}tooling/flagpig/src/main.ts`],
        {
          env: {
            ...process.env,
            PORT: String(STANDALONE_PORT),
            FLAGPIG_STATE: `${stateDir}/flagpig.json`,
          },
          stdio: ['ignore', 'inherit', 'inherit'],
        }
      );
      slot.child = child;
      child.on('error', (error) => {
        server.config.logger.error(
          `flagpig: could not start bun (${error.message}); flags read off`
        );
      });
      server.httpServer?.on('close', stop);
    },
  };
}
