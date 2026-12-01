/**
 * The agent's context: the one place the outside world is touched.
 * Everything else in its behavior is given these and does no IO of its own, so it can
 * be run against a fake disk, clock, shell or Macro.
 */

import { readFileSync } from 'node:fs';
import {
  appendFile,
  mkdir,
  readdir,
  readFile,
  rename,
  rm,
  stat,
  writeFile,
} from 'node:fs/promises';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { errorMessage } from '@macro-inc/muppet/core/error';
import {
  envFileCredentials,
  parseEnvFile,
  withheldCredentials,
} from '@macro-inc/muppet/utilities/credentials';
import { spanRing } from '@macro-inc/muppet/utilities/telemetry';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { Macro } from '@macro-inc/sdk';
import {
  type Authority,
  authority,
  authorityFiles,
} from '../agent/authority.ts';
import {
  type OriginStore,
  type Principals,
  principals,
  type Seals,
  type WakeOrigins,
  type WakeSealer,
} from '../agent/origin.ts';
import { roles, rolesOverrideFile } from '../agent/roles.ts';
import type { Trace } from '../agent/trace.ts';
import {
  type Addresses,
  addresses as addressesFrom,
  type Hosts,
  type ServiceName,
} from './addresses.ts';
import {
  anthropicKeys,
  anthropicUpstream,
  childEnvironment,
} from './children.ts';
import { type Config, config as makeConfig, settingsFile } from './config.ts';
import type { Credentials } from './credentials.ts';
import type { Disk } from './disk.ts';
import {
  type Effects,
  effectLedger,
  effectsRoute,
  relayedEffects,
  unrecorded,
} from './effects.ts';
import { agentEnvironment } from './identity.ts';
import { failuresLog, type Log, log as makeLog } from './log.ts';
import {
  sealClient,
  sealHandler,
  routeName as sealRoute,
} from './origin-seal.ts';
import {
  originDirectories,
  originStore,
  originsOwner,
} from './origin-store.ts';
import { keyHeader, startRelay } from './relay.ts';
import { seals as makeSeals, sealKeyFrom } from './seals.ts';
import { parseSettings } from './settings.ts';
import type { Shell } from './shell.ts';
import { timedOut } from './shell.ts';
import { type Configured, type Startup, variables } from './startup.ts';
import { state as makeState, type State } from './state.ts';
import { trace, type WatchedRing, watchedRing } from './telemetry.ts';
import { wakeOrigins } from './wake-origins.ts';

/** The credential holding the key of the agent's own Macro account. */
export const macroKey = 'MACRO_API_KEY';
/** The log a failed sender lookup is noted in. */
const originLog = 'origin';

type Environment = Readonly<Record<string, string | undefined>>;

export type Base = {
  readonly config: Config;
  /** Who gives orders; the agent's own process refreshes it before each wake. */
  readonly authority: Authority;
  /** Who a Macro sender is to the agent: its owner, a person, or an agent account. */
  readonly principals: Principals;
  /**
   * Seals the origin of the wake this process runs in for what it is
   * attached to: in a script's process, the agent's process does it for the
   * wake its token names (`context/origin-seal.ts`); nothing in the agent's
   * own process, which hands its origins on directly.
   */
  readonly sealForWake: WakeSealer;
  /** Seals origins (only in the agent's own process) and checks them. */
  readonly seals: Seals;
  /** Each running wake's origin, and those told ahead (a job's run): see `WakeOrigins`. */
  readonly origins: WakeOrigins;
  /** Who set each job and schedule, sealed (`context/origin-store.ts`). */
  readonly setBy: {
    readonly jobs: OriginStore;
    readonly schedules: OriginStore;
  };
  readonly state: State;
  readonly disk: Disk;
  /** The same disk, under the name lib's utilities ask for. */
  readonly files: Disk;
  readonly clock: Clock;
  readonly shell: Shell;
  readonly credentials: Credentials;
  readonly log: Log;
  /** Joins path parts. Injected so nothing else imports a path library. */
  readonly join: (...parts: readonly string[]) => string;
  /** The agent in Macro, as its own account. Connects on first use. */
  readonly macro: () => Promise<Macro>;
  /** The environment that makes a child process act as the agent. */
  readonly environment: () => Promise<
    Readonly<Record<string, string | undefined>>
  >;
  /**
   * The relay this process reaches Macro through: the one it was given (a
   * script's or a call's process), or the agent's own, started on first use.
   */
  readonly relay: () => Promise<Relayed>;
  /** The environment a child needs to call back into this agent: see `Wiring.relayed`. */
  readonly relayed: () => Promise<Readonly<Record<string, string>>>;
  /** Spans around an area's operations. */
  readonly trace: Trace;
  /** This process's own recent spans (`startTelemetry` fills it): the agent reads its process's through `telemetry`. */
  readonly ring: WatchedRing;
  /** Runs a capability's side effect, recorded in the session of the run whose script made it. */
  readonly effects: Effects;
  /** What a child is started under so it can't read the enrollment's secrets: `Startup.sandbox`. */
  readonly sandbox: readonly string[];
  /** The DevTools endpoint of the agent's browser (`Startup.browserEndpoint`). */
  readonly browserEndpoint: string;
  /**
   * Serves `handler` to this agent's scripts at `/local/<name>/...` on its
   * relay, behind the relay's capability. Only the process that owns the
   * relay (the agent's) has it; a script's or a call's process reaches those
   * routes through `relay()` instead.
   */
  readonly serve?: (
    name: string,
    handler: (request: Request) => Promise<Response>
  ) => void;
};

/** A relay's address and the capability it takes. */
export type Relayed = { readonly url: string; readonly token: string };

/** How this process is wired to the world beyond its context: the launcher, its children and Macro. */
export type Wiring = {
  /** Where the agent reaches Macro, from its credentials. */
  readonly addresses: () => Promise<Addresses>;
  /**
   * The environment a child needs to call back into this agent (`bin/agent`,
   * a script's process): its workspace, and Macro through this process's
   * relay, never its key. The relay starts on first use.
   */
  readonly relayed: () => Promise<Readonly<Record<string, string>>>;
  /** The sessions of the runs in flight, which scripts' side effects are recorded in. */
  readonly effects: Pick<ReturnType<typeof effectLedger>, 'attach' | 'detach'>;
};

// A path is missing when it isn't there, or when it runs through a file
// (`README.md/index.ts`), which can't hold anything.
const missing = (error: unknown): boolean =>
  typeof error === 'object' &&
  error !== null &&
  'code' in error &&
  (error.code === 'ENOENT' || error.code === 'ENOTDIR');

const orMissing =
  <Value>(fallback: Value) =>
  (error: unknown): Value => {
    if (missing(error)) return fallback;
    throw error;
  };

export const disk: Disk = {
  read: (path) => readFile(path, 'utf8').catch(orMissing(undefined)),
  // To a temporary file and renamed, so a reader never sees half of one.
  write: async (path, text) => {
    await mkdir(dirname(path), { recursive: true });
    const temporary = `${path}.${crypto.randomUUID()}.tmp`;
    await writeFile(temporary, text);
    await rename(temporary, path);
  },
  create: async (path, text) => {
    await mkdir(dirname(path), { recursive: true });
    return writeFile(path, text, { flag: 'wx' })
      .then(() => true)
      .catch((error: unknown) => {
        if (
          error instanceof Error &&
          'code' in error &&
          error.code === 'EEXIST'
        )
          return false;
        throw error;
      });
  },
  append: async (path, text) => {
    await mkdir(dirname(path), { recursive: true });
    await appendFile(path, text);
  },
  remove: (path) => rm(path, { recursive: true, force: true }),
  rename: (from, to) =>
    mkdir(dirname(to), { recursive: true })
      .then(() => rename(from, to))
      .then(() => true)
      .catch(orMissing(false)),
  list: async (directory) =>
    (await readdir(directory).catch(orMissing<string[]>([]))).sort(),
  exists: (path) =>
    stat(path)
      .then(() => true)
      .catch(orMissing(false)),
  modified: (path) =>
    stat(path)
      .then((stats) =>
        Temporal.Instant.fromEpochMilliseconds(Math.round(stats.mtimeMs))
      )
      .catch(orMissing(undefined)),
  makeDirectory: async (path) => {
    await mkdir(path, { recursive: true });
  },
};

export const clock: Clock = {
  now: () => Temporal.Now.instant(),
  sleep: (milliseconds) => Bun.sleep(milliseconds),
};

// A child gets the baseline of this process's environment and what its caller adds, never all of it.
const environmentWith = (overrides: Environment = {}): Record<string, string> =>
  childEnvironment(process.env, overrides);

export const shell: Shell = {
  run: async (argv, options = {}) => {
    const child = Bun.spawn([...argv], {
      cwd: options.cwd,
      env: environmentWith(options.env),
      stdin: options.stdin === undefined ? 'ignore' : new Blob([options.stdin]),
      stdout: 'pipe',
      stderr: 'pipe',
    });
    let late = false;
    const timer =
      options.timeoutMs === undefined
        ? undefined
        : setTimeout(() => {
            late = true;
            child.kill('SIGKILL');
          }, options.timeoutMs);
    const [stdout, stderr, code] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ]);
    clearTimeout(timer);
    return { code: late ? timedOut : code, stdout, stderr };
  },
  start: (argv, options = {}) => {
    const out = options.log === undefined ? 'ignore' : Bun.file(options.log);
    const child = Bun.spawn([...argv], {
      cwd: options.cwd,
      env: environmentWith(options.env),
      stdin: options.stdin === undefined ? 'ignore' : new Blob([options.stdin]),
      stdout: out,
      stderr: out,
      detached: options.detached,
    });
    if (options.detached) child.unref();
    return {
      pid: child.pid,
      exited: child.exited,
      kill: () => child.kill('SIGTERM'),
    };
  },
  alive: (pid) => {
    try {
      process.kill(pid, 0);
      return true;
    } catch {
      return false;
    }
  },
};

const logOwner = 'agent';

/** Every service the SDK knows, so a script's client sends none of them past the relay. */
const allServices: readonly ServiceName[] = [
  'agent-harness',
  'storage',
  'auth',
  'email',
  'calendar',
  'cognition',
  'notification',
  'properties',
  'search',
  'scheduled-action',
  'static-files',
  'connection',
  'contacts',
  'unfurl',
];

const relayHosts = (url: string): Hosts =>
  Object.fromEntries(allServices.map((name) => [name, `${url}/${name}`]));

const configured = <Value>(value: Value): Configured<Value> => ({
  kind: 'configured',
  value,
});

const readText = (file: string): string | undefined => {
  try {
    return readFileSync(file, 'utf8');
  } catch {
    return undefined;
  }
};

/** Settings use defaults only when their file is absent. */
const readSettings = (file: string): string | undefined => {
  try {
    return readFileSync(file, 'utf8');
  } catch (error) {
    return orMissing(undefined)(error);
  }
};

/** Values the credentials hold, by name, leaving out the ones they don't. */
const held = async (
  credentials: Credentials,
  names: readonly string[]
): Promise<Readonly<Record<string, string>>> =>
  Object.fromEntries(
    (
      await Promise.all(
        names.map(async (name) =>
          (await credentials.has(name))
            ? [[name, await credentials.get(name)] as const]
            : []
        )
      )
    ).flat()
  );

/** Where the credentials come from, and where Macro is: a startup error names what is wrong. */
const source = (
  startup: Startup
): Configured<{
  readonly credentials: Credentials;
  readonly addresses: () => Promise<Addresses>;
  /** The relay a script reaches Macro through: given to a script's process, made by the agent's. */
  readonly relay?: {
    readonly url: string;
    readonly token: string;
    readonly webApp?: string;
  };
}> => {
  const from = startup.credentials;
  if (from.kind === 'relayed')
    return configured({
      credentials: withheldCredentials(from.names),
      addresses: async () => {
        throw new Error(
          "a script's process reaches Macro only through its relay"
        );
      },
      relay: {
        url: from.url,
        token: from.token,
        ...(from.webApp === undefined ? {} : { webApp: from.webApp }),
      },
    });
  // The enrollment's credentials file: the only source.
  const text = readText(from.file);
  if (text === undefined)
    return {
      kind: 'invalid',
      message: `${variables.credentialsFile} (${from.file}) can't be read`,
    };
  const parsed = parseEnvFile(text);
  if (parsed.kind === 'malformed')
    return {
      kind: 'invalid',
      message: `${from.file} line ${parsed.line}: ${parsed.reason}`,
    };
  const found = addressesFrom(parsed.values);
  if (found.kind === 'invalid')
    return { kind: 'invalid', message: `${from.file}: ${found.message}` };
  return configured({
    credentials: envFileCredentials({
      file: from.file,
      values: parsed.values,
    }),
    addresses: async () => found.value,
  });
};

/** Builds the real context for the agent its startup configuration describes. */
export const base = (
  startup: Startup,
  reportLegacySettings?: (keys: readonly string[]) => void
): Configured<{ readonly base: Base; readonly wiring: Wiring }> => {
  const root = startup.workspace;
  // The settings are read once, as the process starts: a change takes a restart.
  const file = join(root, settingsFile);
  const rolesFile = join(root, ...rolesOverrideFile);
  const settings = (() => {
    try {
      return configured({
        settings: parseSettings(readSettings(file), file, reportLegacySettings),
        roles: roles(readSettings(rolesFile), rolesFile),
      });
    } catch (error) {
      return {
        kind: 'invalid' as const,
        message: error instanceof Error ? error.message : String(error),
      };
    }
  })();
  if (settings.kind === 'invalid') return settings;
  const state = makeState({ root, join });
  let owners: Authority | undefined;
  const config = makeConfig({
    root,
    // The teammate package's own behavior, wherever it is installed.
    behavior: join(import.meta.dir, '..'),
    home: homedir(),
    join,
    settings: settings.value.settings,
    roles: settings.value.roles,
    owner: () => owners?.owner() ?? settings.value.settings.owner,
  });
  const found = source(startup);
  if (found.kind === 'invalid') return found;
  const { credentials, addresses, relay: given } = found.value;
  let macro: Promise<Macro> | undefined;
  let relay: Promise<Relayed> | undefined;
  // The sessions of this process's runs in flight, which scripts record their side effects in.
  const ledger = effectLedger();
  const served = new Map<string, (request: Request) => Promise<Response>>([
    [effectsRoute, ledger.serve],
  ]);
  const ownRelay = () => {
    relay ??= Promise.all([addresses(), credentials.get(macroKey)]).then(
      ([{ hosts, speech, brain }, apiKey]) =>
        held(credentials, anthropicKeys).then((keys) =>
          startRelay({
            targets: hosts,
            speech,
            brain,
            apiKey,
            anthropic: anthropicUpstream(keys),
            local: (name) => served.get(name),
          })
        )
    );
    return relay;
  };
  // A script's links to people open where the agent's do.
  const webApp = async (): Promise<string | undefined> =>
    given === undefined ? (await addresses()).webApp : given.webApp;
  const relayed = async () => {
    const { url, token } = given ?? (await ownRelay());
    const app = await webApp();
    return {
      [variables.workspace]: root,
      [variables.relayUrl]: url,
      [variables.relayToken]: token,
      [variables.credentialNames]: (await credentials.names()).join(','),
      ...(app === undefined ? {} : { [variables.webAppUrl]: app }),
    };
  };
  const macroClient = () => {
    macro ??=
      given === undefined
        ? Promise.all([addresses(), credentials.get(macroKey)]).then(
            ([{ hosts, webApp }, apiKey]) =>
              new Macro({
                auth: { type: 'user', apiKey },
                hosts,
                ...(webApp === undefined ? {} : { webAppUrl: webApp }),
                traceContext: true,
              })
          )
        : Promise.resolve(
            new Macro({
              auth: { type: 'user', apiKey: given.token },
              hosts: relayHosts(given.url),
              ...(given.webApp === undefined
                ? {}
                : { webAppUrl: given.webApp }),
              traceContext: true,
            })
          );
    return macro;
  };
  // A script's process reads what the agent's process last decided.
  const files = authorityFiles(state, join);
  owners = authority({
    configured: settings.value.settings.owner,
    initial: readText(files.current)?.trim() || undefined,
    team: async () => {
      const team = await (await macroClient()).teams.current();
      const [owner, members] = await Promise.all([
        team.owner(),
        team.members(),
      ]);
      return { owner: owner.id, members: members.map(({ user }) => user.id) };
    },
    disk,
    files,
    tell: async (to, text) => {
      const client = await macroClient();
      const channel = await client.channels.dm(client.users.byId(to));
      await channel.send(text);
    },
  });
  // `owners` as a constant, for the closures below.
  const decided = owners;
  const running = wakeOrigins();
  // Only the agent's own process (no relay given) holds the seal key,
  // derived from its Macro key; it serves its scripts' sealing.
  const sealing = makeSeals(
    given === undefined
      ? async () => sealKeyFrom(await credentials.get(macroKey))
      : undefined
  );
  if (given === undefined)
    served.set(
      sealRoute,
      sealHandler({ origins: running, seals: sealing, trace })
    );
  const sealForWake: WakeSealer =
    given === undefined
      ? async () => undefined
      : sealClient({
          environment: process.env,
          relay: async () => given,
          keyHeader,
          send: (request) => fetch(request),
        });
  const log = makeLog({ directory: state.log(logOwner), join, disk, clock });
  // Whether a sender is an agent account is Macro's record of them; a
  // lookup that fails counts them as unverified, never as the owner.
  const who = principals({
    owner: () => decided.owner(),
    me: config.me,
    // One span per lookup Macro is asked for (the cache answers the rest),
    // recording what it said, never whom it was about.
    isAgent: (id) =>
      trace('agent.origin.lookup', async (span) => {
        try {
          const agent = await (await macroClient()).users.byId(id).isAgent();
          span.set('agent.origin.lookup.agent', agent);
          return agent;
        } catch (error) {
          span.fail?.('lookup_failed');
          throw error;
        }
      }),
    clock,
    failed: (error) => {
      void log.event(originLog, {
        lookup: 'failed',
        error: error instanceof Error ? error.name : 'unknown',
      });
    },
  });
  return configured({
    base: {
      config,
      authority: decided,
      principals: who,
      sealForWake,
      seals: sealing,
      origins: running,
      setBy: {
        jobs: originStore({
          disk,
          join,
          directory: join(state.run(originsOwner), originDirectories.jobs),
        }),
        schedules: originStore({
          disk,
          join,
          directory: join(state.run(originsOwner), originDirectories.schedules),
        }),
      },
      state,
      disk,
      files: disk,
      clock,
      shell,
      credentials,
      join,
      log,
      macro: macroClient,
      environment: () => agentEnvironment({ config, credentials }),
      relay: async () => given ?? (await ownRelay()),
      relayed,
      trace,
      ring: watchedRing(spanRing({ clock }), (error) => {
        // `Log.event` never throws.
        void log.event(failuresLog, {
          kind: 'telemetry',
          error: errorMessage(error),
        });
      }),
      effects:
        given === undefined || startup.invocation === undefined
          ? unrecorded
          : relayedEffects({
              relay: given,
              ...startup.invocation,
              fetch: (request) => fetch(request),
            }),
      sandbox: startup.sandbox,
      browserEndpoint: startup.browserEndpoint,
      ...(given === undefined
        ? {
            serve: (
              name: string,
              handler: (request: Request) => Promise<Response>
            ) => {
              served.set(name, handler);
            },
          }
        : {}),
    },
    wiring: {
      addresses,
      relayed,
      effects: ledger,
    },
  });
};
