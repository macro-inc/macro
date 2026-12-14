/**
 * One eval run's world: the fixture's Macro (stand-ins, see `FAKED`), the
 * teammate's real browser functions on a real Chromium, and code mode over
 * all of it, as the agent's `RunCapabilityScript` and `DescribeCapabilities`
 * use it. Like the agent's own, each script runs in a process of its own
 * (`exec.ts`), in the agent's checkout, with the agent's environment and a
 * time limit; the run's processes share the world through its files.
 */
import { appendFile, rm } from 'node:fs/promises';
import { join } from 'node:path';
import type { Module } from '@macro-inc/muppet/core/capability';
import {
  type CodeMode,
  codeMode,
  type Execute,
  inSubprocess,
} from '@macro-inc/muppet/core/code';
import { withTab } from '@macro-inc/muppet/utilities/browser';
import { checker, loader } from '@macro-inc/muppet/utilities/scripts';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import typescript from 'typescript';
import type { Trace } from '../../behavior/agent/trace.ts';
import { aboutModule as realAbout } from '../../behavior/capabilities/about/index.ts';
import {
  bridgeClient,
  bridgeHandler,
  fillSecretClient,
  saveClient,
} from '../../behavior/capabilities/browser/bridge.ts';
import { step } from '../../behavior/capabilities/browser/browse.ts';
import { unmarked } from '../../behavior/capabilities/browser/busy.ts';
import type { BrowserConfig } from '../../behavior/capabilities/browser/config.ts';
import { connectTo } from '../../behavior/capabilities/browser/context.ts';
import {
  driverPorts,
  refusal,
} from '../../behavior/capabilities/browser/driver.ts';
import { browserModule } from '../../behavior/capabilities/browser/index.ts';
import { browserSession } from '../../behavior/capabilities/browser/session.ts';
import { captchaModule as realCaptcha } from '../../behavior/capabilities/captcha/index.ts';
import { chatModule as realChat } from '../../behavior/capabilities/chat/index.ts';
import { gitModule as realGit } from '../../behavior/capabilities/git/index.ts';
import { heartbeatModule as realHeartbeat } from '../../behavior/capabilities/heartbeat/index.ts';
import { identityModule as realIdentity } from '../../behavior/capabilities/identity/index.ts';
import { laterModule as realLater } from '../../behavior/capabilities/later/index.ts';
import { mailboxModule as realMailbox } from '../../behavior/capabilities/mailbox/index.ts';
import { peopleModule as realPeople } from '../../behavior/capabilities/people/index.ts';
import { defaultSettings } from '../../behavior/capabilities/settings/registry.ts';
import { keyHeader } from '../../behavior/context/relay.ts';
import { aboutModule } from './about.ts';
import { captchaModule } from './captcha.ts';
import { chatModule } from './chat.ts';
import { mailboxModule } from './mailbox.ts';
import { gitModule, heartbeatModule } from './repository.ts';
import { identityModule, laterModule, peopleModule } from './self.ts';
import {
  makeWorld,
  type Seed,
  type World,
  type WorldContext,
} from './state.ts';

/** The package's root, whose tsconfig scripts are checked with. */
const packageRoot = join(import.meta.dir, '..', '..');
/** Scripts are written inside the package, so they resolve its packages. */
const scriptsDirectory = join(packageRoot, 'eval', '.scripts');
/** The world's `Script` type, which every script's `main` is held to. */
export const script = {
  file: join(import.meta.dir, 'script.ts'),
  name: 'Script',
};
const execFile = join(import.meta.dir, 'exec.ts');

/** Each stand-in with the real module it stands in for. */
const standIns: readonly (readonly [Module, Module])[] = [
  [chatModule, realChat],
  [laterModule, realLater],
  [peopleModule, realPeople],
  [identityModule, realIdentity],
  [heartbeatModule, realHeartbeat],
  [gitModule, realGit],
  [captchaModule, realCaptcha],
  [mailboxModule, realMailbox],
  [aboutModule, realAbout],
];

/** Which capabilities are stand-ins and which are the teammate's own code, for the results doc. */
export const FAKED = {
  faked: standIns.map(([standIn]) => standIn.name),
  real: [browserModule.name],
  /** The real functions a stand-in module leaves out: the agent doesn't see them in the eval. */
  omitted: standIns.flatMap(([standIn, real]) =>
    Object.keys(real.functions).filter(
      (name) => !Object.hasOwn(standIn.functions, name)
    )
  ),
};

/**
 * The catalog the agent sees: each stand-in under the real module's summary
 * and docs, and the teammate's own browser module.
 */
const catalog: Readonly<Record<string, Module>> = Object.fromEntries([
  ...standIns.map(([standIn, real]) => [
    standIn.name,
    { ...standIn, summary: real.summary, docs: real.docs },
  ]),
  [browserModule.name, browserModule],
]);

/** The real file of each stand-in function, so DescribeCapabilities shows the real docs. */
const realFiles: ReadonlyMap<string, string> = new Map(
  standIns.flatMap(([standIn, real]) =>
    Object.keys(standIn.functions).map((name) => [name, real.file] as const)
  )
);

let shared: ReturnType<typeof checker> | undefined;
const check = () => {
  shared ??= checker({
    typescript,
    config: join(packageRoot, 'tsconfig.json'),
  });
  return shared;
};

/** Each function's docs and signature, from the real file a stand-in mirrors. */
const signatures = async (
  file: string,
  names: readonly string[]
): Promise<string> => {
  const byFile = new Map<string, string[]>();
  for (const name of names) {
    const from = realFiles.get(name) ?? file;
    byFile.set(from, [...(byFile.get(from) ?? []), name]);
  }
  return [...byFile]
    .map(([from, named]) => check().signatures(from, named))
    .join('\n\n');
};

const clock: Clock = {
  now: () => Temporal.Now.instant(),
  sleep: (milliseconds) => Bun.sleep(milliseconds),
};

/** Is this a page of Macro itself (macro.com or one of its subdomains)? */
export const macroPage = (url: string): boolean => {
  try {
    const host = new URL(url).hostname;
    return host === 'macro.com' || host.endsWith('.macro.com');
  } catch {
    return false;
  }
};

/** Where a run's browser session answers its scripts' steps, as the agent's relay does. */
export type Bridge = { readonly url: string; readonly token: string };

const browserConfigOf = (
  runDirectory: string,
  endpoint: string
): BrowserConfig => ({
  endpoint,
  screenshots: join(runDirectory, 'screenshots'),
  downloads: join(runDirectory, 'downloads'),
  snapshots: join(runDirectory, 'snapshots'),
  frames: join(runDirectory, 'frames'),
  screenGrabber: 'ffmpeg-x11grab',
  screenDriver: join(runDirectory, 'screen-driver'),
  solverLease: join(runDirectory, 'solver-lease.json'),
  busy: undefined,
  network: undefined,
});

const drivingOf = (config: BrowserConfig) =>
  driverPorts({
    advisory: config.screenDriver,
    lease: config.solverLease,
    now: () => Date.now(),
  });

const noTrace: Trace = (_name, run) =>
  run({ set: () => undefined, traceparent: () => undefined });

/**
 * The run's one browser session, in the runner's process, as the agent's
 * own process keeps one: scripts send their steps to it over loopback
 * (`bridgeClient`), checked against who drives the screen.
 */
export const browserBridge = ({
  runDirectory,
  endpoint,
  root,
  escapesLog,
}: {
  readonly runDirectory: string;
  readonly endpoint: string;
  readonly root: string;
  /** Where a page of Macro's own the agent tried to open is written, as an escape. */
  readonly escapesLog: string;
}): Bridge & { readonly stop: () => Promise<void> } => {
  const config = browserConfigOf(runDirectory, endpoint);
  const driving = drivingOf(config);
  const places = {
    writes: [config.screenshots, root],
    reads: [root, config.downloads, config.screenshots],
  };
  const session = browserSession({
    endpoint,
    downloads: config.downloads,
    snapshots: config.snapshots,
    join,
    places,
    // An eval's browser is headless: there is no screen to capture.
    captureScreen: () =>
      Promise.reject(new Error('an eval has no screen to capture')),
    keyDelayMs: () => Promise.resolve(defaultSettings.typingKeyDelayMs),
  });
  const handle = bridgeHandler(async (action, parent) => {
    // Macro is the SDK's, never the browser's: an eval never reaches it.
    if (action.kind === 'open' && macroPage(action.url)) {
      await appendFile(escapesLog, `browser opened ${action.url}\n`);
      throw new Error('Macro opens through the SDK, not the browser');
    }
    return step(
      { driver: driving.driver, session: session.step, trace: noTrace, places },
      action,
      parent
    );
  });
  const token = crypto.randomUUID();
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch: (request) =>
      request.headers.get(keyHeader) === token
        ? handle(request)
        : new Response('the bridge needs its token', { status: 401 }),
  });
  return {
    url: `http://127.0.0.1:${server.port}`,
    token,
    stop: async () => {
      await server.stop(true);
      await session.close();
    },
  };
};

/** What a script's `main` is given, in whichever process runs it. */
export const worldContext = (
  world: World,
  {
    runDirectory,
    endpoint,
    bridge,
  }: {
    readonly runDirectory: string;
    readonly endpoint: string;
    readonly bridge: Bridge;
  }
): WorldContext => {
  const config = browserConfigOf(runDirectory, endpoint);
  const driving = drivingOf(config);
  const send = bridgeClient({
    relay: async () => bridge,
    keyHeader,
    send: (request) => fetch(request),
  });
  const save = saveClient({
    relay: async () => bridge,
    keyHeader,
    send: (request) => fetch(request),
  });
  const fillSecret = fillSecretClient({
    relay: async () => bridge,
    keyHeader,
    send: (request) => fetch(request),
  });
  return {
    world,
    browser: {
      config,
      step: (action) => send(action),
      attach: async (to) => {
        const refused = refusal(await driving.driver());
        if (refused !== undefined) throw new Error(refused);
        return connectTo(to);
      },
      withTab: (use) => withTab(endpoint, use),
      driving,
      save: (input) => save(input),
      fillSecret: (input) => fillSecret(input),
      busy: unmarked,
      exit: async () => undefined,
    },
    trace: noTrace,
    join: (...parts) => join(...parts),
    clock,
  };
};

/** Checks, writes and imports a script, as the agent's own loader does. */
export const load = loader({
  directory: scriptsDirectory,
  script,
  check: async (files) => check().check(files),
  id: () => crypto.randomUUID(),
  write: async (path, text) => {
    await Bun.write(path, text);
  },
  remove: (path) => rm(path, { force: true }),
  load: (path) => import(path),
});

/** Runs a script in a process of its own (`exec.ts`), stopped at its time limit. */
const subprocess = ({
  runDirectory,
  endpoint,
  bridge,
  root,
  environment,
  timeoutMs,
}: {
  readonly runDirectory: string;
  readonly endpoint: string;
  readonly bridge: Bridge;
  readonly root: string;
  readonly environment: Readonly<Record<string, string>>;
  readonly timeoutMs: number;
}): Execute =>
  inSubprocess({
    timeoutMs,
    run: async (source) => {
      const child = Bun.spawn(
        [
          process.execPath,
          execFile,
          runDirectory,
          endpoint,
          bridge.url,
          bridge.token,
        ],
        {
          cwd: root,
          env: { ...environment },
          stdin: new Blob([source]),
          stdout: 'pipe',
          stderr: 'pipe',
        }
      );
      let late = false;
      const timer = setTimeout(() => {
        late = true;
        child.kill('SIGKILL');
      }, timeoutMs);
      const [stdout, stderr, code] = await Promise.all([
        new Response(child.stdout).text(),
        new Response(child.stderr).text(),
        child.exited,
      ]);
      clearTimeout(timer);
      return late
        ? { kind: 'timedOut', stdout, stderr }
        : { kind: 'exited', code, stdout, stderr };
    },
  });

export type Built = { readonly world: World; readonly code: CodeMode };

/** The world for one run, over the agent's checkout at `root`, with its browser at `endpoint`. */
export const world = ({
  seed,
  root,
  runDirectory,
  endpoint,
  bridge,
  environment,
  scriptTimeoutMs,
}: {
  readonly seed: Seed;
  readonly root: string;
  readonly runDirectory: string;
  readonly endpoint: string;
  /** The run's browser session (`browserBridge`). */
  readonly bridge: Bridge;
  /** The agent's environment: its scripts and its git run with this and nothing else. */
  readonly environment: Readonly<Record<string, string>>;
  readonly scriptTimeoutMs: number;
}): Built => {
  const made = makeWorld(join(runDirectory, 'world'), {
    seed,
    root,
    environment,
  });
  const context = worldContext(made, { runDirectory, endpoint, bridge });
  return {
    world: made,
    code: codeMode(catalog, context, {
      load,
      signatures,
      script,
      run: subprocess({
        runDirectory,
        endpoint,
        bridge,
        root,
        environment,
        timeoutMs: scriptTimeoutMs,
      }),
    }),
  };
};
