/**
 * The agent's own repository, as the code that commits and lands sees it: git
 * run in the live checkout as the agent, and the lock that makes one of them
 * run at a time.
 *
 * The remote is the agent's repository in Macro, which its owner can push to
 * too. Every commit on main pulls it with --rebase before pushing, so the
 * owner's edits reach the live checkout and the history stays linear. Code
 * the owner pushes takes effect at the next restart, like a landing's.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/trace.ts';
import type { Ran, Shell } from '../../context/shell.ts';
import type { TrustedRemote } from '../../context/startup.ts';
import { settings } from './config.ts';

/** Runs git in the repository, as the agent. */
export type Git = (
  args: readonly string[],
  options?: {
    readonly cwd?: string;
    /** Added to git's environment, e.g. `GIT_OPTIONAL_LOCKS=0` for a read. */
    readonly env?: Readonly<Record<string, string>>;
  }
) => Promise<Ran>;

/** The remote SHA a pull last conflicted on, once the owner has been told. Cleared when a pull goes through. */
export type Marker = {
  readonly read: () => Promise<string | undefined>;
  readonly write: (sha: string) => Promise<void>;
  readonly clear: () => Promise<void>;
};

export type Held = { readonly release: () => void };

export type Repository = {
  readonly git: Git;
  readonly remote: string;
  readonly main: string;
  /** Whether there is a remote to pull from and push to. Without one, everything stays local and nothing alarms. */
  readonly hasRemote: () => Promise<boolean>;
  /** One line to the owner. */
  readonly dm: (text: string) => Promise<void>;
  readonly marker: Marker;
  /** Takes the git lock, waiting up to `waitMs`. Undefined if it stayed busy. */
  readonly hold: (waitMs: number) => Promise<Held | undefined>;
  readonly clock: Pick<Clock, 'now' | 'sleep'>;
  readonly log: (line: string) => Promise<void>;
  /** The agent's spans: each library commit and each sync is one. */
  readonly trace: Trace;
};

/** The remote's main as the last pull or push saw it. */
export const upstreamRef = ({
  remote,
  main,
}: Pick<Repository, 'remote' | 'main'>): string =>
  `refs/remotes/${remote}/${main}`;

export const branchRef = (branch: string): string => `refs/heads/${branch}`;

/** `owner/name` from a GitHub remote's URL, or undefined if it isn't one. */
export const githubRepo = (url: string): string | undefined =>
  /github\.com[/:]([\w.-]+\/[\w.-]+?)(?:\.git)?\/?\s*$/.exec(url)?.[1];

/** What git in the agent's process trusts: the checkout's `.git` and its remote. */
export type GitTrust = {
  /** The live checkout, whose `.git` holds the config the launcher wrote. */
  readonly root: string;
  /** The remote's name (`settings.remote`). */
  readonly name: string;
  readonly remote: TrustedRemote;
};

/** What git trusts in `base`'s process: on a computer, its checkout and remote; elsewhere nothing to pin. */
export const gitTrustOf = ({
  config,
  gitRemote,
}: {
  readonly config: { readonly root: string };
  readonly gitRemote?: TrustedRemote;
}): GitTrust | undefined =>
  gitRemote === undefined
    ? undefined
    : { root: config.root, name: settings.remote, remote: gitRemote };

/** A git command to run: its argv, and what its environment must hold, over the caller's. */
export type GitInvocation = {
  readonly argv: string[];
  readonly env: Readonly<Record<string, string>>;
};

/**
 * Settings that name a program, from git's command line, which outranks the
 * checkout's config: a script can write that config (and hooks), and git in
 * the agent's process would run what it names with the runtime's
 * environment. Hooks never run; nothing waits on an editor, a pager or a
 * password prompt; nothing signs or checks a signature (`gpg.program`).
 */
const programPins = [
  'core.hooksPath=/dev/null',
  'core.fsmonitor=false',
  'core.editor=false',
  'sequence.editor=false',
  // Empty: no askpass program, so a credential the helper didn't give fails.
  'core.askPass=',
  'commit.gpgSign=false',
  'tag.gpgSign=false',
  'push.gpgSign=false',
  'merge.verifySignatures=false',
  'log.showSignature=false',
  // A branch made from a remote one writes no upstream into the config,
  // which is read-only to a script (`hiding`).
  'branch.autoSetupMerge=false',
];

/**
 * On a computer, what reaches the remote, pinned too: only the launcher's
 * helper (the empty entry drops every helper the config lists, URL-scoped
 * ones included), only the trusted URL for the remote, no proxy and no
 * resolve override, TLS verified. `http.<url>.*` settings outrank
 * unscoped ones however late they come, so each is pinned for the URL too.
 */
const remotePins = ({ name, remote }: GitTrust): string[] => [
  'credential.helper=',
  `credential.helper=${remote.credentialHelper}`,
  'credential.useHttpPath=true',
  `remote.${name}.url=`,
  `remote.${name}.url=${remote.url}`,
  `remote.${name}.pushurl=`,
  `remote.${name}.proxy=`,
  ...['', `${remote.url}.`].flatMap((scope) => [
    `http.${scope}proxy=`,
    `http.${scope}curloptResolve=`,
    `http.${scope}sslVerify=true`,
  ]),
];

/**
 * A git command in `directory`, run so the checkout's config can't make it
 * run a program (`programPins`). On a computer (`trust`), it also reads no
 * config but the system's and the checkout's own `.git/config`, never a
 * `commondir` a script points elsewhere, and reaches only the trusted
 * remote, over its own scheme (`GIT_ALLOW_PROTOCOL` outranks config, so no
 * `ext::` or remote helper either).
 */
export const gitCommand = (
  git: string,
  directory: string,
  args: readonly string[],
  trust?: GitTrust
): GitInvocation => ({
  argv: [
    git,
    '--no-pager',
    ...[
      ...programPins,
      ...(trust === undefined ? [] : remotePins(trust)),
    ].flatMap((pin) => ['-c', pin]),
    '-C',
    directory,
    ...args,
  ],
  env: {
    GIT_TERMINAL_PROMPT: '0',
    ...(trust === undefined
      ? {}
      : {
          GIT_CONFIG_GLOBAL: '/dev/null',
          GIT_COMMON_DIR: `${trust.root}/.git`,
          GIT_ALLOW_PROTOCOL: new URL(trust.remote.url).protocol.slice(0, -1),
        }),
  },
});

/** The git commands that reach a remote, which `guardRemote` checks. */
const remoteCommands: ReadonlySet<string> = new Set([
  'fetch',
  'push',
  'pull',
  'ls-remote',
]);

/**
 * `git` that, before reaching the remote, checks that the checkout's config
 * doesn't send it elsewhere: `url.<base>.insteadOf` (and `pushInsteadOf`)
 * rewrite even a URL pinned on the command line, as the config's own
 * entries win a tie. The credential helper answers for the trusted URL
 * only, so a rewrite never carries the token; this keeps the agent's
 * commits from going anywhere else. A command naming another remote, or a
 * URL, is refused.
 */
export const guardRemote =
  (git: Git, trust: GitTrust): Git =>
  async (args, options) => {
    if (!remoteCommands.has(args[0] ?? '')) return git(args, options);
    const refused = (why: string): Ran => ({
      code: 128,
      stdout: '',
      stderr: `fatal: ${why}\n`,
    });
    const target = args.slice(1).find((arg) => !arg.startsWith('-'));
    if (target !== trust.name)
      return refused(
        `git ${args[0]} reaches only the agent's remote, ${trust.name}`
      );
    for (const push of [false, true]) {
      const urls = await git([
        'remote',
        'get-url',
        ...(push ? ['--push'] : []),
        '--all',
        trust.name,
      ]);
      const lines = urls.stdout.split('\n').filter((line) => line !== '');
      if (
        urls.code !== 0 ||
        lines.length !== 1 ||
        lines[0] !== trust.remote.url
      )
        return refused(
          `the checkout's git config sends ${trust.name} somewhere other than ${trust.remote.url}`
        );
    }
    return git(args, options);
  };

/**
 * Git in the live checkout as the agent: its identity from its settings, and
 * on a computer what it trusts pinned (`gitCommand`) and its remote checked
 * (`guardRemote`). The agent's own git, and the git it runs for a script's
 * relayed fetch or push (`remote.ts`).
 */
export const agentGit = (context: {
  readonly shell: Pick<Shell, 'run'>;
  readonly environment: () => Promise<
    Readonly<Record<string, string | undefined>>
  >;
  readonly config: {
    readonly root: string;
    readonly identity: { readonly name: string; readonly email: string };
  };
  readonly gitRemote?: TrustedRemote;
}): Git => {
  const { config } = context;
  const trust = gitTrustOf(context);
  // TypeScript 7.1.0-beta drops the contextual type of a destructured
  // parameter with a default (fixed in 7.1 nightlies); annotate until 7.1 ships.
  const run: Git = async (args, { cwd, env }: Parameters<Git>[1] = {}) => {
    const { argv, env: pinned } = gitCommand(
      settings.git,
      cwd ?? config.root,
      args,
      trust
    );
    return context.shell.run(argv, {
      env: {
        ...(await context.environment()),
        ...env,
        GIT_AUTHOR_NAME: config.identity.name,
        GIT_AUTHOR_EMAIL: config.identity.email,
        GIT_COMMITTER_NAME: config.identity.name,
        GIT_COMMITTER_EMAIL: config.identity.email,
        ...pinned,
      },
    });
  };
  return trust === undefined ? run : guardRemote(run, trust);
};
