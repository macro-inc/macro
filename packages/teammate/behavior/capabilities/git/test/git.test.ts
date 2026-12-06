import { afterEach, expect, test } from 'bun:test';
import { commit as libraryCommit } from '../../heartbeat/commit.ts';
import { type Sandbox, sandbox } from '../../heartbeat/test/sandbox.ts';
import {
  commit,
  commitMessage,
  diff,
  history,
  parseStatus,
  pathspecs,
  push,
  status,
} from '../git.ts';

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

test('status: the branch, ahead and behind, and each changed path', async () => {
  const box = await setup();
  await box.write(`${box.live}/code.ts`, 'changed\n');
  await box.write(`${box.live}/new file.ts`, 'new\n');
  expect(await status(box.repository())).toEqual({
    branch: 'main',
    ahead: 0,
    behind: 0,
    changed: [
      { path: 'code.ts', staged: '.', unstaged: 'M' },
      { path: 'new file.ts', staged: '?', unstaged: '?' },
    ],
  });
  // Reading takes no lock, not even the index's.
  box.lock.held = true;
  expect((await status(box.repository())).changed).toHaveLength(2);
  expect(await box.exists(`${box.live}/.git/index.lock`)).toBe(false);
});

test('parseStatus reads renames, conflicts and a detached head', () => {
  expect(
    parseStatus(
      [
        '# branch.oid abc',
        '# branch.head (detached)',
        '2 R. N... 100644 100644 100644 a b R100 new.ts\told.ts',
        'u UU N... 100644 100644 100644 100644 a b c both.ts',
      ].join('\n')
    )
  ).toEqual({
    branch: undefined,
    changed: [
      { path: 'new.ts', staged: 'R', unstaged: '.', from: 'old.ts' },
      { path: 'both.ts', staged: 'U', unstaged: 'U' },
    ],
  });
});

test('diff: against the last commit, for all or some paths, new files apart', async () => {
  const box = await setup();
  await box.write(`${box.live}/code.ts`, 'one\ntwo\nthree\nfour\nFIVE\n');
  await box.write(`${box.live}/state/memory/notes.md`, 'more\n');
  await box.write(`${box.live}/new.ts`, 'new\n');
  const all = await diff(box.repository());
  expect(all.diff).toContain('+FIVE');
  expect(all.diff).toContain('+more');
  expect(all.untracked).toEqual(['new.ts']);
  expect(all.truncated).toBe(false);
  const some = await diff(box.repository(), ['code.ts']);
  expect(some.diff).toContain('+FIVE');
  expect(some.diff).not.toContain('+more');
  expect(some.untracked).toEqual([]);
});

test('paths must stay inside the repository', () => {
  expect(() => pathspecs(['../x'])).toThrow('inside your repository');
  expect(() => pathspecs(['/etc/passwd'])).toThrow('inside your repository');
  expect(() => pathspecs(['--force'])).toThrow('inside your repository');
  expect(() => pathspecs([])).toThrow('at least one');
  expect(pathspecs(['a/*.ts'])).toEqual([':(top,literal)a/*.ts']);
});

test('commit: everything, or only the paths given; never empty; never pushed', async () => {
  const box = await setup();
  await box.write(`${box.live}/code.ts`, 'changed\n');
  await box.write(`${box.live}/state/memory/notes.md`, 'more\n');
  const only = await commit(
    box.repository(),
    { message: 'fix(code): handle the empty case', paths: ['code.ts'] },
    wait
  );
  expect(only).toMatchObject({ result: 'committed', files: ['code.ts'] });
  expect(await box.git(box.live, 'status', '--porcelain')).toBe(
    ' M state/memory/notes.md\n'
  );
  expect(
    await commit(
      box.repository(),
      { message: 'fix(code): again', paths: ['code.ts'] },
      wait
    )
  ).toEqual({ result: 'nothing-to-commit' });
  expect(
    await commit(
      box.repository(),
      { message: 'chore(notes): what I did' },
      wait
    )
  ).toMatchObject({ result: 'committed', files: ['state/memory/notes.md'] });
  expect(
    await commit(box.repository(), { message: 'chore: nothing' }, wait)
  ).toEqual({
    result: 'nothing-to-commit',
  });
  expect(await box.subjects(box.live)).toBe(
    'chore(notes): what I did\nfix(code): handle the empty case\ninit\n'
  );
  expect(await box.subjects(box.remote)).toBe('init\n');
  expect(
    commit(box.repository(), { message: 'Fixed stuff' }, wait)
  ).rejects.toThrow('Conventional Commit header');
});

test('the lock: a commit while the library commits waits its turn, and the library waits for it', async () => {
  const box = await setup();
  // The library committer (or a landing) holds the lock.
  box.lock.held = true;
  await box.write(`${box.live}/code.ts`, 'changed\n');
  expect(
    await commit(box.repository(), { message: 'feat: mine' }, wait)
  ).toEqual({
    result: 'locked',
  });
  expect(await push(box.repository(), wait)).toEqual({ result: 'locked' });
  expect(await box.subjects(box.live)).toBe('init\n');
  box.lock.held = false;

  // The agent's commit holds it: the library's commit can't run meanwhile,
  // and takes what is left once it is free.
  let during: string | undefined;
  const slow = box.repository({
    git: async (args, options) => {
      if (args.includes('commit') && during === undefined) {
        await box.write(`${box.live}/state/memory/notes.md`, 'library\n');
        during = await libraryCommit(box.repository(), 'library', wait);
      }
      return box.repository().git(args, options);
    },
  });
  expect(
    await commit(slow, { message: 'feat: mine', paths: ['code.ts'] }, wait)
  ).toMatchObject({ result: 'committed', files: ['code.ts'] });
  expect(during).toBe('locked');
  expect(await libraryCommit(box.repository(), 'library', wait)).toBe('pushed');
  expect(await box.subjects(box.remote)).toBe('library\nfeat: mine\ninit\n');
});

test("push: a fast-forward pushes; the owner's push is rebased under yours; nothing to push is up to date", async () => {
  const box = await setup();
  expect(await push(box.repository(), wait)).toEqual({ result: 'up-to-date' });
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await commit(box.repository(), { message: 'feat: mine' }, wait);
  expect(await push(box.repository(), wait)).toEqual({ result: 'pushed' });
  expect(await box.subjects(box.remote)).toBe('feat: mine\ninit\n');

  await box.theirs('owner.md', 'from the owner\n');
  await box.write(`${box.live}/state/memory/notes.md`, 'mine\n');
  await commit(box.repository(), { message: 'chore(notes): what I did' }, wait);
  expect(await push(box.repository(), wait)).toEqual({ result: 'pushed' });
  expect(await box.subjects(box.remote)).toBe(
    'chore(notes): what I did\ntheirs: owner.md\nfeat: mine\ninit\n'
  );
});

test('push: never forced; a conflict is reported and the commits stay local', async () => {
  const box = await setup();
  await box.theirs('code.ts', 'THEIRS\n');
  await box.write(`${box.live}/code.ts`, 'MINE\n');
  await box.write(
    `${box.live}/scratch.md`,
    "not committed, and in nobody's way\n"
  );
  await commit(
    box.repository(),
    { message: 'feat: mine', paths: ['code.ts'] },
    wait
  );
  expect(await push(box.repository(), wait)).toEqual({ result: 'conflict' });
  expect(await box.subjects(box.live)).toBe('feat: mine\ninit\n');
  expect(await box.git(box.remote, 'show', 'main:code.ts')).toBe('THEIRS\n');
  expect(await box.read(`${box.live}/scratch.md`)).toContain('not committed');
  expect(box.sent).toHaveLength(1);
});

test("push: uncommitted changes stay; the owner's change to one of those files waits, named", async () => {
  const box = await setup();
  await box.theirs('owner.md', 'theirs\n');
  await box.write(`${box.live}/state/memory/notes.md`, 'mine\n');
  await commit(box.repository(), { message: 'chore(notes): mine' }, wait);
  await box.write(`${box.live}/scratch.md`, 'not committed\n');
  expect(await push(box.repository(), wait)).toEqual({ result: 'pushed' });
  expect(await box.read(`${box.live}/scratch.md`)).toBe('not committed\n');

  await box.theirs('code.ts', 'THEIRS\n');
  await box.write(`${box.live}/code.ts`, 'MINE, not committed\n');
  await box.write(`${box.live}/state/memory/notes.md`, 'more\n');
  await commit(
    box.repository(),
    { message: 'chore(notes): more', paths: ['state/memory/notes.md'] },
    wait
  );
  expect(await push(box.repository(), wait)).toEqual({
    result: 'uncommitted-changes',
    paths: ['code.ts'],
  });
  expect(await box.read(`${box.live}/code.ts`)).toBe('MINE, not committed\n');
});

test('push: off main, or with no remote, nothing is pushed', async () => {
  const box = await setup();
  await box.git(box.live, 'checkout', '-q', '-b', 'side');
  expect(await push(box.repository(), wait)).toEqual({
    result: 'not-on-main',
    branch: 'side',
  });
  await box.git(box.live, 'checkout', '-q', 'main');
  await box.git(box.live, 'remote', 'remove', 'origin');
  expect(await push(box.repository(), wait)).toEqual({ result: 'no-remote' });
});

test('history: the newest commits, at most 100', async () => {
  const box = await setup();
  await box.write(`${box.live}/code.ts`, 'mine\n');
  await commit(box.repository(), { message: 'feat: mine' }, wait);
  const [newest, oldest] = await history(box.repository(), 5);
  expect(newest).toMatchObject({ subject: 'feat: mine', author: 't' });
  expect(oldest?.subject).toBe('init');
  expect(newest?.sha).toMatch(/^[0-9a-f]{40}$/);
  expect(history(box.repository(), 0)).rejects.toThrow('1 to 100');
});

test('commitMessage builds a Conventional Commit header, or checks a given one', () => {
  expect(
    commitMessage({
      type: 'feat',
      scope: 'skills',
      subject: 'add invoice export',
    })
  ).toBe('feat(skills): add invoice export');
  expect(
    commitMessage({
      type: 'fix',
      subject: 'keep the last reply',
      body: 'It was dropped on restart.',
    })
  ).toBe('fix: keep the last reply\n\nIt was dropped on restart.');
  expect(commitMessage({ message: 'docs(agent): standing instructions' })).toBe(
    'docs(agent): standing instructions'
  );
  expect(commitMessage({ message: 'feat(api)!: drop v1' })).toBe(
    'feat(api)!: drop v1'
  );
  expect(() => commitMessage({ message: 'update stuff' })).toThrow(
    'Conventional Commit header'
  );
  expect(() => commitMessage({ message: 'feature: x' })).toThrow(
    'Conventional Commit header'
  );
  expect(() =>
    commitMessage({ type: 'feat', scope: 'Skills', subject: 'x' })
  ).toThrow('scope must be lower case');
  expect(() => commitMessage({ type: 'feat', subject: ' ' })).toThrow(
    'subject must be one line'
  );
  expect(() =>
    commitMessage({ type: 'feat', subject: 'x'.repeat(120) })
  ).toThrow('at most 100');
});
