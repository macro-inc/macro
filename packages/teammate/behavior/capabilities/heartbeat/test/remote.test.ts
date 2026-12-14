import { afterEach, expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { push } from '../../git/git.ts';
import { reachesRemote, refusal, remoteHandler, scriptGit } from '../remote.ts';
import type { Git } from '../repository.ts';
import { type Sandbox, sandbox } from './sandbox.ts';

const made: Sandbox[] = [];
const setup = async (): Promise<Sandbox> => {
  const box = await sandbox();
  made.push(box);
  return box;
};
afterEach(async () => {
  for (const box of made.splice(0)) await box.remove();
});

const keyHeader = 'x-key';
const places = { remote: 'origin', main: 'main' };

/**
 * Git as a script's process runs it: the remote won't take it, since a
 * script's cleared environment leaves the helper nothing to answer with.
 * Here the remote's URL is rewritten to one that isn't there.
 */
const sandboxed =
  (box: Sandbox): Git =>
  (args, { cwd, env }: Parameters<Git>[1] = {}) =>
    box.raw(cwd ?? box.live, args, {
      ...env,
      GIT_CONFIG_COUNT: '1',
      GIT_CONFIG_KEY_0: `url.${box.root}/unreachable.git.insteadOf`,
      GIT_CONFIG_VALUE_0: box.remote,
    });

/** A script's git wired straight to the agent's handler, as the relay would. */
const wired = (local: Git, agent: Git) => {
  const handler = remoteHandler({ git: agent, ...places, trace: passthrough });
  const seen: { readonly url: string; readonly key: string | null }[] = [];
  const git = scriptGit({
    local,
    relay: async () => ({ url: 'http://relay', token: 'secret' }),
    keyHeader,
    trace: passthrough,
    send: async (request) => {
      seen.push({ url: request.url, key: request.headers.get(keyHeader) });
      return handler(request);
    },
  });
  return { git, seen };
};

test("a script's push reaches the remote through the agent's process, though the script's own git can't", async () => {
  const box = await setup();
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await box.git(box.live, 'commit', '-qam', 'feat: mine');
  const head = (await box.git(box.live, 'rev-parse', 'HEAD')).trim();

  // The script's git alone: the fetch before the push fails, as it did live.
  expect(await push(box.repository({ git: sandboxed(box) }), 0)).toEqual({
    result: 'failed',
    reason: 'pull-failed',
  });
  expect(await box.remoteSha()).not.toBe(head);

  const { git, seen } = wired(sandboxed(box), box.repository().git);
  expect(await push(box.repository({ git }), 0)).toEqual({
    result: 'pushed',
  });
  expect(await box.remoteSha()).toBe(head);
  expect(seen.map(({ url }) => url)).toEqual([
    'http://relay/local/git/run',
    'http://relay/local/git/run',
  ]);
  expect(seen.every(({ key }) => key === 'secret')).toBe(true);
});

test('only a fetch or a push reaches the remote; the rest stays in the script', async () => {
  const box = await setup();
  const agent: string[][] = [];
  const { git, seen } = wired(sandboxed(box), async (args) => {
    agent.push([...args]);
    return { code: 0, stdout: '', stderr: '' };
  });
  expect((await git(['rev-parse', 'HEAD'])).code).toBe(0);
  expect(seen).toEqual([]);
  await git(['fetch', '-q', 'origin', 'main']);
  expect(agent).toEqual([['fetch', '-q', 'origin', 'main']]);
  expect(reachesRemote(['pull'])).toBe(false);
  expect(reachesRemote(['push'])).toBe(true);
});

test("a fetch or push runs in the agent's checkout, as the agent, so it takes no cwd or env", async () => {
  const box = await setup();
  const { git } = wired(sandboxed(box), box.repository().git);
  await expect(
    git(['fetch', '-q', 'origin', 'main'], { cwd: box.other })
  ).rejects.toThrow("runs in your agent's process");
  await expect(
    git(['push', '-q', 'origin', 'HEAD:main'], { env: { A: 'b' } })
  ).rejects.toThrow("runs in your agent's process");
});

test('the agent runs what its own code sends the remote', () => {
  for (const args of [
    ['fetch', '-q', 'origin', '+refs/heads/main:refs/remotes/origin/main'],
    ['fetch', '--quiet', 'origin', 'main'],
    ['push', '-q', 'origin', 'HEAD:main'],
    ['push', '-q', '--force', 'origin', '0a1b2c:refs/heads/feat'],
    ['push', '-q', 'origin', '--delete', 'refs/heads/feat'],
  ])
    expect(refusal(args, places)).toBeUndefined();
});

test("what the agent's process won't run, or a relay that doesn't answer, fails as git does", async () => {
  const box = await setup();
  const refused = wired(sandboxed(box), box.repository().git);
  expect(
    await refused.git(['push', '-q', '--force', 'origin', 'HEAD:main'])
  ).toEqual({
    code: 128,
    stdout: '',
    stderr:
      'fatal: a forced push or delete names each branch in full (refs/heads/<name>), not HEAD:main\n',
  });
  const unreachable = scriptGit({
    local: sandboxed(box),
    relay: async () => ({ url: 'http://relay', token: 'secret' }),
    keyHeader,
    trace: passthrough,
    send: async () => {
      throw new Error('connection refused');
    },
  });
  expect(await unreachable(['fetch', '-q', 'origin', 'main'])).toEqual({
    code: 128,
    stdout: '',
    stderr:
      "fatal: can't reach your agent's process for git fetch: connection refused\n",
  });
  // A script's git.push reports it as a failed push, to retry.
  expect(await push(box.repository({ git: unreachable }), 0)).toEqual({
    result: 'failed',
    reason: 'pull-failed',
  });
});

test('and nothing that runs a program, goes elsewhere, or forces or deletes main', () => {
  expect(
    [
      ['status'],
      ['pull', 'origin', 'main'],
      ['fetch', '--upload-pack=touch /tmp/x', 'origin', 'main'],
      ['push', '--receive-pack=touch /tmp/x', 'origin', 'HEAD:main'],
      ['push', '--exec=touch /tmp/x', 'origin', 'HEAD:main'],
      ['push', '-o', 'x', 'origin', 'HEAD:main'],
      ['push', '-q', 'elsewhere', 'HEAD:main'],
      ['push', '-q', 'https://example.com/x.git', 'HEAD:main'],
      ['push', '-q', 'origin', '+HEAD:main'],
      ['push', '-q', '--force', 'origin', 'HEAD:main'],
      ['push', '-q', '--force', 'origin', 'HEAD:refs/heads/main'],
      ['push', '-q', 'origin', '--delete', 'refs/heads/main'],
      // Names git resolves to main.
      ['push', '-q', '--force', 'origin', 'HEAD:heads/main'],
      ['push', '-q', 'origin', '--delete', 'heads/main'],
      ['push', '-q', 'origin', '--delete', 'main'],
      ['push', '-q', '--force', 'origin', 'HEAD'],
      ['push', '-q', '--force', 'origin', 'HEAD:refs/heads/./main'],
      // No refspec pushes the branch the checkout is on: main.
      ['push', '-q', '--force', 'origin'],
      ['push', '-q', 'origin'],
      ['push', '-q', 'origin', 'HEAD:$(touch /tmp/x)'],
    ].map((args) => refusal(args, places))
  ).toEqual([
    'only a fetch or a push reaches the remote',
    'only a fetch or a push reaches the remote',
    "git fetch can't take --upload-pack=touch /tmp/x here",
    "git push can't take --receive-pack=touch /tmp/x here",
    "git push can't take --exec=touch /tmp/x here",
    "git push can't take -o here",
    'git push goes only to origin',
    'git push goes only to origin',
    'a push is forced with --force, never +',
    'a forced push or delete names each branch in full (refs/heads/<name>), not HEAD:main',
    'main is never forced or deleted',
    'main is never forced or deleted',
    'a forced push or delete names each branch in full (refs/heads/<name>), not HEAD:heads/main',
    'a forced push or delete names each branch in full (refs/heads/<name>), not heads/main',
    'a forced push or delete names each branch in full (refs/heads/<name>), not main',
    'a forced push or delete names each branch in full (refs/heads/<name>), not HEAD',
    'a forced push or delete names each branch in full (refs/heads/<name>), not HEAD:refs/heads/./main',
    'a push names what it updates',
    'a push names what it updates',
    "HEAD:$(touch /tmp/x) isn't a ref",
  ]);
});

test('the handler runs only what it would, by POST, at its one route', async () => {
  const ran: string[][] = [];
  const handler = remoteHandler({
    git: async (args) => {
      ran.push([...args]);
      return { code: 0, stdout: '', stderr: '' };
    },
    ...places,
    trace: passthrough,
  });
  const post = async (path: string, body: unknown) => {
    const response = await handler(
      new Request(`http://relay/local/git/${path}`, {
        method: 'POST',
        body: JSON.stringify(body),
      })
    );
    return { status: response.status, body: await response.json() };
  };
  expect((await post('other', { args: ['fetch'] })).status).toBe(404);
  expect((await post('run', { args: [] })).status).toBe(400);
  expect(
    await post('run', { args: ['push', '--force', 'origin', 'HEAD:main'] })
  ).toEqual({
    status: 400,
    body: {
      ok: false,
      error:
        'a forced push or delete names each branch in full (refs/heads/<name>), not HEAD:main',
    },
  });
  expect(
    (
      await handler(
        new Request('http://relay/local/git/run', { method: 'GET' })
      )
    ).status
  ).toBe(405);
  expect(ran).toEqual([]);
  expect(
    await post('run', { args: ['push', '-q', 'origin', 'HEAD:main'] })
  ).toEqual({
    status: 200,
    body: { ok: true, code: 0, stdout: '', stderr: '' },
  });
  expect(ran).toEqual([['push', '-q', 'origin', 'HEAD:main']]);
});
