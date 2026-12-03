/**
 * Git's trips to the agent's remote from a script's process. A script runs
 * under the sandbox, which hides the enrollment's credentials, so the
 * launcher's credential helper has nothing to answer with there and every
 * fetch and push fails to authenticate. They go to the agent's process
 * instead, over the relay at `/local/git/run`, which runs them in the live
 * checkout as it runs its own. It runs only a fetch or a push to the agent's
 * remote, with no option that names a program and no forced move of main.
 */
import { errorMessage } from '@macro-inc/muppet/core/error';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import type { Ran } from '../../context/shell.ts';
import type { Git } from './repository.ts';

/** The name the agent's process serves its remote's git under (`/local/git`). */
export const routeName = 'git';
const runPath = 'run';
/** The script's call (`scriptGit`) and the agent's run of it (`remoteHandler`): one trace, by traceparent. */
const relaySpan = 'agent.git.relay';
const traceparentHeader = 'traceparent';
const runSpan = 'agent.git.remote';

/** The git commands that reach the remote, and the options each may take. */
const allowed: Readonly<Record<string, ReadonlySet<string>>> = {
  fetch: new Set(['-q', '--quiet']),
  push: new Set(['-q', '--quiet', '--force', '--delete']),
};

/** A ref, or `source:destination`; a leading `+` forces it. */
const refspec = /^(\+?)([\w.][\w./-]*)(?::([\w.][\w./-]*))?$/;

/** Whether git needs the remote, and so the agent's credentials, for `args`. */
export const reachesRemote = (args: readonly string[]): boolean =>
  args[0] !== undefined && Object.hasOwn(allowed, args[0]);

/** A branch's full name on the remote: `refs/heads/<name>`, no `.` or empty part. */
const branchRefName = /^refs\/heads\/([\w-][\w.-]*(?:\/[\w-][\w.-]*)*)$/;

/**
 * Why the agent's process won't run `args` for a script, or undefined if it
 * will: a fetch or push to `remote`, with only the options above, whose
 * refspecs are plain refs. A push names what it updates. One that forces or
 * deletes names each branch in full (`refs/heads/<name>`), never `main`: git
 * would resolve a short name, `HEAD` or no refspec at all to `main` itself.
 */
export const refusal = (
  args: readonly string[],
  { remote, main }: { readonly remote: string; readonly main: string }
): string | undefined => {
  const [command, ...rest] = args;
  const options = command === undefined ? undefined : allowed[command];
  if (command === undefined || options === undefined)
    return 'only a fetch or a push reaches the remote';
  const flags = rest.filter((arg) => arg.startsWith('-'));
  const [to, ...refs] = rest.filter((arg) => !arg.startsWith('-'));
  const unknown = flags.find((flag) => !options.has(flag));
  if (unknown !== undefined) return `git ${command} can't take ${unknown} here`;
  if (to !== remote) return `git ${command} goes only to ${remote}`;
  if (command === 'push' && refs.length === 0)
    return 'a push names what it updates';
  const rewrites =
    command === 'push' &&
    flags.some((flag) => flag === '--force' || flag === '--delete');
  for (const ref of refs) {
    const parts = refspec.exec(ref);
    if (parts === null) return `${ref} isn't a ref`;
    const [, forced, source, destination] = parts;
    if (command === 'push' && forced === '+')
      return 'a push is forced with --force, never +';
    if (!rewrites) continue;
    const branch = branchRefName.exec(destination ?? source ?? '')?.[1];
    if (branch === undefined)
      return `a forced push or delete names each branch in full (refs/heads/<name>), not ${ref}`;
    if (branch === main) return `${main} is never forced or deleted`;
  }
  return undefined;
};

const RequestSchema = z.object({ args: z.array(z.string()).min(1) });

const AnswerSchema = z.union([
  z.object({
    ok: z.literal(true),
    code: z.number(),
    stdout: z.string(),
    stderr: z.string(),
  }),
  z.object({ ok: z.literal(false), error: z.string() }),
]);

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

/** The agent's side: runs a script's fetch or push with `git`, its own, at `/local/git/run`. */
export const remoteHandler =
  ({
    git,
    remote,
    main,
    trace,
  }: {
    readonly git: Git;
    readonly remote: string;
    readonly main: string;
    readonly trace: Trace;
  }) =>
  async (request: Request): Promise<Response> => {
    const path = new URL(request.url).pathname.split('/').slice(3).join('/');
    if (path !== runPath)
      return json(404, { ok: false, error: 'no such git route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'running git takes POST' });
    const parsed = RequestSchema.safeParse(
      await request.json().catch(() => undefined)
    );
    if (!parsed.success)
      return json(400, {
        ok: false,
        error: `not a git command: ${parsed.error.message}`,
      });
    const { args } = parsed.data;
    return trace(
      runSpan,
      async (span) => {
        span.set('agent.git.command', args[0] ?? '');
        const refused = refusal(args, { remote, main });
        if (refused !== undefined) {
          span.fail?.('refused');
          return json(400, { ok: false, error: refused });
        }
        const ran = await git(args);
        span.set('agent.git.exit_code', ran.code);
        if (ran.code !== 0) span.fail?.('git-failed');
        return json(200, { ok: true, ...ran });
      },
      request.headers.get(traceparentHeader) ?? undefined
    );
  };

/**
 * The script's side: git that runs locally, except what reaches the remote,
 * which the agent's process runs (`remoteHandler`). That always runs in the
 * live checkout with the agent's environment, so it takes neither a `cwd`
 * nor an `env`.
 */
export const scriptGit = ({
  local,
  relay,
  keyHeader,
  send,
  trace,
}: {
  /** Git in this process: everything that stays in the checkout. */
  readonly local: Git;
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  /** The header the relay's capability travels in. */
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
  readonly trace: Trace;
}): Git => {
  // Failed as git fails, so the callers' own handling of a failed fetch or
  // push (retry on the next commit, refuse a landing) applies.
  const failed = (why: string): Ran => ({
    code: 128,
    stdout: '',
    stderr: `fatal: ${why}\n`,
  });
  const ask = async (
    args: readonly string[],
    parent: string | undefined
  ): Promise<Response> => {
    const { url, token } = await relay();
    return send(
      new Request(`${url}/local/${routeName}/${runPath}`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          [keyHeader]: token,
          ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
        },
        body: JSON.stringify({ args }),
      })
    );
  };
  const forward = (args: readonly string[]): Promise<Ran> =>
    trace(relaySpan, async (span) => {
      span.set('agent.git.command', args[0] ?? '');
      const ran = await answered(args, span.traceparent());
      span.set('agent.git.exit_code', ran.code);
      if (ran.code !== 0) span.fail?.('git-failed');
      return ran;
    });
  const answered = async (
    args: readonly string[],
    parent: string | undefined
  ): Promise<Ran> => {
    const response = await ask(args, parent).catch((error: unknown) => error);
    if (!(response instanceof Response))
      return failed(
        `can't reach your agent's process for git ${args[0]}: ${errorMessage(response)}`
      );
    const answer = AnswerSchema.safeParse(
      await response.json().catch(() => undefined)
    );
    if (!answer.success)
      return failed(
        `your agent's process didn't answer for git ${args[0]} (HTTP ${response.status})`
      );
    if (!answer.data.ok) return failed(answer.data.error);
    const { code, stdout, stderr } = answer.data;
    return { code, stdout, stderr };
  };
  return async (args, options = {}) => {
    if (!reachesRemote(args)) return local(args, options);
    if (options.cwd !== undefined || options.env !== undefined)
      throw new Error(
        `git ${args[0]} runs in your agent's process, in the live checkout with its environment`
      );
    return forward(args);
  };
};
