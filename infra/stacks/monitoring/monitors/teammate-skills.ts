// Teammate skills: how often each skill and version succeeds.
//
// New, not adopted from the UI, so nothing here is `protect`ed.
//
// Every teammate exports a `skill.run` span per skill run
// (packages/teammate/behavior/capabilities/skills/telemetry.ts) to service
// macro-agent. Its `skill.outcome` is ok, blocked, needs_owner or failed;
// only failed counts against a skill version, since blocked is something
// outside the skill (a site down, no vault access). A span metric counts
// every run, so the rate is over all runs, not the indexed sample. Renaming
// an attribute there silently empties these widgets.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';
import { graphGroup } from '../prod-monitor';

const RUNS = 'service:macro-agent resource_name:skill.run';
const METRIC = 'macro.teammate.skill.runs';

type GroupBy = datadog.types.input.SpansMetricGroupBy;
const tag = (path: string): GroupBy => ({ path: `@${path}`, tagName: path });

export const skillRuns = new datadog.SpansMetric(METRIC, {
  name: METRIC,
  filter: { query: RUNS },
  compute: {
    aggregationType: 'distribution',
    path: '@duration',
    includePercentiles: true,
  },
  groupBies: [
    { path: 'env', tagName: 'env' },
    tag('skill.name'),
    tag('skill.version'),
    tag('skill.source'),
    tag('skill.outcome'),
  ],
});

const scope = (extra = '') =>
  `{env:$env.value,skill.source:$source.value${extra === '' ? '' : `,${extra}`}}`;
const BY = 'by {skill.name,skill.version}';
const count = (extra = '') => `count:${METRIC}${scope(extra)} ${BY}.as_count()`;
/** ok / (ok + failed): blocked and needs_owner are outside the skill. */
const successRate = (rollup: number) =>
  `100 * ${count('skill.outcome:ok')}.rollup(sum, ${rollup}) / (${count('skill.outcome:ok')}.rollup(sum, ${rollup}) + ${count('skill.outcome:failed')}.rollup(sum, ${rollup}))`;

const DAY = 86_400;
const WEEK = 7 * DAY;

function toplist(
  title: string,
  q: string
): datadog.types.input.DashboardWidget {
  return { toplistDefinition: { title, requests: [{ q }] } };
}

function lines(title: string, q: string): datadog.types.input.DashboardWidget {
  return {
    timeseriesDefinition: {
      title,
      showLegend: true,
      requests: [{ q, displayType: 'line' }],
    },
  };
}

export const teammateSkillsDashboard = new datadog.Dashboard(
  'teammate-skills',
  {
    title: 'Teammate skills',
    description:
      'Skill runs by agent teammates: success rate (ok / (ok + failed)) per skill and version, volume, duration and outcomes. Declared in infra/stacks/monitoring/monitors/teammate-skills.ts; the span is skill.run from packages/teammate/behavior/capabilities/skills/telemetry.ts.',
    layoutType: 'ordered',
    templateVariables: [
      { name: 'env', prefix: 'env', default: '*' },
      { name: 'source', prefix: 'skill.source', default: '*' },
    ],
    widgets: [
      graphGroup('Success rate', [
        toplist(
          'Success rate (%) per skill and version, 24 h',
          `top(${successRate(DAY)}, 50, 'last', 'asc')`
        ),
        toplist(
          'Success rate (%) per skill and version, 7 d',
          `top(${successRate(WEEK)}, 50, 'last', 'asc')`
        ),
        lines('Success rate (%) per skill and version', successRate(3_600)),
      ]),
      graphGroup('Runs', [
        lines(
          'Runs by outcome',
          `count:${METRIC}${scope()} by {skill.outcome}.as_count()`
        ),
        toplist(
          'Runs per skill and version, 24 h',
          `top(${count()}.rollup(sum, ${DAY}), 50, 'last', 'desc')`
        ),
        lines(
          'Duration p50 (s) per skill',
          `p50:${METRIC}${scope()} by {skill.name}`
        ),
        lines(
          'Duration p95 (s) per skill',
          `p95:${METRIC}${scope()} by {skill.name}`
        ),
      ]),
    ],
  }
);

/**
 * A package skill version failing more than 30% of its runs, once it has
 * 20 or more in a day. Own skills are left out: a teammate's own skill that
 * fails is for that teammate's heartbeat, not for us.
 */
export const teammateSkillFailing = new datadog.Monitor(
  'teammate-skill-failing',
  {
    name: 'Teammate skill version failing',
    type: 'query alert',
    query: `sum(last_1d):100 * count:${METRIC}{skill.source:macro,skill.outcome:failed} ${BY}.as_count() / (count:${METRIC}{skill.source:macro,skill.outcome:failed} ${BY}.as_count() + count:${METRIC}{skill.source:macro,skill.outcome:ok} ${BY}.as_count()) > 30`,
    message: `{{skill.name.name}} version {{skill.version.name}} failed more than 30% of its runs in the last day.

Only failed counts: blocked and needs_owner are outside the skill. Ignore it under 20 runs (the rate is noisy); otherwise look at the failing runs' \`skill.subgoal\` children for the step that went wrong, and ship a fixed version or hold this one.

- Dashboard: Teammate skills
- [Failing runs](https://us5.datadoghq.com/apm/traces?query=service%3Amacro-agent%20resource_name%3Askill.run%20%40skill.outcome%3Afailed)

${notify({ pages: false })}`,
    tags: ['service:macro-agent', 'team:teammates'],
    monitorThresholds: { critical: '30' },
    renotifyInterval: RENOTIFY_MINUTES,
    onMissingData: 'default',
    includeTags: true,
    notifyAudit: false,
    requireFullWindow: false,
  },
  { dependsOn: goalertWebhooks }
);
