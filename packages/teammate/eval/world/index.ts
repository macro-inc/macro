/**
 * One eval run's world: the fixture's Macro (faked, see `FAKED`), the
 * teammate's real browser functions on a real Chromium, and code mode over
 * all of it, as the agent's `RunCapabilityScript` and `DescribeCapabilities`
 * use it. Scripts run in this process, with a time limit.
 */
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import type { CodeMode, Execute } from '@macro-inc/muppet/core/code';
import { codeMode } from '@macro-inc/muppet/core/code';
import { withTab } from '@macro-inc/muppet/utilities/browser';
import { checker, loader } from '@macro-inc/muppet/utilities/scripts';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import typescript from 'typescript';
import type { Trace } from '../../behavior/agent/claude.ts';
import { driverPorts } from '../../behavior/capabilities/browser/driver.ts';
import { browserModule } from '../../behavior/capabilities/browser/index.ts';
import { captchaModule } from './captcha.ts';
import { chatModule } from './chat.ts';
import { heartbeatModule } from './repository.ts';
import { identityModule, laterModule, peopleModule } from './self.ts';
import type { Seed, World, WorldContext } from './state.ts';

/** The package's root, whose tsconfig scripts are checked with. */
const packageRoot = join(import.meta.dir, '..', '..');
/** Scripts are written inside the package, so they resolve its packages. */
const scriptsDirectory = join(packageRoot, 'eval', '.scripts');
const scriptFile = join(import.meta.dir, 'script.ts');

/** Which capabilities are stand-ins and which are the teammate's own code, for the results doc. */
export const FAKED = {
  faked: ['chat', 'later', 'people', 'identity', 'heartbeat', 'captcha'],
  real: ['browser'],
} as const;

const catalog = {
  chat: chatModule,
  later: laterModule,
  people: peopleModule,
  identity: identityModule,
  heartbeat: heartbeatModule,
  browser: browserModule,
  captcha: captchaModule,
};

let shared: ReturnType<typeof checker> | undefined;
const check = () => {
  shared ??= checker({
    typescript,
    config: join(packageRoot, 'tsconfig.json'),
  });
  return shared;
};

const clock: Clock = {
  now: () => Temporal.Now.instant(),
  sleep: (milliseconds) => Bun.sleep(milliseconds),
};

/** A script's run, stopped at `timeoutMs` like the agent's own (`scriptTimeoutMs`). */
const limited =
  (run: Execute, timeoutMs: number): Execute =>
  async (source, options) => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<Awaited<ReturnType<Execute>>>((resolve) => {
      timer = setTimeout(
        () =>
          resolve({
            kind: 'failed',
            error: `the script was stopped after ${timeoutMs}ms`,
            logs: '',
          }),
        timeoutMs
      );
    });
    try {
      return await Promise.race([run(source, options), late]);
    } finally {
      clearTimeout(timer);
    }
  };

export type Built = {
  readonly world: World;
  readonly code: CodeMode;
  readonly context: WorldContext;
};

/** The world for one run, over the agent's checkout at `root`, with its browser at `endpoint`. */
export const world = ({
  seed,
  root,
  runDirectory,
  endpoint,
  trace,
  scriptTimeoutMs,
}: {
  readonly seed: Seed;
  readonly root: string;
  readonly runDirectory: string;
  readonly endpoint: string;
  readonly trace: Trace;
  readonly scriptTimeoutMs: number;
}): Built => {
  let counter = 0;
  const made: World = {
    seed,
    root,
    effects: [],
    id: () => {
      counter += 1;
      return `eval-${counter}`;
    },
  };
  const screenDriver = join(runDirectory, 'screen-driver');
  const solverLease = join(runDirectory, 'solver-lease.json');
  const context: WorldContext = {
    world: made,
    browser: {
      config: {
        endpoint,
        screenshots: join(runDirectory, 'screenshots'),
        screenDriver,
        solverLease,
      },
      withTab: (use) => withTab(endpoint, use),
      driving: driverPorts({
        advisory: screenDriver,
        lease: solverLease,
        now: () => Date.now(),
      }),
    },
    trace,
    join: (...parts) => join(...parts),
    clock,
  };
  const load = loader({
    directory: scriptsDirectory,
    script: { file: scriptFile, name: 'Script' },
    check: async (files) => check().check(files),
    id: () => crypto.randomUUID(),
    write: async (path, text) => {
      await Bun.write(path, text);
    },
    remove: (path) => rm(path, { force: true }),
    load: (path) => import(path),
  });
  const built = codeMode(catalog, context, {
    load,
    signatures: async (file, names) => check().signatures(file, names),
    script: { file: scriptFile, name: 'Script' },
  });
  return {
    world: made,
    context,
    code: { ...built, execute: limited(built.execute, scriptTimeoutMs) },
  };
};
