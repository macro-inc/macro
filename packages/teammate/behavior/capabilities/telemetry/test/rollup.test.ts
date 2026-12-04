import { expect, test } from 'bun:test';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import { keepFrom, prune, type Tree } from '../../heartbeat/prune.ts';
import { ourMessage, scriptName } from '../failures.ts';
import { DailyLine, foldFailures, foldWakes, rollupRules } from '../rollup.ts';

const now = Temporal.Instant.from('2026-12-01T12:00:00Z');
const failures = '/t/failures';
const wakes = '/jobs/wakes';
const daily = '/t/daily.jsonl';
const day = Temporal.PlainDate.from('2026-11-10');

const failureLine = (at: string, extra: object = {}) =>
  JSON.stringify({
    at,
    kind: 'script',
    name: scriptName,
    version: 'own',
    step: 'threw',
    errorClass: 'threw',
    ourMessage: ourMessage('script', 'threw'),
    ...extra,
  });

const wakeLine = (kind: string, outcome: string, costUsd: number) =>
  JSON.stringify({
    wakeId: `w-${kind}-${outcome}`,
    kind,
    event: 'conversations',
    outcome,
    costUsd,
    turns: 3,
    startedAt: '2026-11-10T10:00:00Z',
    endedAt: '2026-11-10T10:01:00Z',
    sessionPath: 'state/private/sessions/w.jsonl',
  });

/** A tree that lists what the disk holds under a directory. */
const treeOf = (paths: readonly string[]): Tree => ({
  entries: async (directory) =>
    paths
      .filter((path) => path.startsWith(`${directory}/`))
      .map((path) => ({
        name: path.slice(directory.length + 1),
        directory: false,
        modified: now,
      })),
});

test('detail is kept whole days back from today, UTC', () => {
  expect(keepFrom(now, 14).toString()).toBe('2026-11-17');
});

test("a day's failures fold to counts by what failed, its class and its outcome", () => {
  const [line] = foldFailures(day, [
    failureLine('2026-11-10T01:00:00Z'),
    failureLine('2026-11-10T02:00:00Z'),
    failureLine('2026-11-10T02:00:00Z', { wake: 'diagnosed' }),
    failureLine('2026-11-10T03:00:00Z', { wake: 'skipped', why: 'recovered' }),
    'not json',
  ]);
  expect(DailyLine.parse(JSON.parse(line ?? ''))).toEqual({
    day: '2026-11-10',
    kind: 'failures',
    counts: {
      [`${scriptName}@own`]: { threw: 2, diagnosed: 1, recovered: 1 },
    },
  });
  expect(foldFailures(day, [])).toEqual([]);
});

test("a day's wakes fold to counts by kind and outcome, and their cost", () => {
  const [line] = foldWakes(day, [
    wakeLine('chat', 'done', 0.5),
    wakeLine('chat', 'failed', 0.25),
    wakeLine('heartbeat', 'done', 1),
  ]);
  expect(DailyLine.parse(JSON.parse(line ?? ''))).toEqual({
    day: '2026-11-10',
    kind: 'wakes',
    counts: { chat: { done: 1, failed: 1 }, heartbeat: { done: 1 } },
    costUsd: 1.75,
  });
});

test('prune folds old day files into the rollup and removes them; newer days stay', async () => {
  const disk = memoryDisk();
  const old = [
    `${failures}/2026-11-10.jsonl`,
    `${failures}/2026-11-11.jsonl`,
    `${wakes}/2026-11-10.jsonl`,
  ];
  const kept = [`${failures}/2026-11-30.jsonl`, `${wakes}/2026-11-30.jsonl`];
  for (const path of [...old, ...kept])
    await disk.write(
      path,
      `${path.includes(wakes) ? wakeLine('chat', 'done', 1) : failureLine(`${path.slice(-16, -6)}T01:00:00Z`)}\n`
    );
  const rules = rollupRules({ failures, wakes, daily, days: 14 });
  const pruned = await prune({
    rules,
    tree: treeOf([...old, ...kept]),
    disk,
    join,
    now,
  });
  expect(pruned.rolled).toBe(3);
  for (const path of old) expect(await disk.read(path)).toBeUndefined();
  for (const path of kept) expect(await disk.read(path)).toBeDefined();
  const rolled = ((await disk.read(daily)) ?? '')
    .trim()
    .split('\n')
    .map((line) => DailyLine.parse(JSON.parse(line)));
  expect(rolled.map(({ day, kind }) => `${kind} ${day}`)).toEqual([
    'failures 2026-11-10',
    'failures 2026-11-11',
    'wakes 2026-11-10',
  ]);
  // Nothing old is left: a second prune folds nothing again.
  const again = await prune({ rules, tree: treeOf(kept), disk, join, now });
  expect(again.rolled).toBe(0);
});

test('files that are not day files are left alone', async () => {
  const disk = memoryDisk();
  await disk.write(`${failures}/notes.jsonl`, 'x\n');
  const pruned = await prune({
    rules: rollupRules({ failures, wakes, daily, days: 14 }),
    tree: treeOf([`${failures}/notes.jsonl`]),
    disk,
    join,
    now,
  });
  expect(pruned.rolled).toBe(0);
  expect(await disk.read(`${failures}/notes.jsonl`)).toBe('x\n');
});

test("a rollup that fails keeps its day's detail, lets the rest run, and fails the prune", async () => {
  const memory = memoryDisk();
  const days = [`${failures}/2026-11-10.jsonl`, `${failures}/2026-11-11.jsonl`];
  for (const path of days)
    await memory.write(
      path,
      `${failureLine(`${path.slice(-16, -6)}T01:00:00Z`)}\n`
    );
  const disk = {
    ...memory,
    append: async (path: string, text: string) => {
      if (text.includes('2026-11-11')) throw new Error('disk full');
      await memory.append(path, text);
    },
  };
  const pruning = prune({
    rules: rollupRules({ failures, wakes, daily, days: 14 }),
    tree: treeOf(days),
    disk,
    join,
    now,
  });
  await expect(pruning).rejects.toThrow('1 rollup(s) failed');
  expect(await memory.read(`${failures}/2026-11-10.jsonl`)).toBeUndefined();
  expect(await memory.read(`${failures}/2026-11-11.jsonl`)).toBeDefined();
});
