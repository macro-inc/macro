/**
 * `bin/agent eval`: runs the evaluation set on the arms, grades each run, and
 * writes the results doc.
 *
 *   bin/agent eval [--fixtures id,kind,...|core] [--arms pi,candidate] [--role-maps file]
 *                  [--runs 3] [--out dir] [--concurrency 2] [--principles file]
 *                  [--budget usd] [--judge <provider>/<model>]
 *
 * The arms run Pi with the package's roles (`pi`) or a named map of role
 * overrides from the JSON file passed as `--role-maps`. Its
 * models, and the judge's (`deep`), are reached as an enrolled teammate's
 * are: through the relay to Macro's gateways, on the agent named by
 * `MUPPET_CREDENTIALS_FILE` (`models.ts`). The world is the eval's own
 * (`world/index.ts`). Chromium comes from `EVAL_CHROMIUM` or `chromium` on
 * PATH, for the browser tasks.
 */
import { appendFile, mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import { modelChoice, modelName } from '../behavior/agent/pi/models.ts';
import type { Roles } from '../behavior/agent/roles.ts';
import { sideCalls } from '../behavior/context/side.ts';
import { type Arm, arm as armNamed, defaultArm, packageRoles } from './arms.ts';
import { coreFixtures } from './core.ts';
import type { Fixture } from './fixture.ts';
import { fixtures } from './fixtures/index.ts';
import { judge } from './judge.ts';
import { enrolledModels } from './models.ts';
import { type Graded, report } from './report.ts';
import { runOnce } from './run.ts';
import { FAKED } from './world/index.ts';

const usage =
  'usage: bin/agent eval [--fixtures id,kind,...|core] [--arms pi,candidate] [--role-maps file] [--runs 3] [--out dir] [--concurrency 2] [--principles PRINCIPLES.md] [--budget usd] [--judge <provider>/<model>]\n       bin/agent eval --report results.jsonl[,more.jsonl] --out dir';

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
  'role-maps',
  'runs',
  'out',
  'concurrency',
  'principles',
  'budget',
  'judge',
]);

const RoleMaps = z.record(
  z.string().regex(/^[a-zA-Z0-9][a-zA-Z0-9_-]*$/),
  z.object({}).passthrough()
);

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

const dollars = (value: string): number => {
  const parsed = Number(value);
  if (!Number.isFinite(parsed) || parsed <= 0)
    throw new Error('--budget must be a number of dollars above 0');
  return parsed;
};

/** The package's roles with another model in `deep`, the judge's: one that is not an arm, so it doesn't grade itself. */
const judgedOn = (shipped: Roles, model: string | undefined): Roles => {
  if (model === undefined) return shipped;
  const chosen = modelChoice(model);
  if (chosen.kind !== 'model') throw new Error(`--judge: ${chosen.reason}`);
  return { ...shipped, deep: { ...shipped.deep, model: chosen.model } };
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

/** The results doc again, from runs already graded: e.g. one arm's from one night and another's from the next. */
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
  const roleMaps =
    given['role-maps'] === undefined
      ? {}
      : RoleMaps.parse(await Bun.file(given['role-maps']).json());
  const available = [
    armNamed(defaultArm),
    ...Object.entries(roleMaps).map(([name, config]) => {
      if (name === defaultArm)
        throw new Error(`arm ${name} is reserved for the package defaults`);
      return armNamed(name, config);
    }),
  ];
  const onArms: readonly Arm[] = chosen(
    available,
    given.arms,
    (arm, name) => arm.name === name,
    'arm'
  );
  const runs = count(given.runs ?? '3', 'runs');
  const judgeRoles = judgedOn(packageRoles(), given.judge);
  const judgeModel = modelName(judgeRoles.deep.model);
  const models = enrolledModels(process.env);
  // One side call per run, so its cost is that run's.
  const judging = (spent: (costUsd: number) => void) =>
    sideCalls({
      roles: judgeRoles,
      runtime: models.runtime,
      spend: async (entry) => {
        if ('cost_usd' in entry && typeof entry.cost_usd === 'number')
          spent(entry.cost_usd);
      },
      now: () => Date.now(),
    });
  const concurrency = count(given.concurrency ?? '2', 'concurrency');
  // No run starts once brains and judge have spent this; runs already going finish.
  const budget = given.budget === undefined ? undefined : dollars(given.budget);
  let spend = 0;
  let skipped = 0;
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
  try {
    await pooled(jobs, concurrency, async ({ fixture, arm, n }) => {
      if (budget !== undefined && spend >= budget) {
        skipped += 1;
        return;
      }
      const run = await runOnce(fixture, arm, n, {
        out,
        chromium: program,
        scriptTimeoutMs,
        ...(principles === undefined ? {} : { principles }),
        models: models.runtime,
      });
      // A judge that fails leaves the run ungraded, and the rest go on.
      const { verdict, costUsd, judged } = await judge(fixture, run, judging)
        .then((graded) => ({ ...graded, judged: true }))
        .catch((error: unknown) => ({
          verdict: {
            pass: false,
            score: 0,
            reason: `the judge failed: ${error instanceof Error ? error.message : String(error)}`,
          },
          costUsd: 0,
          judged: false,
        }));
      const done: Graded = {
        ...run,
        verdict,
        judgeCostUsd: costUsd,
        judgeModel: judged ? judgeModel : undefined,
      };
      spend += (run.meter.costUsd ?? 0) + costUsd;
      graded.push(done);
      await appendFile(results, `${JSON.stringify(done)}\n`);
      console.error(
        `${fixture.id} ${arm.name}#${n}: ${run.outcome}, checks ${run.checksPassed ? 'ok' : 'failed'}, judge ${verdict?.pass ?? '-'}, ${(run.wallMs / 1000).toFixed(0)} s, $${(run.meter.costUsd ?? 0).toFixed(3)}`
      );
    });
  } finally {
    models.stop();
  }
  if (skipped > 0)
    console.error(
      `the budget of $${budget?.toFixed(2)} was spent ($${spend.toFixed(3)}): ${skipped} of ${jobs.length} runs not started`
    );
  const doc = report({ runs: graded, faked: FAKED, started });
  await writeFile(join(out, 'results.md'), doc);
  console.log(join(out, 'results.md'));
};
