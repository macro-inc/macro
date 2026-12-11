import { z } from 'zod';
import { owner as accountManagerOwner } from '../capabilities/account-manager/config.ts';

/**
 * What the agent's process is told as it starts, all from its environment
 * and none of it defaulted: the launcher sets every place it uses, so a
 * missing one is a mistake to report, never a guess to make.
 */

type Environment = Readonly<Record<string, string | undefined>>;

/** A value, or what is wrong with the configuration it would have come from. */
export type Configured<Value> =
  | { readonly kind: 'configured'; readonly value: Value }
  | { readonly kind: 'invalid'; readonly message: string };

/** How `cli.ts run` ends, for the launcher (see the runtime contract). */
export const exitCodes = {
  /** Stopped, e.g. by SIGTERM. */
  stopped: 0,
  /** A land asked for a restart: not a failure. */
  restart: 75,
  /** Configuration or credentials are missing or invalid: retried; rolled back only on a head that isn't last-good. */
  configuration: 78,
} as const;

/** What is missing to start, which isn't the code's fault: the start ends with {@link exitCodes.configuration}. */
export class NotConfigured extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = 'NotConfigured';
  }
}

/** The value, or a {@link NotConfigured} carrying why not. */
export const configured = async <Value>(
  value: () => Promise<Value> | Value
): Promise<Value> => {
  try {
    return await value();
  } catch (error) {
    throw new NotConfigured(
      error instanceof Error ? error.message : String(error),
      { cause: error }
    );
  }
};

/** How long a failed start waits for its spans to export: an unreachable collector must not hold up the exit. */
export const startFlushLimitMs = 2_000;

/**
 * Runs the start. Any failure first exports what was traced (at most
 * {@link startFlushLimitMs}); then a {@link NotConfigured} ends the process
 * with the configuration exit code, and anything else is rethrown.
 */
export const startOrExit = async <Value>(
  start: () => Promise<Value>,
  process: {
    readonly flush: () => Promise<void>;
    readonly wait: (ms: number) => Promise<void>;
    readonly report: (message: string) => void;
    readonly exit: (code: number) => never;
  }
): Promise<Value> => {
  try {
    return await start();
  } catch (error) {
    await Promise.race([process.flush(), process.wait(startFlushLimitMs)]);
    if (!(error instanceof NotConfigured)) throw error;
    process.report(`can't start: ${error.message}`);
    return process.exit(exitCodes.configuration);
  }
};

export const variables = {
  /** The agent's repository: its code, charter and state. */
  workspace: 'AGENT_WORKSPACE',
  /** The enrollment's `KEY=value` file (a systemd credential). */
  credentialsFile: 'MUPPET_CREDENTIALS_FILE',
  /** Written with the workspace's HEAD after a healthy boot. */
  lastGood: 'MUPPET_LAST_GOOD_FILE',
  /** Touched to restart onto landed code, once nothing runs (`heartbeat/idle-restart.ts`). */
  restart: 'MUPPET_RESTART_FILE',
  /** Stdio MCP servers for every wake, as `{ name: { command, args?, env? } }`. */
  mcpServers: 'MUPPET_MCP_SERVERS_JSON',
  /** Set only in a script's process: the agent's relay to Macro, its capability, and the credentials' names. */
  relayUrl: 'MUPPET_RELAY_URL',
  relayToken: 'MUPPET_RELAY_TOKEN',
  credentialNames: 'MUPPET_CREDENTIAL_NAMES',
  /** Set only in a script's process: Macro's web app, for links to people (enrollment's app URL). */
  webAppUrl: 'MUPPET_WEB_APP_URL',
  /** The computer's Chromium's DevTools, which the browser capability drives. */
  browser: 'MUPPET_BROWSER_CDP_URL',
  /** Where a use of the browser marks it busy, so the image restarts it only when quiet; unset off a computer. */
  browserBusy: 'MUPPET_BROWSER_BUSY_DIRECTORY',
  /** The image's snapshot of the network the browser started on; unset off a computer. */
  browserNetwork: 'MUPPET_BROWSER_NETWORK_FILE',
  /** Set only in a script's process: the wake it runs in, and the tool call that ran it. */
  wake: 'MUPPET_WAKE_ID',
  invocation: 'MUPPET_INVOCATION_ID',
  /** Set by the launcher on a computer (`start-agent`): the agent's remote URL and the credential helper it configured for it. */
  gitRemoteUrl: 'AGENT_GIT_REMOTE_URL',
  gitCredentialHelper: 'AGENT_GIT_CREDENTIAL_HELPER',
} as const;

/**
 * Where the browser answers when the launcher names none: the image's
 * `macro-agent-browser` service, on loopback.
 */
export const defaultBrowser = 'http://127.0.0.1:9223';

export type CredentialSource =
  | { readonly kind: 'file'; readonly file: string }
  | {
      readonly kind: 'relayed';
      readonly url: string;
      readonly token: string;
      readonly names: readonly string[];
      /** Macro's web app, when enrollment named one. */
      readonly webApp?: string;
    };

export type McpServer = {
  readonly type: 'stdio';
  readonly command: string;
  readonly args?: string[];
  readonly env?: Record<string, string>;
};

/**
 * The agent's remote as its launcher (`start-agent`) set it up, on a computer
 * only (`Startup.gitRemote`): the one URL its git fetches from and pushes to,
 * and the credential helper that answers for that URL alone.
 */
export type TrustedRemote = {
  readonly url: string;
  readonly credentialHelper: string;
};

export type Startup = {
  readonly workspace: string;
  readonly credentials: CredentialSource;
  readonly mcpServers: Readonly<Record<string, McpServer>>;
  /**
   * What every child (a script's process, the tool host) is started under: on
   * a computer, bubblewrap with the systemd credentials directory hidden, so
   * only this process can read the enrollment's secrets; nothing elsewhere.
   */
  readonly sandbox: readonly string[];
  /** The agent's remote as its launcher set it up: git in this process pins it (`gitCommand`). Only on a computer. */
  readonly gitRemote?: TrustedRemote;
  /** The DevTools endpoint of the agent's browser. */
  readonly browserEndpoint: string;
  /** The image's browser busy directory, when the image watches it. */
  readonly browserBusy?: string;
  /** The image's snapshot of the browser's network, when it has one. */
  readonly browserNetwork?: string;
  /** In a script's process run by a wake's tool call: which, so its side effects are recorded in that run's session. */
  readonly invocation?: {
    readonly wakeId: string;
    readonly invocationId: string;
  };
};

/** Set by systemd when the unit loads credentials (`LoadCredential=`). */
const credentialsDirectory = 'CREDENTIALS_DIRECTORY';

/**
 * Bubblewrap's argv prefix: the enrollment's credentials hidden, and the
 * checkout's git config and hooks read-only, since git in the agent's
 * process reads them; the rest of the system as it is. The checkout and its
 * `.git` are mount points too, so a child can't move either aside and put
 * its own in their place (a mount point can't be renamed); that holds as
 * long as the workspace's parent can't be renamed either, as on a
 * computer, where it is the agent's home, itself a mount point under a
 * root-owned `/home`. The pid
 * namespace is shared on purpose (calls find their joins by pid): bwrap's
 * own user namespace already keeps a child out of the agent's
 * `/proc/<pid>/environ`, `root` and `mem`, and the agent's environment holds
 * no credentials anyway.
 */
export const hiding = (
  credentials: string,
  workspace: string
): readonly string[] => {
  const git = `${workspace}/.git`;
  const state = `${workspace}/state`;
  const stateRun = `${state}/run`;
  const accountManager = `${stateRun}/${accountManagerOwner}`;
  return [
    'bwrap',
    '--dev-bind',
    '/',
    '/',
    '--tmpfs',
    credentials,
    '--bind',
    workspace,
    workspace,
    // Pin every ancestor along state/run/account-manager so a sandboxed child
    // cannot rename a parent directory to move the tmpfs mount aside and
    // uncover what the agent's process keeps there (legacy token files, until
    // the process deletes them at startup).
    '--bind',
    state,
    state,
    '--bind',
    stateRun,
    stateRun,
    '--tmpfs',
    accountManager,
    '--bind',
    git,
    git,
    '--ro-bind',
    `${git}/config`,
    `${git}/config`,
    '--ro-bind-try',
    `${git}/hooks`,
    `${git}/hooks`,
    '--',
  ];
};

export type RunFiles = { readonly lastGood: string; readonly restart: string };

const McpServers = z.record(
  z.string().min(1),
  z.object({
    command: z.string().min(1),
    args: z.array(z.string()).optional(),
    env: z.record(z.string(), z.string()).optional(),
  })
);

const isHttpUrl = (text: string): boolean => {
  try {
    const { protocol } = new URL(text);
    return protocol === 'http:' || protocol === 'https:';
  } catch {
    return false;
  }
};
const nameSeparator = ',';

const invalid = (message: string): { kind: 'invalid'; message: string } => ({
  kind: 'invalid',
  message,
});

const notSet = (name: string) => invalid(`${name} is not set`);

const given = (environment: Environment, name: string): string | undefined => {
  const value = environment[name];
  return value === undefined || value === '' ? undefined : value;
};

const gitRemote = (
  environment: Environment
): Configured<TrustedRemote | undefined> => {
  const url = given(environment, variables.gitRemoteUrl);
  const credentialHelper = given(environment, variables.gitCredentialHelper);
  if (url === undefined && credentialHelper === undefined)
    return { kind: 'configured', value: undefined };
  if (url === undefined) return notSet(variables.gitRemoteUrl);
  if (credentialHelper === undefined)
    return notSet(variables.gitCredentialHelper);
  if (!isHttpUrl(url) || new URL(url).username !== '')
    return invalid(
      `${variables.gitRemoteUrl} is not an http(s) URL without credentials`
    );
  return { kind: 'configured', value: { url, credentialHelper } };
};

const credentialSource = (
  environment: Environment
): Configured<CredentialSource> => {
  const url = given(environment, variables.relayUrl);
  if (url !== undefined) {
    const token = given(environment, variables.relayToken);
    if (token === undefined) return notSet(variables.relayToken);
    const names = (given(environment, variables.credentialNames) ?? '')
      .split(nameSeparator)
      .filter((name) => name !== '');
    return {
      kind: 'configured',
      value: {
        kind: 'relayed',
        url,
        token,
        names,
        ...(given(environment, variables.webAppUrl) === undefined
          ? {}
          : { webApp: given(environment, variables.webAppUrl) }),
      },
    };
  }
  const file = given(environment, variables.credentialsFile);
  if (file === undefined) return notSet(variables.credentialsFile);
  return { kind: 'configured', value: { kind: 'file', file } };
};

const mcpServers = (
  text: string | undefined
): Configured<Readonly<Record<string, McpServer>>> => {
  if (text === undefined) return { kind: 'configured', value: {} };
  const json = (() => {
    try {
      return { parsed: true, value: JSON.parse(text) };
    } catch {
      return { parsed: false, value: undefined };
    }
  })();
  if (!json.parsed) return invalid(`${variables.mcpServers} is not JSON`);
  const servers = McpServers.safeParse(json.value);
  if (!servers.success)
    return invalid(
      `${variables.mcpServers} is not { name: { command, args?, env? } }: ${servers.error.message}`
    );
  return {
    kind: 'configured',
    value: Object.fromEntries(
      Object.entries(servers.data).map(([name, server]) => [
        name,
        { type: 'stdio', ...server },
      ])
    ),
  };
};

/** The agent's startup configuration from its environment. */
export const startup = (environment: Environment): Configured<Startup> => {
  const workspace = given(environment, variables.workspace);
  if (workspace === undefined) return notSet(variables.workspace);
  const credentials = credentialSource(environment);
  if (credentials.kind === 'invalid') return credentials;
  const servers = mcpServers(given(environment, variables.mcpServers));
  if (servers.kind === 'invalid') return servers;
  // Only on a computer (systemd credentials) do children run sandboxed.
  const hidden = given(environment, credentialsDirectory);
  const browser = given(environment, variables.browser) ?? defaultBrowser;
  if (!isHttpUrl(browser))
    return invalid(`${variables.browser} is not an http(s) URL`);
  const remote = gitRemote(environment);
  if (remote.kind === 'invalid') return remote;
  const busy = given(environment, variables.browserBusy);
  if (busy !== undefined && !busy.startsWith('/'))
    return invalid(`${variables.browserBusy} is not an absolute path`);
  const network = given(environment, variables.browserNetwork);
  if (network !== undefined && !network.startsWith('/'))
    return invalid(`${variables.browserNetwork} is not an absolute path`);
  return {
    kind: 'configured',
    value: {
      workspace,
      credentials: credentials.value,
      mcpServers: servers.value,
      sandbox: hidden === undefined ? [] : hiding(hidden, workspace),
      ...(remote.value === undefined ? {} : { gitRemote: remote.value }),
      browserEndpoint: browser,
      ...(busy === undefined ? {} : { browserBusy: busy }),
      ...(network === undefined ? {} : { browserNetwork: network }),
      ...invocationOf(environment),
    },
  };
};

const invocationOf = (
  environment: Environment
): Pick<Startup, 'invocation'> => {
  const wakeId = given(environment, variables.wake);
  const invocationId = given(environment, variables.invocation);
  return wakeId === undefined || invocationId === undefined
    ? {}
    : { invocation: { wakeId, invocationId } };
};

/** The files the running agent tells its launcher through: only `cli.ts run` needs them. */
export const runFiles = (environment: Environment): Configured<RunFiles> => {
  const lastGood = given(environment, variables.lastGood);
  if (lastGood === undefined) return notSet(variables.lastGood);
  const restart = given(environment, variables.restart);
  if (restart === undefined) return notSet(variables.restart);
  return { kind: 'configured', value: { lastGood, restart } };
};
