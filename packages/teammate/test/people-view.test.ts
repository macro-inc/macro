/**
 * `people-view.ts` as the image's `macro-agent-people` runs it: a process of
 * its own, one request line on stdin, the people directory in argv, one
 * answer line out. Invented records only.
 */
import { afterAll, expect, test } from 'bun:test';
import {
  mkdir,
  mkdtemp,
  realpath,
  rm,
  symlink,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { personKey } from '../behavior/capabilities/people/view.ts';
import { maxRecordBytes, readRecord } from '../people-view.ts';

const script = join(import.meta.dir, '..', 'people-view.ts');
const now = '2026-11-05T12:00:00Z';
const ada = 'macro|ada@example.com';
const temporary: string[] = [];

afterAll(async () => {
  for (const directory of temporary)
    await rm(directory, { recursive: true, force: true });
});

const scratch = async (): Promise<string> => {
  const directory = await realpath(
    await mkdtemp(join(tmpdir(), 'people-view-'))
  );
  temporary.push(directory);
  return directory;
};

const record = (id: string, name: string, note: string) =>
  JSON.stringify({
    id,
    name,
    seen: {
      first: '2026-10-01T09:00:00Z',
      last: '2026-11-04T09:00:00Z',
      count: 5,
    },
    events: [
      {
        at: '2026-11-03T09:00:00Z',
        act: 'helped',
        importance: 2,
        note,
        private: false,
        source: 'message-1',
        channel: 'chat',
      },
    ],
    details: [],
  });

/** Runs the script; its exit code and its one line of output. */
const run = async (directory: string, request: string) => {
  const ran = Bun.spawn(['bun', script, directory], {
    cwd: await scratch(),
    env: { PATH: process.env.PATH ?? '', HOME: await scratch() },
    stdin: new TextEncoder().encode(request),
    stdout: 'pipe',
    stderr: 'pipe',
  });
  const [code, out] = await Promise.all([
    ran.exited,
    new Response(ran.stdout).text(),
  ]);
  return { code, out };
};

/** A people directory holding Ada's record, a link to a secret, and an oversized file. */
const seeded = async () => {
  const root = await scratch();
  const people = join(root, 'people');
  await mkdir(people);
  await writeFile(
    join(people, `${encodeURIComponent(ada)}.json`),
    record(ada, 'Ada Lovelace', 'fixed the deploy script')
  );
  const secret = join(root, 'secret.json');
  await writeFile(
    secret,
    record('macro|zed@example.com', 'Secret Zed', 'not for the owner')
  );
  await symlink(secret, join(people, 'zed.json'));
  await writeFile(
    join(people, 'huge.json'),
    record('macro|huge@example.com', 'Huge', 'x'.repeat(maxRecordBytes))
  );
  await writeFile(join(people, 'broken.json'), '{"id": 1');
  // Not a record's name: ignored, not counted.
  await writeFile(join(people, 'notes.txt'), 'hello');
  return people;
};

test('a list answers the records it can read, and counts a link, an oversized file and a broken one as unreadable', async () => {
  const people = await seeded();
  const { code, out } = await run(
    people,
    `${JSON.stringify({ v: 1, op: 'list', now })}\n`
  );
  expect(code).toBe(0);
  expect(out.endsWith('\n')).toBe(true);
  expect(out.trim().split('\n')).toHaveLength(1);
  const answer = JSON.parse(out);
  expect(answer).toMatchObject({
    v: 1,
    state: 'ready',
    asOf: now,
    unreadable: 3,
    timings: { records: 1, unreadable: 3 },
  });
  expect(answer.people).toHaveLength(1);
  expect(answer.people[0]).toMatchObject({
    key: personKey(ada),
    userId: ada,
    name: 'Ada Lovelace',
    feeling: { like: 16, trust: 10, respect: 10 },
    stance: 'warm',
    known: true,
    lastContact: '2026-11-04T09:00:00Z',
    forgotten: false,
  });
  // Nothing of a skipped record is echoed.
  expect(out).not.toMatch(/Zed|not for the owner|Huge/);
});

test("a card answers one person's view by key, or null for none", async () => {
  const people = await seeded();
  const { code, out } = await run(
    people,
    JSON.stringify({ v: 1, op: 'card', key: personKey(ada), now })
  );
  expect(code).toBe(0);
  const answer = JSON.parse(out);
  expect(answer).toMatchObject({ v: 1, state: 'ready', asOf: now });
  expect(answer.person).toMatchObject({
    key: personKey(ada),
    firstMet: '2026-10-01T09:00:00Z',
    interactionCount: 5,
    byChannel: null,
  });
  expect(answer.person.interactions[0]).toMatchObject({
    channel: 'chat',
    summary: 'fixed the deploy script',
    act: 'helped',
  });
  expect(answer.person.series).toHaveLength(91);
  expect(out).not.toContain('message-1');
  const none = await run(
    people,
    JSON.stringify({
      v: 1,
      op: 'card',
      key: personKey('macro|zed@example.com'),
      now,
    })
  );
  expect(none.code).toBe(0);
  expect(JSON.parse(none.out).person).toBeNull();
});

test('a missing directory is an empty list', async () => {
  const { code, out } = await run(
    join(await scratch(), 'none'),
    JSON.stringify({ v: 1, op: 'list', now })
  );
  expect(code).toBe(0);
  expect(JSON.parse(out)).toMatchObject({ people: [], unreadable: 0 });
});

test('a directory reached through a link is not read', async () => {
  const people = await seeded();
  const linked = join(await scratch(), 'people');
  await symlink(people, linked);
  const { code, out } = await run(
    linked,
    JSON.stringify({ v: 1, op: 'list', now })
  );
  expect(code).toBe(0);
  expect(JSON.parse(out)).toMatchObject({ people: [], unreadable: 1 });
});

test('a request it cannot read exits 2 with no answer', async () => {
  const people = await seeded();
  for (const request of [
    '',
    'not json',
    JSON.stringify({ v: 2, op: 'list', now }),
    JSON.stringify({ v: 1, op: 'list', now: 'yesterday' }),
    JSON.stringify({ v: 1, op: 'card', key: 'ADA', now }),
    JSON.stringify({ v: 1, op: 'purge', now }),
    'x'.repeat(10_000),
  ]) {
    const { code, out } = await run(people, request);
    expect(code).toBe(2);
    expect(out).toBe('');
  }
});

test('a record opened through a directory that is a link is skipped', async () => {
  const people = await seeded();
  const linked = join(await scratch(), 'linked');
  await symlink(people, linked);
  const name = `${encodeURIComponent(ada)}.json`;
  expect(await readRecord(join(people, name))).toBeDefined();
  expect(await readRecord(join(linked, name))).toBeUndefined();
});

/**
 * The answers agent_harness_service's contract test parses
 * (`services/agent_harness_service/src/teammates/people/fixtures`), made
 * here from invented records at a fixed moment, so the two sides can't
 * drift: this test fails until the fixtures match what the script prints.
 * Timings are measured, so they are zeroed on both sides. Regenerate with
 * `UPDATE_PEOPLE_FIXTURES=1 bun test test/people-view.test.ts`.
 */
const fixtures = join(
  import.meta.dir,
  '../../../services/agent_harness_service/src/teammates/people/fixtures'
);
const fixtureNow = '2026-12-04T10:00:00.000Z';
const one = 'macro|fake.one@example.com';
const two = 'macro|fake.two@example.com';

const fixtureRecords = async (): Promise<string> => {
  const people = join(await scratch(), 'people');
  await mkdir(people);
  await writeFile(
    join(people, `${encodeURIComponent(one)}.json`),
    JSON.stringify({
      id: one,
      name: 'Invented Person One',
      events: [
        {
          at: '2026-11-20T10:00:00Z',
          channel: 'chat',
          act: 'helped',
          importance: 2,
          note: 'Invented: fixed the build for the agent.',
          private: false,
          source: 'msg-invented-1',
        },
        {
          at: '2026-11-28T15:30:00Z',
          act: 'kept_word',
          importance: 3,
          note: 'Invented: private promise kept.',
          private: true,
          source: 'msg-invented-2',
        },
      ],
      details: [],
      seen: {
        first: '2026-11-01T09:00:00Z',
        last: '2026-12-03T09:00:00Z',
        count: 7,
      },
    })
  );
  // Instants Temporal reads but RFC 3339 doesn't, and a count that is no
  // whole number: the answer normalizes them.
  await writeFile(
    join(people, `${encodeURIComponent(two)}.json`),
    JSON.stringify({
      id: two,
      name: 'Invented Person Two',
      events: [
        {
          at: '2026-12-04T10:00:00Z[UTC]',
          channel: 'call',
          act: 'broke_word',
          importance: 1,
          note: 'Invented: missed the agreed call.',
          private: false,
          source: 'call-invented-1',
        },
      ],
      details: [],
      seen: {
        first: '2026-11-30T08:00+00:00',
        last: '2026-12-04T10:00:00Z[UTC]',
        count: 2.5,
      },
    })
  );
  await writeFile(join(people, 'broken.json'), 'not json');
  return people;
};

const zeroTimings = (line: string): string => {
  const answer = JSON.parse(line);
  answer.timings = { ...answer.timings, readMs: 0, computeMs: 0 };
  return `${JSON.stringify(answer)}\n`;
};

test('the answers agent_harness_service parses are what the script prints', async () => {
  const people = await fixtureRecords();
  const answers = {
    'list.json': { v: 1, op: 'list', now: fixtureNow },
    'card.json': { v: 1, op: 'card', key: personKey(one), now: fixtureNow },
    'card-normalized.json': {
      v: 1,
      op: 'card',
      key: personKey(two),
      now: fixtureNow,
    },
  };
  for (const [file, request] of Object.entries(answers)) {
    const { code, out } = await run(people, JSON.stringify(request));
    expect(code).toBe(0);
    const printed = zeroTimings(out);
    const path = join(fixtures, file);
    if (process.env.UPDATE_PEOPLE_FIXTURES === '1')
      await writeFile(path, printed);
    expect(printed).toBe(await Bun.file(path).text());
  }
  const normalized = JSON.parse(
    await Bun.file(join(fixtures, 'card-normalized.json')).text()
  );
  expect(normalized.person).toMatchObject({
    lastContact: '2026-12-04T10:00:00Z',
    firstMet: '2026-11-30T08:00:00Z',
    interactionCount: null,
  });
  expect(normalized.person.interactions[0].at).toBe('2026-12-04T10:00:00Z');
});
