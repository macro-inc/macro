/**
 * Runs a round: every case on every model and surface, then the judge, then
 * results/<round>/{<model>/<case>.<surface>.json, summary.md, views.json}.
 *
 *   bun tooling/genui-eval/src/main.ts --round 0 [--models a,b] [--cases a,b]
 *     [--surfaces session,chat] [--offer generative-ui|views] [--concurrency 6]
 *     [--no-judge] [--report-only] [--screenshots [--shots-dir <dir>]]
 *
 * --screenshots renders the round's views (desktop light, phone dark) through
 * the web's transcript fixture, into results/<round>/shots or --shots-dir;
 * --shots-views <id,...> limits it to some views and --shots-all-themes adds
 * desktop dark and phone light.
 *
 * Run inside `nix develop`: it builds the interface crate with cargo.
 */
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { scenarios } from '../scenarios';
import { buildInterface, dumpInterface, headCommit } from './interface';
import { JUDGE_MODEL, judge } from './judge';
import { MODELS } from './providers';
import { summary, viewsFixture } from './report';
import { ALL_COMBOS, DEFAULT_COMBOS, renderScreenshots } from './screenshots';
import { metricsFor, type RunRecord, runCase, type Surface } from './run';

const { values } = parseArgs({
  options: {
    round: { type: 'string' },
    models: { type: 'string' },
    cases: { type: 'string' },
    surfaces: { type: 'string', default: 'session,chat' },
    offer: { type: 'string', default: 'generative-ui' },
    concurrency: { type: 'string', default: '6' },
    'no-judge': { type: 'boolean', default: false },
    'report-only': { type: 'boolean', default: false },
    screenshots: { type: 'boolean', default: false },
    'shots-dir': { type: 'string' },
    'shots-views': { type: 'string' },
    'shots-all-themes': { type: 'boolean', default: false },
  },
});
if (!values.round) throw new Error('--round is required');
const round = values.round;
const resultsDir = join(import.meta.dir, '..', 'results', round);
const pick = <T extends { name?: string; id?: string }>(all: T[], list: string | undefined, key: (item: T) => string) =>
  list ? all.filter((item) => list.split(',').includes(key(item))) : all;
const models = pick(MODELS, values.models, (model) => model.name);
const cases = pick(scenarios, values.cases, (scenario) => scenario.id);
const surfaces = (values.surfaces ?? 'session,chat').split(',') as Surface[];

/** Runs tasks with at most `limit` in flight. */
async function pool<T>(tasks: (() => Promise<T>)[], limit: number): Promise<T[]> {
  const results: T[] = [];
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(limit, tasks.length) }, async () => {
      while (next < tasks.length) {
        const index = next++;
        results[index] = await tasks[index]();
      }
    }),
  );
  return results;
}

const recordPath = (record: Pick<RunRecord, 'model' | 'caseId' | 'surface'>) =>
  join(resultsDir, record.model, `${record.caseId}.${record.surface}.json`);

function write(record: RunRecord) {
  mkdirSync(join(resultsDir, record.model), { recursive: true });
  writeFileSync(recordPath(record), `${JSON.stringify(record, null, 1)}\n`);
}

const binary = buildInterface();
mkdirSync(resultsDir, { recursive: true });

if (!values['report-only']) {
  if (values.offer !== 'views' && values.offer !== 'generative-ui') throw new Error('--offer is views or generative-ui');
  const iface = dumpInterface(binary, values.offer);
  const run = { commit: headCommit(), offer: iface.offer, date: new Date().toISOString().slice(0, 10) };
  writeFileSync(join(resultsDir, 'run.json'), `${JSON.stringify(run, null, 1)}\n`);
  writeFileSync(join(resultsDir, 'interface.json'), `${JSON.stringify(iface, null, 1)}\n`);
  const jobs = cases.flatMap((scenario) =>
    models.flatMap((model) =>
      surfaces.map((surface) => async () => {
        const started = Date.now();
        let record: RunRecord;
        try {
          record = await runCase(scenario, model, surface, round, iface, binary);
        } catch (error) {
          console.error(`${model.name} ${surface} ${scenario.id}: not run: ${error}`);
          return;
        }
        write(record);
        console.error(
          `${model.name} ${surface} ${scenario.id}: ${record.metrics.widgetTypes.join('+') || (record.metrics.presented ? 'invalid view' : 'no view')}${record.error ? ` ERROR ${record.error.slice(0, 160)}` : ''} (${Math.round((Date.now() - started) / 1000)}s)`,
        );
        return record;
      }),
    ),
  );
  await pool(jobs, Number(values.concurrency));
}

// Every record of the round on disk, so partial reruns report the whole round.
const records: RunRecord[] = [];
for (const model of readdirSync(resultsDir, { withFileTypes: true }).filter((entry) => entry.isDirectory())) {
  for (const file of readdirSync(join(resultsDir, model.name)).filter((name) => name.endsWith('.json'))) {
    const record: RunRecord = JSON.parse(readFileSync(join(resultsDir, model.name, file), 'utf8'));
    const scenario = scenarios.find((candidate) => candidate.id === record.caseId);
    if (scenario) record.metrics = metricsFor(record, scenario.expected);
    records.push(record);
  }
}

if (!values['no-judge']) {
  const unjudged = records.filter((record) => !record.judge && !record.error);
  await pool(
    unjudged.map((record) => async () => {
      const scenario = scenarios.find((candidate) => candidate.id === record.caseId);
      if (!scenario) return;
      try {
        record.judge = await judge(scenario, record);
        write(record);
      } catch (error) {
        console.error(`judge ${record.model} ${record.surface} ${record.caseId}: ${error}`);
      }
    }),
    Number(values.concurrency),
  );
}

/** The `type` of every widget the PresentView schema offers. */
function schemaWidgetTypes(schema: { $defs?: { Widget?: { oneOf?: { properties?: { type?: { const?: string } } }[] } } }) {
  return (schema.$defs?.Widget?.oneOf ?? []).map((variant) => variant.properties?.type?.const ?? '?');
}

const ifacePath = join(resultsDir, 'interface.json');
const iface = existsSync(ifacePath) ? JSON.parse(readFileSync(ifacePath, 'utf8')) : null;
records.sort((a, b) => a.caseId.localeCompare(b.caseId) || a.model.localeCompare(b.model) || a.surface.localeCompare(b.surface));
// What the round ran against, recorded when it ran: a later --report-only keeps it.
const runPath = join(resultsDir, 'run.json');
const run = existsSync(runPath) ? JSON.parse(readFileSync(runPath, 'utf8')) : {};
const meta = {
  commit: run.commit ?? '-',
  offer: run.offer ?? iface?.offer ?? '-',
  date: run.date ?? '-',
  models: [...new Set(records.map((record) => record.modelId))].join(', '),
  judge: JUDGE_MODEL,
  cases: new Set(records.map((record) => record.caseId)).size,
  'session prompt / tools (chars)': iface
    ? `${iface.session.systemPrompt.length} / ${JSON.stringify(iface.session.tools).length}`
    : '-',
  'widget types in the schema': iface ? schemaWidgetTypes(iface.presentViewSchema).join(', ') : '-',
};
writeFileSync(join(resultsDir, 'summary.md'), summary(round, meta, records));
writeFileSync(join(resultsDir, 'views.json'), `${JSON.stringify(viewsFixture(records), null, 1)}\n`);
console.error(`wrote ${join(resultsDir, 'summary.md')}`);

if (values.screenshots) {
  const shots = values['shots-dir'] ?? join(resultsDir, 'shots');
  const count = renderScreenshots(
    records,
    resultsDir,
    shots,
    values['shots-all-themes'] ? ALL_COMBOS : DEFAULT_COMBOS,
    values['shots-views']?.split(','),
  );
  console.error(`screenshotted ${count} views into ${shots}`);
}
