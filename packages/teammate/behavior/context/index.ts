/**
 * The agent's context: the one place the outside world is touched.
 * Everything else in its behavior is given these and does no IO of its own, so it can
 * be run against a fake disk, clock, shell or Macro.
 */

import { mkdirSync, readFileSync } from 'node:fs';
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
import { guards } from '../agent/guards/index.ts';
import { roles, rolesOverrideFile } from '../agent/roles.ts';
import type { Trace } from '../agent/trace.ts';
import { owner as accountManagerOwner } from '../capabilities/account-manager/config.ts';
import {
  ledgerDirectory,
  limits as mcpLimits,
  owner as mcpOwner,
  routes as mcpRoutes,
  outsideWake,
  ownConfigDirectory,
  ownConfigFile,
  ownLocalRoute,
} from '../capabilities/mcp/config.ts';
import { gate } from '../capabilities/mcp/gate.ts';
import type { ServerKind } from '../capabilities/mcp/guarded.ts';
import { Apps, answer, harness } from '../capabilities/mcp/harness.ts';
import { type ServerHost, serverHost } from '../capabilities/mcp/host.ts';
import { heldCallLedger } from '../capabilities/mcp/ledger.ts';
import {
  authValue,
  type OwnServer,
  parseOwnServers,
} from '../capabilities/mcp/own.ts';
import { agentVault } from '../capabilities/secrets/context.ts';
import {
  headerPurpose,
  ItemKind,
  selectorFor,
} from '../capabilities/secrets/wire.ts';
import {
  type Addresses,
  addresses as addressesFrom,
  allServices,
  type Hosts,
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
  type OwnerTimeZone,
  ownerTimeZone,
  ownerTimeZoneFile,
} from './owner-time-zone.ts';
import { startRelay } from './relay.ts';
import { startRemote } from './remote.ts';
import { parseSettings } from './settings.ts';
import type { Shell } from './shell.ts';
import { stopGraceMs, timedOut } from './shell.ts';
import {
  type Configured,
  type Startup,
  type TrustedRemote,
  variables,
} from './startup.ts';
import { state as makeState, type State } from './state.ts';
import { trace, type WatchedRing, watchedRing } from './telemetry.ts';

/** The credential holding the key of the agent's own Macro account. */
export const macroKey = 'MACRO_API_KEY';

/** The most items one vault search lists (`SEARCH_MAX_LIMIT` in crates/passwords/passwords). */
const vaultSearchMax = 100;

type Environment = Readonly<Record<string, string | undefined>>;

export type Base = {
  readonly config: Config;
  /** Who gives orders; the agent's own process refreshes it before each wake. */
  readonly authority: Authority;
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
  /** The agent's remote as its launcher set it up (`Startup.gitRemote`): only on a computer, in the agent's own process. */
  readonly gitRemote?: TrustedRemote;
  /** The DevTools endpoint of the agent's browser (`Startup.browserEndpoint`). */
  readonly browserEndpoint: string;
  /** Where a use of the browser marks it busy (`Startup.browserBusy`). */
  readonly browserBusy?: string;
  /** The image's snapshot of the browser's network (`Startup.browserNetwork`). */
  readonly browserNetwork?: string;
  /**
   * Which process this is: the agent's own, which owns the relay and holds
   * the Macro key, or a script's (or a call's), which reaches both through
   * `relay()`.
   */
  readonly side: AgentSide | { readonly kind: 'script' };
};

/** What only the agent's own process has. */
export type AgentSide = {
  readonly kind: 'agent';
  /**
   * Serves `handler` to this agent's scripts at `/local/<name>/...` on its
   * relay, behind the relay's capability.
   */
  readonly serve: (
    name: string,
    handler: (request: Request) => Promise<Response>
  ) => void;
  /** The harness's brain routes (`Addresses.brain`), which take the agent's Macro key. */
  readonly brain: () => Promise<string>;
  /** Each Macro service's real upstream host (`Addresses.hosts`). */
  readonly hosts: () => Promise<Hosts>;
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
  /** A wake began: its scripts' connected-app calls count as its own. */
  readonly wakeStarted: (wakeId: string) => void;
  /** A wake is over: its id counts as no wake's. */
  readonly wakeEnded: (wakeId: string) => void;
  /** The sessions of the runs in flight, which scripts' side effects are recorded in. */
  readonly effects: Pick<ReturnType<typeof effectLedger>, 'attach' | 'detach'>;
  /** The owner's time zone from Macro: learned as the agent starts, and read for each prompt's `<current_time>`. */
  readonly ownerTimeZone: Pick<OwnerTimeZone, 'learn' | 'current'>;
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

/** Sends `signal` to a process group; one that already ended is no error. */
const signalGroup = (pid: number, signal: NodeJS.Signals) => {
  try {
    process.kill(-pid, signal);
  } catch {
    // Every process in it has exited.
  }
};

export const shell: Shell = {
  run: async (argv, options = {}) => {
    const timeoutMs = options.timeoutMs;
    const child = Bun.spawn([...argv], {
      cwd: options.cwd,
      env: environmentWith(options.env),
      stdin: options.stdin === undefined ? 'ignore' : new Blob([options.stdin]),
      stdout: 'pipe',
      stderr: 'pipe',
      // A group of its own, so its time limit reaches what it started: a
      // script runs under bwrap, which passes on no signal and leaves its
      // child running (holding the output open) when it is killed itself.
      detached: timeoutMs !== undefined,
    });
    let late = false;
    let kill: ReturnType<typeof setTimeout> | undefined;
    // Asked to stop first, so a script's process can flush its spans, then
    // killed if it hasn't.
    const timer =
      timeoutMs === undefined
        ? undefined
        : setTimeout(() => {
            late = true;
            signalGroup(child.pid, 'SIGTERM');
            kill = setTimeout(
              () => signalGroup(child.pid, 'SIGKILL'),
              stopGraceMs
            );
          }, timeoutMs);
    const [stdout, stderr, code] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ]);
    clearTimeout(timer);
    clearTimeout(kill);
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

/** How long the harness has to name a connected server for the relay's gate. */
const serverNameTimeoutMs = 10_000;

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
  startup: Startup
): Configured<{ readonly base: Base; readonly wiring: Wiring }> => {
  const root = startup.workspace;
  // The settings are read once, as the process starts: a change takes a restart.
  const file = join(root, settingsFile);
  const rolesFile = join(root, ...rolesOverrideFile);
  const settings = (() => {
    try {
      return configured({
        ...parseSettings(readSettings(file), file),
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
  const zoneFile = ownerTimeZoneFile(state, join);
  const ownerZone = ownerTimeZone({
    read: async () =>
      (await (await macroClient()).me.ownerTimeZone())?.timeZone,
    initial: readText(zoneFile),
    file: zoneFile,
    disk,
    now: () => performance.now(),
    trace,
  });
  const config = makeConfig({
    root,
    // The teammate package's own behavior, wherever it is installed.
    behavior: join(import.meta.dir, '..'),
    home: homedir(),
    join,
    settings: settings.value.settings,
    roles: settings.value.roles,
    unknownSettings: settings.value.unknownKeys,
    owner: () => owners?.owner() ?? settings.value.settings.owner,
    timeZone: ownerZone.day,
  });
  const found = source(startup);
  if (found.kind === 'invalid') return found;
  const { credentials, addresses, relay: given } = found.value;
  // Ensure the host mountpoints exist before any sandboxed child runs `hiding()`.
  if (given === undefined && startup.sandbox.length > 0)
    mkdirSync(state.run(accountManagerOwner), { recursive: true });
  let macro: Promise<Macro> | undefined;
  let relay: Promise<Relayed> | undefined;
  // The sessions of this process's runs in flight, which scripts record their side effects in.
  const ledger = effectLedger();
  const served = new Map<string, (request: Request) => Promise<Response>>([
    [effectsRoute, ledger.serve],
  ]);
  let ownHosted: ServerHost | undefined;
  /**
   * Hosts the agent's own remote MCP servers (`config/mcp.json`, read on
   * every request) at the relay's /local/mcp-own/<name>/<rest>. A key one
   * needs is disclosed from the vault into its header here, in the agent's
   * process, when it connects.
   */
  const hostOwnServers = () => {
    const ownPath = join(config.root, ownConfigDirectory, ownConfigFile);
    const host = serverHost<OwnServer>({
      kind: 'own',
      catalog: async () =>
        parseOwnServers(await disk.read(ownPath), ownPath).servers,
      // The description is the agent's note: editing it keeps the session.
      identity: ({ url, auth }) => ({ url, auth }),
      start: startRemote((auth, serverUrl, wake) => {
        // The disclosure is the wake's, so the vault's audit names it.
        const vaulted = agentVault({ macro: macroClient, clock }, () => wake);
        return authValue(
          {
            team: vaulted.team,
            find: async (teamId, name) => {
              const answer = await vaulted.search(teamId, {
                query: name,
                limit: vaultSearchMax,
              });
              if (answer.kind === 'refused')
                throw new Error(`the vault refused: ${answer.code}`);
              // An exact name beyond the first page would be missed: say so, never guess.
              if (
                answer.value.nextCursor !== null &&
                !answer.value.items.some((hit) => hit.name === name)
              )
                throw new Error(
                  `more than ${vaultSearchMax} vault items match "${name}": give the item a more distinct name`
                );
              return answer.value.items.map((hit) => ({
                id: hit.id,
                name: hit.name,
                kind: hit.kind,
                url: hit.url,
                usable: hit.access.status === 'usable',
              }));
            },
            disclose: async (teamId, itemId, kind, field) => {
              const parsed = ItemKind.safeParse(kind);
              const selector = parsed.success
                ? selectorFor(parsed.data, field)
                : undefined;
              if (selector === undefined)
                throw new Error(`a ${kind} item has no ${field}`);
              const answer = await vaulted.disclose(teamId, itemId, {
                selector,
                why: headerPurpose,
              });
              if (answer.kind === 'refused')
                throw new Error(`the vault refused: ${answer.code}`);
              return answer.value.value;
            },
          },
          auth,
          serverUrl
        );
      }),
      trace,
    });
    for (const wake of live) host.startWake(wake);
    ownHosted = host;
    served.set(ownLocalRoute, (request) => {
      const [, , name = '', ...rest] = new URL(request.url).pathname
        .split('/')
        .filter((segment) => segment !== '');
      return host.handle(request, name, rest.join('/'));
    });
  };
  // The wakes running now: only their ids count as a wake's for the caps.
  const live = new Set<string>();
  // The connected server's name, as the harness lists it, for the guards:
  // the same client as a script's, so the same answer limit and failures.
  const serverName =
    (origin: string | undefined, key: string) =>
    (kind: ServerKind, serverKey: string): Promise<string | undefined> =>
      // A child of the gate's span, which joined the script's call.
      trace('agent.mcp.server_name', async (span) => {
        const sent = await harness({
          fetch,
          endpoint: async () => {
            if (origin === undefined)
              throw new Error('no agent harness address');
            return { origin, key };
          },
          deadline: (ms) => AbortSignal.timeout(ms),
          answerBytes: mcpLimits.answerBytes,
        }).send({
          method: 'GET',
          path: mcpRoutes.apps,
          timeoutMs: serverNameTimeoutMs,
          traceparent: span.traceparent(),
        });
        if (sent.kind === 'answered')
          span.set('http.response.status_code', sent.status);
        const apps = answer(sent, Apps);
        // Not knowing is a throw: the gate refuses rather than guess.
        if (apps.kind !== 'ok') {
          span.fail?.(apps.kind);
          throw new Error(
            `the harness didn't list the connected apps (${apps.kind})`
          );
        }
        const found = apps.value.find(
          (app) => app.kind === kind && app.key === serverKey
        );
        span.set('mcp.server.listed', found !== undefined);
        return found?.name;
      });
  const ownRelay = () => {
    relay ??= Promise.all([addresses(), credentials.get(macroKey)]).then(
      ([{ hosts, speech, brain }, apiKey]) =>
        held(credentials, anthropicKeys).then((keys) => {
          hostOwnServers();
          return startRelay({
            targets: hosts,
            speech,
            brain,
            apiKey,
            anthropic: anthropicUpstream(keys),
            local: (name) => served.get(name),
            // Guards and caps on connected-app calls hold here, where a script can't reach around them.
            gate: gate({
              guards,
              cwd: config.root,
              ledger: heldCallLedger({
                disk,
                join,
                directory: join(state.run(mcpOwner), ledgerDirectory),
              }),
              caps: config.mcpCalls,
              timeZone: config.timeZone,
              clock,
              wakeKey: (wake) =>
                wake !== undefined && live.has(wake) ? wake : outsideWake,
              serverName: serverName(hosts['agent-harness'], apiKey),
              trace,
            }),
          });
        })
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
  const log = makeLog({ directory: state.log(logOwner), join, disk, clock });
  return configured({
    base: {
      config,
      authority: owners,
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
      ...(startup.gitRemote === undefined
        ? {}
        : { gitRemote: startup.gitRemote }),
      browserEndpoint: startup.browserEndpoint,
      ...(startup.browserBusy === undefined
        ? {}
        : { browserBusy: startup.browserBusy }),
      ...(startup.browserNetwork === undefined
        ? {}
        : { browserNetwork: startup.browserNetwork }),
      side:
        given === undefined
          ? {
              kind: 'agent',
              serve: (name, handler) => {
                served.set(name, handler);
              },
              brain: async () => (await addresses()).brain,
              hosts: async () => (await addresses()).hosts,
            }
          : { kind: 'script' },
    },
    wiring: {
      addresses,
      relayed,
      wakeStarted: (wakeId) => {
        live.add(wakeId);
        ownHosted?.startWake(wakeId);
      },
      wakeEnded: (wakeId) => {
        live.delete(wakeId);
        // Closing the wake's sessions never throws (endWake catches each close).
        void ownHosted?.endWake(wakeId);
      },
      effects: ledger,
      ownerTimeZone: ownerZone,
    },
  });
};
