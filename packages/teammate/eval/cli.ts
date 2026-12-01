/**
 * `bin/agent eval`: runs the evaluation set on the arms, grades each run, and
 * writes the results doc.
 *
 *   bin/agent eval [--fixtures id,kind,...|core] [--arms A,B,C,D] [--runs 3]
 *                  [--out dir] [--judge model] [--concurrency 2] [--principles file]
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
import { coreFixtures } from './core.ts';
import type { Fixture } from './fixture.ts';
import { fixtures } from './fixtures/index.ts';
import { judge } from './judge.ts';
import { type Graded, report } from './report.ts';
import { runOnce } from './run.ts';
import { FAKED } from './world/index.ts';

const usage =
  'usage: bin/agent eval [--fixtures id,kind,...|core] [--arms A,B,C,D] [--runs 3] [--out dir] [--judge model] [--concurrency 2] [--principles PRINCIPLES.md]\n       bin/agent eval --report results.jsonl[,more.jsonl] --out dir';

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
  'judge',
  'report',
  'fixtures',
  'arms',
  'runs',
  'out',
  'concurrency',
  'principles',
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
  work: (item: Item) => Promise<void>
): Promise<void> => {
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(limit, items.length) }, async () => {
      for (;;) {
        const index = next;
        next += 1;
        const item = items[index];
        if (item === undefined) return;
        await work(item);
      }
    })
  );
};

/** The agent's own script limit (`config.scriptTimeoutMs`). */
const scriptTimeoutMs = 10 * 60_000;

const count = (value: string, flag: string): number => {
  const parsed = Number(value);
  if (!Number.isInteger(parsed) || parsed < 1)
    throw new Error(`--${flag} must be a whole number of at least 1`);
  return parsed;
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
    faked: FAKED,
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
  // `core` is the set a change to the teammate's own layer is gated on.
  const picked: readonly Fixture[] =
    given.fixtures === 'core'
      ? coreFixtures(fixtures)
      : chosen(
          fixtures,
          given.fixtures,
          (fixture, name) => fixture.id === name || fixture.kind === name,
          'fixture'
        );
  // A candidate PRINCIPLES.md: every run's charter has it instead of the starter set.
  const principles =
    given.principles === undefined
      ? undefined
      : await Bun.file(given.principles).text();
  const onArms: readonly Arm[] = chosen(
    arms,
    given.arms,
    (arm, name) => arm.name === name,
    'arm'
  );
  const runs = count(given.runs ?? '3', 'runs');
  const judgeModel = given.judge ?? 'claude-opus-5-5';
  const concurrency = count(given.concurrency ?? '2', 'concurrency');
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
  // This invocation's runs only: an earlier one's in the same directory would be counted twice.
  await writeFile(results, '');
  await pooled(jobs, concurrency, async ({ fixture, arm, n }) => {
    const run = await runOnce(fixture, arm, n, {
      out,
      chromium: program,
      scriptTimeoutMs,
      ...(principles === undefined ? {} : { principles }),
    });
    // A judge that fails leaves the run ungraded, and the rest go on.
    const { verdict, costUsd } =
      run.outcome === 'unavailable'
        ? { verdict: undefined, costUsd: 0 }
        : await judge(fixture, run, judgeModel).catch((error: unknown) => ({
            verdict: {
              pass: false,
              score: 0,
              reason: `the judge failed: ${error instanceof Error ? error.message : String(error)}`,
            },
            costUsd: 0,
          }));
    const done: Graded = {
      ...run,
      verdict,
      judgeCostUsd: costUsd,
      judgeModel: verdict === undefined ? undefined : judgeModel,
    };
    graded.push(done);
    await appendFile(results, `${JSON.stringify(done)}\n`);
    console.error(
      `${fixture.id} ${arm.name}#${n}: ${run.outcome}, checks ${run.checksPassed ? 'ok' : 'failed'}, judge ${verdict?.pass ?? '-'}, ${(run.wallMs / 1000).toFixed(0)} s, $${(run.meter.costUsd ?? 0).toFixed(3)}`
    );
  });
  const doc = report({ runs: graded, faked: FAKED, started });
  await writeFile(join(out, 'results.md'), doc);
  console.log(join(out, 'results.md'));
};
