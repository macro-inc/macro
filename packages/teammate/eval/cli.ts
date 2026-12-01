/**
 * `bin/agent eval`: runs the evaluation set on the arms, grades each run, and
 * writes the results doc.
 *
 *   bin/agent eval [--fixtures id,kind,...] [--arms A,B,C,D] [--runs 3]
 *                  [--out dir] [--judge model] [--concurrency 2]
 *
 * It needs no teammate environment: the brains reach their models the way a
 * developer's machine does (Claude Code's own login for arm A), and the
 * world is the eval's own (`world/index.ts`). Chromium comes from
 * `EVAL_CHROMIUM` or `chromium` on PATH, for the browser tasks.
 */
import { appendFile, mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import { type Arm, arms } from './arms.ts';
import type { Fixture } from './fixture.ts';
import { fixtures } from './fixtures/index.ts';
import { judge } from './judge.ts';
import { type Graded, report } from './report.ts';
import { runOnce } from './run.ts';
import { FAKED } from './world/index.ts';

const usage =
  'usage: bin/agent eval [--fixtures id,kind,...] [--arms A,B,C,D] [--runs 3] [--out dir] [--judge model] [--concurrency 2]\n       bin/agent eval --report results.jsonl[,more.jsonl] --out dir';

const flags = (argv: readonly string[]): Readonly<Record<string, string>> => {
  const found: Record<string, string> = {};
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (flag === undefined || !flag.startsWith('--') || value === undefined)
      throw new Error(usage);
    found[flag.slice(2)] = value;
  }
  return found;
};

const known = new Set([
  'report',
  'fixtures',
  'arms',
  'runs',
  'out',
  'judge',
  'concurrency',
]);

const chosen = <Item>(
  all: readonly Item[],
  list: string | undefined,
  matches: (item: Item, name: string) => boolean,
  what: string
): readonly Item[] => {
  if (list === undefined) return all;
  const names = list.split(',').map((name) => name.trim());
  const unknown = names.filter(
    (name) => !all.some((item) => matches(item, name))
  );
  if (unknown.length > 0) throw new Error(`no ${what} ${unknown.join(', ')}`);
  return all.filter((item) => names.some((name) => matches(item, name)));
};

/** Runs `work` over `items`, at most `limit` at a time. */
const pooled = async <Item>(
  items: readonly Item[],
  limit: number,
  work: (item: Item, slot: number) => Promise<void>
): Promise<void> => {
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(limit, items.length) }, async (_, slot) => {
      for (;;) {
        const index = next;
        next += 1;
        const item = items[index];
        if (item === undefined) return;
        await work(item, slot);
      }
    })
  );
};

const chromium = (): string => {
  const given = process.env.EVAL_CHROMIUM;
  if (given !== undefined && given !== '') return given;
  const found = Bun.which('chromium');
  if (found === null)
    throw new Error('no chromium: put it on PATH or set EVAL_CHROMIUM');
  return found;
};

/** A line of `results.jsonl`, as this runner wrote it. */
const GradedLine = z.custom<Graded>(
  (value) =>
    typeof value === 'object' &&
    value !== null &&
    'fixture' in value &&
    'arm' in value &&
    'meter' in value &&
    'checks' in value
);

/** The results doc again, from runs already graded: e.g. arm A's from one night and B's from the next. */
const rereport = async (
  given: Readonly<Record<string, string>>
): Promise<void> => {
  const out = given.out;
  if (out === undefined || given.report === undefined) throw new Error(usage);
  const runs: Graded[] = [];
  for (const file of given.report.split(','))
    for (const line of (await Bun.file(file.trim()).text()).split('\n'))
      if (line.trim() !== '') runs.push(GradedLine.parse(JSON.parse(line)));
  await mkdir(out, { recursive: true });
  const doc = report({
    runs,
    faked: FAKED.faked,
    real: FAKED.real,
    judgeModel: given.judge ?? 'claude-opus-5-5',
    started: new Date().toISOString(),
  });
  await writeFile(join(out, 'results.md'), doc);
  console.log(join(out, 'results.md'));
};

export const evaluate = async (argv: readonly string[]): Promise<void> => {
  const given = flags(argv);
  const stray = Object.keys(given).filter((name) => !known.has(name));
  if (stray.length > 0) throw new Error(`unknown flag --${stray[0]}\n${usage}`);
  if (given.report !== undefined) return rereport(given);
  const picked: readonly Fixture[] = chosen(
    fixtures,
    given.fixtures,
    (fixture, name) => fixture.id === name || fixture.kind === name,
    'fixture'
  );
  const onArms: readonly Arm[] = chosen(
    arms,
    given.arms,
    (arm, name) => arm.name === name,
    'arm'
  );
  const runs = Number(given.runs ?? '3');
  const judgeModel = given.judge ?? 'claude-opus-5-5';
  const concurrency = Number(given.concurrency ?? '2');
  const started = new Date().toISOString();
  const out =
    given.out ??
    join(process.cwd(), 'eval-results', started.replace(/[:.]/g, '-'));
  await mkdir(out, { recursive: true });
  const program = picked.some((fixture) => fixture.browser === true)
    ? chromium()
    : '';

  const jobs = picked.flatMap((fixture) =>
    onArms.flatMap((arm) =>
      Array.from({ length: runs }, (_, index) => ({
        fixture,
        arm,
        n: index + 1,
      }))
    )
  );
  const graded: Graded[] = [];
  const results = join(out, 'results.jsonl');
  await pooled(jobs, concurrency, async ({ fixture, arm, n }, slot) => {
    const run = await runOnce(fixture, arm, n, {
      out,
      chromium: program,
      port: 9400 + slot,
      timeoutMs: 8 * 60_000,
      budgetUsd: 3,
      scriptTimeoutMs: 120_000,
    });
    const { verdict, costUsd } =
      run.outcome === 'unavailable'
        ? { verdict: undefined, costUsd: 0 }
        : await judge(fixture, run, judgeModel);
    const done: Graded = { ...run, verdict, judgeCostUsd: costUsd };
    graded.push(done);
    await appendFile(results, `${JSON.stringify(done)}\n`);
    console.error(
      `${fixture.id} ${arm.name}#${n}: ${run.outcome}, checks ${run.checksPassed ? 'ok' : 'failed'}, judge ${verdict?.pass ?? '-'}, ${(run.wallMs / 1000).toFixed(0)} s, $${(run.meter.costUsd ?? 0).toFixed(3)}`
    );
  });
  const doc = report({
    runs: graded,
    faked: FAKED.faked,
    real: FAKED.real,
    judgeModel,
    started,
  });
  await writeFile(join(out, 'results.md'), doc);
  console.log(join(out, 'results.md'));
};
