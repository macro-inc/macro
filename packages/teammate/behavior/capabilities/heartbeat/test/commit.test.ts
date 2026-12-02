import { afterEach, expect, test } from 'bun:test';
import { shell } from '../../../context/index.ts';
import { output } from '../../../context/shell.ts';
import { commit } from '../commit.ts';
import { conflictLine, uncommittedLine } from '../guard.ts';
import { githubRepo } from '../repository.ts';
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

const wait = 0;

test('commits what the library wrote and pushes; nothing written is a no-op', async () => {
  const box = await setup();
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'tick: ok', wait)).toBe('pushed');
  expect(await box.subjects(box.live, 'origin/main')).toBe('tick: ok\ninit\n');
  expect(await commit(box.repository(), 'again', wait)).toBe('clean');
});

test("never runs the workspace's git hooks: they are files the agent can write", async () => {
  const box = await setup();
  const ran = `${box.live}/hook-ran`;
  const hooks = ['pre-commit', 'post-commit', 'pre-push', 'post-rewrite'].map(
    (hook) => `${box.live}/.git/hooks/${hook}`
  );
  for (const hook of hooks)
    await box.write(hook, `#!/bin/sh\ntouch ${ran}\nexit 1\n`);
  await output(shell, ['chmod', '+x', ...hooks]);
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'tick: ok', wait)).toBe('pushed');
  expect(await box.exists(ran)).toBe(false);
});

test('with no remote, a commit stays local and nothing alarms', async () => {
  const box = await setup();
  await box.git(box.live, 'remote', 'remove', 'origin');
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'tick: ok', wait)).toBe('committed');
  expect(await commit(box.repository(), 'again', wait)).toBe('clean');
  expect(box.sent).toEqual([]);
  expect(box.logged).toEqual([]);
  expect(await box.subjects(box.remote)).toBe('init\n');
});

test('off main, a commit is never pulled or pushed', async () => {
  const box = await setup();
  await box.theirs('owner.md', 'o\n');
  await box.git(box.live, 'checkout', '-q', '-b', 'side');
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'side work', wait)).toBe('committed');
  expect(await box.exists(`${box.live}/owner.md`)).toBe(false);
  expect(await box.subjects(box.remote)).toBe('theirs: owner.md\ninit\n');
});

test('two clones pushing: the commit pulls theirs with --rebase, then pushes on top', async () => {
  const box = await setup();
  await box.theirs('owner.md', 'from the owner\n');
  await box.write(`${box.live}/state/memory/notes.md`, 'mine\n');
  expect(await commit(box.repository(), 'tick: ok', wait)).toBe('pushed');
  expect(await box.read(`${box.live}/owner.md`)).toBe('from the owner\n');
  // Linear: the agent's commit is replayed on top of theirs, no merge commit.
  expect(await box.subjects(box.remote)).toBe(
    'tick: ok\ntheirs: owner.md\ninit\n'
  );
  expect(await box.git(box.live, 'rev-parse', 'HEAD')).toBe(
    await box.git(box.remote, 'rev-parse', 'main')
  );

  // Nothing of the agent's to push, and the owner pushed again: still pulled.
  await box.theirs('owner.md', 'again\n');
  expect(await commit(box.repository(), 'tick: ok', wait)).toBe('clean');
  expect(await box.read(`${box.live}/owner.md`)).toBe('again\n');
  expect(box.sent).toEqual([]);
});

test('a rebase conflict is aborted: local commits stay, nothing is pushed, one alarm, and the next commit retries', async () => {
  const box = await setup();
  const notes = 'state/memory/notes.md';
  const theirs = await box.theirs(notes, 'THEIRS\n');
  await box.write(`${box.live}/${notes}`, 'MINE\n');
  expect(await commit(box.repository(), 'mine', wait)).toBe('rebase-conflict');
  // No rebase left half done, the library's commit and tree as they were.
  expect(
    (await box.raw(box.live, ['rev-parse', '-q', '--verify', 'REBASE_HEAD']))
      .code
  ).not.toBe(0);
  expect(await box.git(box.live, 'status', '--porcelain')).toBe('');
  expect(await box.git(box.live, 'worktree', 'list')).not.toContain(
    'agent-replay'
  );
  expect(await box.subjects(box.live)).toBe('mine\ninit\n');
  expect(await box.read(`${box.live}/${notes}`)).toBe('MINE\n');
  expect(await box.remoteSha()).toBe(theirs);
  expect(box.sent).toEqual([conflictLine(theirs)]);
  expect(box.marker.sha).toBe(theirs);
  // Each library commit and each pull is a span, failed with its class only.
  expect(box.spans).toEqual([
    {
      name: 'agent.repository.commit',
      attributes: { 'agent.repository.result': 'rebase-conflict' },
      failed: 'rebase-conflict',
    },
    {
      name: 'agent.repository.pull',
      attributes: { 'agent.repository.pull': 'rebase-conflict' },
      failed: 'rebase-conflict',
    },
  ]);

  // The next commit tries again; still conflicting, it says nothing new.
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'later', wait)).toBe('rebase-conflict');
  expect(box.sent).toHaveLength(1);
  expect(await box.subjects(box.live)).toBe('later\nmine\ninit\n');

  // The owner backs their change out: the next commit goes through, and the alarm clears.
  await box.theirs(notes, 'n\n');
  expect(await commit(box.repository(), 'none', wait)).toBe('pushed');
  expect(box.marker.sha).toBe('');
  expect(await box.read(`${box.live}/${notes}`)).toBe('MINE\n');
  expect(await box.subjects(box.remote)).toStartWith('later\nmine\ntheirs');
});

test("the agent's own changes are never the library's: code, notes, AGENT.md and what it staged stay out", async () => {
  const box = await setup();
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await box.write(`${box.live}/AGENT.md`, 'standing\n');
  await box.write(`${box.live}/state/memory/shared/notes.md`, 'my notes\n');
  await box.write(`${box.live}/skills/mine.md`, 'skill\n');
  await box.git(box.live, 'add', 'skills/mine.md');
  // A library directory git ignores here is nothing to add, not a failure.
  await box.write(`${box.live}/state/private/chat/history.md`, 'h\n');
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'teammate: job', wait)).toBe('pushed');
  expect(
    await box.git(box.remote, 'show', '--name-only', '--format=', 'main')
  ).toBe('state/jobs/j1.json\n');
  expect(await box.git(box.live, 'status', '--porcelain')).toBe(
    ' M code.ts\nA  skills/mine.md\n?? AGENT.md\n?? state/memory/shared/\n'
  );
  // Nothing of the library's: nothing is committed, whatever the agent changed.
  expect(await commit(box.repository(), 'again', wait)).toBe('clean');
  expect(await box.subjects(box.remote)).toBe('teammate: job\ninit\n');
});

test("the owner's push comes in under the agent's uncommitted work, and the library's commit goes on top", async () => {
  const box = await setup();
  await box.theirs('owner.md', 'from the owner\n');
  await box.write(`${box.live}/code.ts`, 'mine, uncommitted\n');
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'teammate: job', wait)).toBe('pushed');
  expect(await box.read(`${box.live}/owner.md`)).toBe('from the owner\n');
  expect(await box.read(`${box.live}/code.ts`)).toBe('mine, uncommitted\n');
  expect(await box.subjects(box.remote)).toBe(
    'teammate: job\ntheirs: owner.md\ninit\n'
  );
  expect(box.sent).toEqual([]);
  expect(box.spans.map(({ name, attributes }) => [name, attributes])).toEqual([
    ['agent.repository.commit', { 'agent.repository.result': 'pushed' }],
    ['agent.repository.pull', { 'agent.repository.pull': 'replayed' }],
  ]);
});

test("the owner's change to a file the agent hasn't committed waits: nothing lost, one alarm, the library's commit stays local", async () => {
  const box = await setup();
  const theirs = await box.theirs('code.ts', 'THEIRS\n');
  await box.write(`${box.live}/code.ts`, 'MINE\n');
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'teammate: job', wait)).toBe(
    'checkout-in-the-way'
  );
  expect(box.spans.at(-1)).toEqual({
    name: 'agent.repository.pull',
    attributes: { 'agent.repository.pull': 'checkout-in-the-way' },
    failed: 'checkout-in-the-way',
  });
  expect(await box.read(`${box.live}/code.ts`)).toBe('MINE\n');
  expect(await box.subjects(box.live)).toBe('teammate: job\ninit\n');
  expect(await box.remoteSha()).toBe(theirs);
  expect(box.sent).toEqual([uncommittedLine(theirs)]);
  // Still in the way: no new alarm.
  expect(await commit(box.repository(), 'again', wait)).toBe(
    'checkout-in-the-way'
  );
  expect(box.sent).toHaveLength(1);
  // The agent puts its edit aside (here: drops it): the library's commit goes through.
  await box.git(box.live, 'checkout', '--', 'code.ts');
  expect(await commit(box.repository(), 'again', wait)).toBe('pushed');
  expect(await box.read(`${box.live}/code.ts`)).toBe('THEIRS\n');
});

test('a pull that fails for any other reason is not an alarm; the next commit retries', async () => {
  const box = await setup();
  await box.git(
    box.live,
    'remote',
    'set-url',
    'origin',
    `${box.root}/gone.git`
  );
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'state', wait)).toBe('pull-failed');
  expect(box.logged).toEqual(['commit: pull failed; will retry']);
  expect(box.sent).toEqual([]);
  expect(await box.subjects(box.live)).toBe('state\ninit\n');
  await box.git(box.live, 'remote', 'set-url', 'origin', box.remote);
  expect(await commit(box.repository(), 'none', wait)).toBe('pushed');
  expect(await box.subjects(box.remote)).toBe('state\ninit\n');
});

test('a remote with no main yet: nothing to pull, and the first push makes it', async () => {
  const box = await setup();
  await box.git(box.remote, 'update-ref', '-d', 'refs/heads/main');
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'first', wait)).toBe('pushed');
  expect(await box.subjects(box.remote)).toBe('first\ninit\n');
});

test('someone pushing between the pull and the push: no alarm, the next commit pulls it and pushes', async () => {
  const box = await setup();
  let raced = false;
  const racing = box.repository({
    git: async (args, options) => {
      if (args[0] === 'push' && !raced) {
        raced = true;
        await box.theirs('owner.md', 'raced\n');
      }
      return box.repository().git(args, options);
    },
  });
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(racing, 'state', wait)).toBe('push-failed');
  expect(box.sent).toEqual([]);
  expect(await commit(box.repository(), 'none', wait)).toBe('pushed');
  expect(await box.subjects(box.remote)).toBe(
    'state\ntheirs: owner.md\ninit\n'
  );
});

test('a held lock leaves the change for the next commit', async () => {
  const box = await setup();
  box.lock.held = true;
  await box.write(`${box.live}/state/jobs/j1.json`, '{}\n');
  expect(await commit(box.repository(), 'state', wait)).toBe('locked');
  expect(await box.git(box.live, 'status', '--porcelain')).toContain(
    'state/jobs/'
  );
});

test('the conflict alarm is one plain line naming the SHA', () => {
  const line = conflictLine('a'.repeat(40));
  expect(line).toContain('aaaaaaaaaaaa');
  expect(line).not.toMatch(/[<>`\n]/);
});

test('no identity: nothing is committed or pushed, and the work stays staged', async () => {
  const box = await setup();
  await box.write(`${box.live}/state/jobs/x`, 'x\n');
  const before = await box.git(box.live, 'rev-parse', 'HEAD');
  box.env.GIT_AUTHOR_NAME = '';
  box.env.GIT_COMMITTER_NAME = '';
  expect(await commit(box.repository(), 'm', wait)).toBe('commit-failed');
  expect(await box.git(box.live, 'rev-parse', 'HEAD')).toBe(before);
  expect(await box.git(box.live, 'status', '--porcelain')).toContain(
    'A  state/jobs/x'
  );
  expect(box.logged[0]).toContain('not committed');
});

test("a GitHub remote's URL names its repository; anything else doesn't", () => {
  expect(githubRepo('https://github.com/example/agent.git\n')).toBe(
    'example/agent'
  );
  expect(githubRepo(`git@${'github.com'}:example/agent`)).toBe('example/agent');
  expect(githubRepo('/tmp/remote.git')).toBeUndefined();
});
