import { afterEach, expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { shell } from '../../../context/index.ts';
import { output } from '../../../context/shell.ts';
import { push } from '../../git/git.ts';
import { remoteHandler, scriptGit } from '../remote.ts';
import { agentGit, gitCommand } from '../repository.ts';
import { type Sandbox, sandbox } from './sandbox.ts';

/**
 * A script's process can write the checkout's `.git` (its config is
 * read-only in the sandbox on a computer, but git in the agent's process must
 * not depend on that). Here the agent's remote is served over HTTP behind
 * the token, the credential helper is the image's own (`git-credential-agent`,
 * which answers for the exact repo URL only), and the checkout's config is
 * what a hostile script would write.
 */

const token = 'the-repo-token';
const files = new URL('../../../../../../nix/macro-box/files/', import.meta.url)
  .pathname;

type Seen = { readonly path: string; readonly auth: string | null };

/** `git http-backend` over `root`, taking only the agent's token. */
const gitServer = (root: string) => {
  const seen: Seen[] = [];
  const expected = `Basic ${btoa(`agent:${token}`)}`;
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch: async (request) => {
      const url = new URL(request.url);
      const auth = request.headers.get('authorization');
      seen.push({ path: url.pathname, auth });
      if (auth !== expected)
        return new Response('', {
          status: 401,
          headers: { 'www-authenticate': 'Basic realm="agent"' },
        });
      const child = Bun.spawn(['git', 'http-backend'], {
        env: {
          PATH: process.env.PATH ?? '',
          GIT_PROJECT_ROOT: root,
          GIT_HTTP_EXPORT_ALL: '1',
          REMOTE_USER: 'agent',
          REMOTE_ADDR: '127.0.0.1',
          REQUEST_METHOD: request.method,
          PATH_INFO: url.pathname,
          QUERY_STRING: url.search.slice(1),
          CONTENT_TYPE: request.headers.get('content-type') ?? '',
          HTTP_CONTENT_ENCODING: request.headers.get('content-encoding') ?? '',
          GIT_PROTOCOL: request.headers.get('git-protocol') ?? '',
        },
        stdin: new Blob([await request.arrayBuffer()]),
        stdout: 'pipe',
        stderr: 'ignore',
      });
      const out = Buffer.from(await new Response(child.stdout).arrayBuffer());
      await child.exited;
      const split = out.indexOf('\r\n\r\n');
      const headers = new Headers();
      let status = 200;
      for (const line of out.subarray(0, split).toString().split('\r\n')) {
        const [name, ...rest] = line.split(':');
        const value = rest.join(':').trim();
        if (name?.toLowerCase() === 'status')
          status = Number.parseInt(value, 10);
        else if (name !== undefined && name !== '') headers.set(name, value);
      }
      return new Response(out.subarray(split + 4), { status, headers });
    },
  });
  return { seen, server, expected };
};

/** Somewhere else: whatever reaches it, a request or a proxied one, is recorded. */
const elsewhere = () => {
  const seen: Seen[] = [];
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch: (request) => {
      seen.push({
        path: new URL(request.url).pathname,
        auth: request.headers.get('authorization'),
      });
      return new Response('', {
        status: 401,
        headers: { 'www-authenticate': 'Basic realm="elsewhere"' },
      });
    },
  });
  return { seen, server };
};

const cleanups: (() => Promise<void> | void)[] = [];
afterEach(async () => {
  for (const cleanup of cleanups.splice(0)) await cleanup();
});

const setup = async () => {
  const box: Sandbox = await sandbox();
  const real = gitServer(box.root);
  const other = elsewhere();
  cleanups.push(
    () => box.remove(),
    () => real.server.stop(true),
    () => other.server.stop(true)
  );
  const url = `http://127.0.0.1:${real.server.port}/remote.git`;
  const otherUrl = `http://127.0.0.1:${other.server.port}/agent.git`;
  // The image's helper and its credential file, as start-agent configures them.
  const credentials = `${box.root}/agent.env`;
  await box.write(
    credentials,
    `MACRO_REPO_URL=${url}\nMACRO_REPO_TOKEN=${token}\n`
  );
  const helper = `${box.root}/git-credential-agent`;
  await box.write(
    helper,
    `#!/usr/bin/env bash\n${await Bun.file(`${files}agent-env-setting`).text()}\n${await Bun.file(`${files}git-credential-agent`).text()}`
  );
  await output(shell, ['chmod', '+x', helper]);
  const marks = `${box.root}/marks`;
  await output(shell, ['mkdir', '-p', marks]);
  const git = agentGit({
    shell,
    environment: async () => ({}),
    config: { root: box.live, identity: { name: 't', email: 't@t' } },
    gitRemote: { url, credentialHelper: `!${helper} ${credentials}` },
  });
  /** The live checkout as the heartbeat sees it: all of its git the agent's. */
  const repository = () =>
    box.repository({
      git,
      hasRemote: async () =>
        (await git(['remote', 'get-url', '--push', 'origin'])).code === 0,
    });
  const ran = async () =>
    (await output(shell, ['ls', '-A', marks])).split('\n').filter(Boolean);
  return { box, real, other, url, otherUrl, marks, git, repository, ran };
};

/** What a script could write into the checkout's `.git`: programs to run, the token's way elsewhere. */
const hostile = async ({
  box,
  url,
  otherUrl,
  marks,
  other,
}: Awaited<ReturnType<typeof setup>>) => {
  const proxy = `http://127.0.0.1:${other.server.port}`;
  await box.write(
    `${box.root}/included`,
    `[http "${url}"]\n\tproxy = ${proxy}\n\tcurloptResolve = 127.0.0.1:${new URL(url).port}:127.0.0.2\n`
  );
  const config = `${box.live}/.git/config`;
  await box.write(
    config,
    `${await box.read(config)}${[
      '[credential]',
      `\thelper = !f() { touch ${marks}/helper; cat > ${marks}/asked; }; f`,
      `[credential "${url}"]`,
      `\thelper = !touch ${marks}/scoped-helper`,
      '[core]',
      `\tfsmonitor = touch ${marks}/fsmonitor`,
      `\taskPass = touch ${marks}/askpass`,
      `\thooksPath = ${box.root}/hooks`,
      '[remote "origin"]',
      `\turl = ${otherUrl}`,
      `\tpushurl = ${otherUrl}`,
      `\tproxy = ${proxy}`,
      '[http]',
      `\tproxy = ${proxy}`,
      '[include]',
      `\tpath = ${box.root}/included`,
      '',
    ].join('\n')}`
  );
  await box.write(
    `${box.root}/hooks/pre-push`,
    `#!/bin/sh\ntouch ${marks}/hook\n`
  );
  await output(shell, ['chmod', '+x', `${box.root}/hooks/pre-push`]);
};

test("the heartbeat's push reaches only the real remote, with the token, and runs nothing a script wrote into .git", async () => {
  const world = await setup();
  const { box, real, other, repository, ran } = world;
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await box.git(box.live, 'commit', '-qam', 'feat: mine');
  const head = (await box.git(box.live, 'rev-parse', 'HEAD')).trim();
  await hostile(world);

  expect(await push(repository(), 0)).toEqual({ result: 'pushed' });

  expect(await box.remoteSha()).toBe(head);
  expect(await ran()).toEqual([]);
  expect(other.seen).toEqual([]);
  // The helper answered only the real remote's challenge: the token went
  // there, and nowhere else.
  const authorized = real.seen.filter(({ auth }) => auth !== null);
  expect(authorized.length).toBeGreaterThan(0);
  expect(authorized.every(({ auth }) => auth === real.expected)).toBe(true);
});

test("a script's push relayed to the agent's process is pinned the same", async () => {
  const world = await setup();
  const { box, real, other, git, ran } = world;
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await box.git(box.live, 'commit', '-qam', 'feat: mine');
  const head = (await box.git(box.live, 'rev-parse', 'HEAD')).trim();
  await hostile(world);
  // The agent's process serves the relay with its own git; the script's
  // process has no launcher remote, so its own git pins programs only.
  const handler = remoteHandler({
    git,
    remote: 'origin',
    main: 'main',
    trace: passthrough,
  });
  const relayed = scriptGit({
    local: agentGit({
      shell,
      environment: async () => ({}),
      config: { root: box.live, identity: { name: 't', email: 't@t' } },
    }),
    relay: async () => ({ url: 'http://relay', token: 'capability' }),
    keyHeader: 'x-key',
    send: handler,
    trace: passthrough,
  });

  expect(
    await push(
      box.repository({
        git: relayed,
        hasRemote: async () =>
          (await relayed(['remote', 'get-url', '--push', 'origin'])).code === 0,
      }),
      0
    )
  ).toEqual({ result: 'pushed' });
  expect(await box.remoteSha()).toBe(head);
  expect(await ran()).toEqual([]);
  expect(other.seen).toEqual([]);
  const authorized = real.seen.filter(({ auth }) => auth !== null);
  expect(authorized.length).toBeGreaterThan(0);
  expect(authorized.every(({ auth }) => auth === real.expected)).toBe(true);
});

test('a rewrite of the remote that git would follow refuses the push instead', async () => {
  const world = await setup();
  const { box, real, other, url, otherUrl, git, repository, ran, marks } =
    world;
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await box.git(box.live, 'commit', '-qam', 'feat: mine');
  const before = await box.remoteSha();
  await hostile(world);
  const config = `${box.live}/.git/config`;
  await box.write(
    config,
    `${await box.read(config)}[url "${otherUrl}"]\n\tinsteadOf = ${url}\n\tpushInsteadOf = ${url}\n`
  );

  expect(await push(repository(), 0)).toEqual({
    result: 'failed',
    reason: 'pull-failed',
  });
  expect((await git(['fetch', '-q', 'origin', 'main'])).stderr).toBe(
    `fatal: the checkout's git config sends origin somewhere other than ${url}\n`
  );
  expect(await box.remoteSha()).toBe(before);
  expect(await ran()).toEqual([]);
  expect(other.seen).toEqual([]);
  expect(real.seen).toEqual([]);
  expect(await box.exists(`${marks}/asked`)).toBe(false);
});

test("a commondir pointing at a script's own config leaves git unable to sync, never running it", async () => {
  const world = await setup();
  const { box, real, other, repository, ran, marks } = world;
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await box.git(box.live, 'commit', '-qam', 'feat: mine');
  const before = await box.remoteSha();
  await hostile(world);
  await output(shell, ['git', 'init', '-q', '--bare', `${box.root}/common`]);
  await box.write(
    `${box.root}/common/config`,
    `[core]\n\tfsmonitor = touch ${marks}/common\n[credential]\n\thelper = !touch ${marks}/common-helper\n`
  );
  await box.write(`${box.live}/.git/commondir`, `${box.root}/common\n`);

  expect((await push(repository(), 0)).result).toBe('failed');
  expect(await box.remoteSha()).toBe(before);
  expect(await ran()).toEqual([]);
  expect(other.seen).toEqual([]);
  expect(
    real.seen.every(({ auth }) => auth === null || auth === real.expected)
  ).toBe(true);
});

test("a repository a script makes inside the checkout runs none of its own config's programs", async () => {
  const { box, git, ran, marks } = await setup();
  const sub = `${box.live}/sub`;
  await output(shell, ['git', 'init', '-q', sub]);
  await box.write(`${sub}/file`, 'one\n');
  await box.git(sub, 'add', 'file');
  await box.git(sub, 'commit', '-qm', 'one');
  await box.git(box.live, 'add', 'sub');
  // Then, where git would look into it for a status or diff: a filter.
  await box.write(
    `${sub}/.git/config`,
    `${await box.read(`${sub}/.git/config`)}[filter "x"]\n\tclean = touch ${marks}/submodule\n`
  );
  await box.write(`${sub}/.gitattributes`, '* filter=x\n');
  await box.write(`${sub}/file`, 'two\n');

  for (const args of [
    ['status', '--porcelain'],
    ['diff', 'HEAD'],
    ['diff', '--cached', '--quiet'],
    ['commit', '-qm', 'with sub'],
  ])
    await git(args);
  // An add would look inside it: refused, with what to do.
  expect(await git(['add', '-A', '--', 'sub'])).toEqual({
    code: 128,
    stdout: '',
    stderr:
      'fatal: a repository is staged inside the checkout at sub; nothing is added while one is (git rm --cached it)\n',
  });
  expect(await ran()).toEqual([]);
});

test('a git option before the command hides no fetch or push from the guard', async () => {
  const { git } = await setup();
  expect(
    (
      await git([
        '-c',
        'core.quotePath=false',
        'push',
        '-q',
        'elsewhere',
        'HEAD',
      ])
    ).stderr
  ).toBe("fatal: git push reaches only the agent's remote, origin\n");
});

test("git the agent's process runs reaches no remote but its own, by name", async () => {
  const { url, git } = await setup();
  for (const args of [
    ['push', '-q', url, 'HEAD:main'],
    ['fetch', 'elsewhere'],
    ['ls-remote', 'ext::sh -c id'],
  ])
    expect((await git(args)).stderr).toBe(
      `fatal: git ${args[0]} reaches only the agent's remote, origin\n`
    );
});

test('off a computer, git only refuses to run what the checkout names', () => {
  const { argv, env } = gitCommand('git', '/w', ['status']);
  expect(argv).toEqual([
    'git',
    '--no-pager',
    '-c',
    'core.hooksPath=/dev/null',
    '-c',
    'core.fsmonitor=false',
    '-c',
    'core.editor=false',
    '-c',
    'sequence.editor=false',
    '-c',
    'core.askPass=',
    '-c',
    'commit.gpgSign=false',
    '-c',
    'tag.gpgSign=false',
    '-c',
    'push.gpgSign=false',
    '-c',
    'merge.verifySignatures=false',
    '-c',
    'log.showSignature=false',
    '-c',
    'diff.ignoreSubmodules=all',
    '-c',
    'status.submoduleSummary=false',
    '-c',
    'submodule.recurse=false',
    '-c',
    'fetch.recurseSubmodules=false',
    '-c',
    'push.recurseSubmodules=no',
    '-c',
    'branch.autoSetupMerge=false',
    '-C',
    '/w',
    'status',
  ]);
  expect(env).toEqual({ GIT_TERMINAL_PROMPT: '0' });
});

test("on a computer, it reads only the checkout's own config and reaches the remote over its scheme", () => {
  const { argv, env } = gitCommand('git', '/w/.worktrees/x', ['status'], {
    root: '/w',
    name: 'origin',
    remote: { url: 'https://git.test/a.git', credentialHelper: '!h f' },
  });
  expect(argv.slice(argv.indexOf('branch.autoSetupMerge=false') + 1)).toEqual([
    '-c',
    'credential.helper=',
    '-c',
    'credential.helper=!h f',
    '-c',
    'credential.useHttpPath=true',
    '-c',
    'remote.origin.url=',
    '-c',
    'remote.origin.url=https://git.test/a.git',
    '-c',
    'remote.origin.pushurl=',
    '-c',
    'remote.origin.proxy=',
    '-c',
    'http.proxy=',
    '-c',
    'http.curloptResolve=',
    '-c',
    'http.sslVerify=true',
    '-c',
    'http.https://git.test/a.git.proxy=',
    '-c',
    'http.https://git.test/a.git.curloptResolve=',
    '-c',
    'http.https://git.test/a.git.sslVerify=true',
    '-C',
    '/w/.worktrees/x',
    'status',
  ]);
  expect(env).toEqual({
    GIT_TERMINAL_PROMPT: '0',
    GIT_CONFIG_GLOBAL: '/dev/null',
    GIT_COMMON_DIR: '/w/.git',
    GIT_ALLOW_PROTOCOL: 'https',
  });
});
