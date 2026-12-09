// Agent session turns: latency, model round-trips, prompt cache, context size
// and tool failures.
//
// The prompt-cache monitor reads `macro.genai.prompt_cache.outcome` (hit,
// partial_miss or miss), `macro.genai.prompt_cache.derived_reason` and
// `macro.genai.prompt_cache.changed_section` on ingested `chat_streaming`
// spans with reported usage, recorded by agent_loop's metered calls. Renaming
// any of them, or a reason value, empties it.
//
// Rollout: deploy cache-miss telemetry first to collect the span metric and
// dashboard baseline. `agent-prompt-cache-breaks` is muted by
// `agent-prompt-cache-breaks-downtime` so an early stack apply collects the
// metric without sending GoAlert Notify alerts (~10% pre-fix break rate).
// Delete that downtime resource only once the known prefix fixes
// (`wolf/cache-fixed-tools`, `wolf/cache-reasoning-replay`) deploy and the
// observed baseline drops below the 1% warning / 3% critical thresholds.
//
// New resources, not adopted from the UI, so they are not `protect`ed.
//
// The harness's spans are custom spans, which produce no trace metrics, and
// span queries read only the indexed (sampled) spans. Span-based metrics are
// computed from every ingested span, so the dashboard reads those. The span
// fields are described in crates/ai/sessions/agent_session/README.md.
import * as datadog from '@pulumi/datadog';
import { graphGroup, prodMonitor, thresholdGraph } from '../prod-monitor';

const HARNESS = 'service:agent-harness-service';
const TURN = `${HARNESS} resource_name:agent.turn`;
const PROMPT = `${HARNESS} resource_name:agent.acp.prompt`;
const CHAT = `${HARNESS} resource_name:chat_streaming`;
// One span per session tool call: the agent loop's own, or the ACP harness's.
// A tool reached through MCP opens a second `execute_tool` span inside it,
// without the conversation id, and other agents' tools have none either.
const TOOL = `${HARNESS} @gen_ai.operation.name:execute_tool @gen_ai.conversation.id:*`;

const byEnv = { path: 'env', tagName: 'env' };
const byModel = { path: '@agent.model', tagName: 'model' };
const byProvider = { path: '@gen_ai.provider.name', tagName: 'provider' };

function distribution(
  name: string,
  query: string,
  path: string,
  groupBies: datadog.types.input.SpansMetricGroupBy[]
) {
  return new datadog.SpansMetric(name, {
    name,
    compute: {
      aggregationType: 'distribution',
      path,
      includePercentiles: true,
    },
    filter: { query },
    groupBies: [byEnv, ...groupBies],
  });
}

function count(
  name: string,
  query: string,
  groupBies: datadog.types.input.SpansMetricGroupBy[]
) {
  return new datadog.SpansMetric(name, {
    name,
    compute: { aggregationType: 'count' },
    filter: { query },
    groupBies: [byEnv, ...groupBies],
  });
}

// The agent loop's run of one turn: model calls and tools, from the first
// request to the last chunk.
distribution('macro.agent.turn.duration', TURN, '@duration', [byModel]);
distribution(
  'macro.agent.turn.model_calls',
  TURN,
  '@agent.stream.model_calls',
  [byModel]
);

// Token usage per model call. Providers count differently: Anthropic's input
// excludes cache reads and writes, OpenAI's and Gemini's include cache reads.
for (const [metric, path] of [
  ['macro.agent.chat.input_tokens', '@gen_ai.usage.input_tokens'],
  [
    'macro.agent.chat.cache_read_tokens',
    '@gen_ai.usage.cache_read.input_tokens',
  ],
  [
    'macro.agent.chat.cache_write_tokens',
    '@gen_ai.usage.cache_creation.input_tokens',
  ],
]) {
  distribution(metric, CHAT, path, [byProvider]);
}

// What each model call sent, by part (`macro.genai.prompt.*`).
const PROMPT_PARTS = [
  'preamble',
  'macro_prompt',
  'identity',
  'session_instructions',
  'session_note',
  'opener_note',
  'memory',
  'model_id',
  'connected_integrations',
  'sdk_docs',
  'tools.eager',
  'tools.loaded',
  'history',
  'tool_results',
];
for (const part of PROMPT_PARTS) {
  distribution(
    `macro.agent.chat.prompt.${part}.bytes`,
    CHAT,
    `@macro.genai.prompt.${part}.bytes`,
    [byProvider]
  );
}

// Ingested `chat_streaming` spans with reported usage and a prompt-cache
// outcome, and for a miss what the request changed: a counted span metric, so
// it covers every ingested span with usage rather than only the indexed sample.
const CACHE_OUTCOME = `${CHAT} @macro.genai.prompt_cache.outcome:*`;
count('macro.agent.chat.prompt_cache', CACHE_OUTCOME, [
  byProvider,
  { path: '@macro.genai.prompt_cache.outcome', tagName: 'outcome' },
  { path: '@macro.genai.prompt_cache.derived_reason', tagName: 'reason' },
  {
    path: '@macro.genai.prompt_cache.changed_section',
    tagName: 'section',
  },
]);

const byTool = { path: '@gen_ai.tool.name', tagName: 'tool' };
count('macro.agent.tool.calls', TOOL, [byTool]);
count('macro.agent.tool.errors', `${TOOL} status:error`, [byTool]);
// How large results are, and how often the model reads only the beginning.
distribution(
  'macro.agent.tool.result_bytes',
  TOOL,
  '@macro.genai.tool.result_bytes',
  [byTool]
);
count(
  'macro.agent.tool.results_cut',
  `${TOOL} @macro.genai.tool.result_cut:true`,
  [byTool]
);

// ExecuteCode programs that fail come back as results, so only the turn
// counts them.
distribution(
  'macro.agent.turn.code_executions',
  PROMPT,
  '@agent.turn.code_executions',
  []
);
distribution(
  'macro.agent.turn.code_failures',
  PROMPT,
  '@agent.turn.code_failures',
  []
);
// Time a turn waited on a conversation summary before it could run.
distribution(
  'macro.agent.turn.compaction_wait_ms',
  PROMPT,
  '@agent.turn.compaction_wait_ms',
  []
);

const ENV = 'env:prod';
const TOOL_FAILURES_TITLE = 'Agent session tool calls failing (%)';
const TOOL_FAILURES_CRITICAL = '20';
const TOOL_FAILURES_WARNING = '14';

// A call that missed the cache because the request rewrote what the session
// had already sent: its tools, its system prompt or its earlier messages.
// First calls, model, tier and effort switches, and provider-side misses
// (`unexplained`: eviction, TTL, routing) are expected and left out. The
// first call after a compaction counts as `history_changed` until the
// telemetry names compaction itself; compactions are rare enough to stay
// under the warning.
const CACHE_BREAKS = `outcome IN (miss,partial_miss) AND reason IN (tools_changed,system_changed,history_changed)`;
const CACHE_BREAKS_TITLE = 'Agent model calls breaking the prompt cache (%)';
const CACHE_BREAKS_CRITICAL = '3';
const CACHE_BREAKS_WARNING = '1';
const CACHE_BREAKS_QUERY = `100 * sum:macro.agent.chat.prompt_cache{${ENV} AND ${CACHE_BREAKS}}.as_count() / sum:macro.agent.chat.prompt_cache{${ENV}}.as_count()`;

function timeseries(
  title: string,
  queries: { name: string; query: string }[],
  formula: string
) {
  return {
    timeseriesDefinition: {
      title,
      requests: [
        {
          displayType: 'line',
          queries: queries.map(({ name, query }) => ({
            metricQuery: { name, query, dataSource: 'metrics' },
          })),
          formulas: [{ formulaExpression: formula }],
        },
      ],
    },
  };
}

export const agentSessionsDashboard = new datadog.Dashboard('agent-sessions', {
  title: 'Agent sessions: turns, cache, context',
  description:
    'Where agent turn time and tokens go. Fields: crates/ai/sessions/agent_session/README.md. One session in detail: the agent-session-analysis skill.',
  layoutType: 'ordered',
  widgets: [
    graphGroup('Turns', [
      timeseries(
        'Turn latency p50 by model (s)',
        [
          {
            name: 'p50',
            query: `p50:macro.agent.turn.duration{${ENV}} by {model}`,
          },
        ],
        'p50 / 1000000000'
      ),
      timeseries(
        'Turn latency p90 by model (s)',
        [
          {
            name: 'p90',
            query: `p90:macro.agent.turn.duration{${ENV}} by {model}`,
          },
        ],
        'p90 / 1000000000'
      ),
      timeseries(
        'Model round-trips per turn, average by model',
        [
          {
            name: 'calls',
            query: `avg:macro.agent.turn.model_calls{${ENV}} by {model}`,
          },
        ],
        'calls'
      ),
      timeseries(
        'Wait for a conversation summary before a turn, p90 (s)',
        [
          {
            name: 'wait',
            query: `p90:macro.agent.turn.compaction_wait_ms{${ENV}}`,
          },
        ],
        'wait / 1000'
      ),
    ]),
    graphGroup('Prompt cache and context', [
      timeseries(
        'Cache hit rate, Anthropic (cache reads / all input)',
        [
          {
            name: 'read',
            query: `sum:macro.agent.chat.cache_read_tokens{${ENV},provider:anthropic}.as_count()`,
          },
          {
            name: 'write',
            query: `sum:macro.agent.chat.cache_write_tokens{${ENV},provider:anthropic}.as_count()`,
          },
          {
            name: 'input',
            query: `sum:macro.agent.chat.input_tokens{${ENV},provider:anthropic}.as_count()`,
          },
        ],
        '100 * read / (read + write + input)'
      ),
      timeseries(
        'Cache hit rate, OpenAI and Gemini (cache reads / input)',
        [
          {
            name: 'read',
            query: `sum:macro.agent.chat.cache_read_tokens{${ENV},!provider:anthropic} by {provider}.as_count()`,
          },
          {
            name: 'input',
            query: `sum:macro.agent.chat.input_tokens{${ENV},!provider:anthropic} by {provider}.as_count()`,
          },
        ],
        '100 * read / input'
      ),
      {
        timeseriesDefinition: {
          title: 'Average bytes per model call, by prompt part',
          requests: [
            {
              displayType: 'area',
              queries: PROMPT_PARTS.map((part, index) => ({
                metricQuery: {
                  name: `part${index}`,
                  query: `avg:macro.agent.chat.prompt.${part}.bytes{${ENV}}`,
                  dataSource: 'metrics',
                },
              })),
              formulas: PROMPT_PARTS.map((part, index) => ({
                formulaExpression: `part${index}`,
                alias: part,
              })),
            },
          ],
        },
      },
    ]),
    graphGroup('Prompt cache breaks', [
      thresholdGraph({
        // 4-hour sums, as the monitor evaluates them.
        title: CACHE_BREAKS_TITLE,
        query: `100 * sum:macro.agent.chat.prompt_cache{${ENV} AND ${CACHE_BREAKS}}.as_count().rollup(sum, 14400) / sum:macro.agent.chat.prompt_cache{${ENV}}.as_count().rollup(sum, 14400)`,
        critical: CACHE_BREAKS_CRITICAL,
        warning: CACHE_BREAKS_WARNING,
      }),
      timeseries(
        'Cache misses by reason and changed section',
        [
          {
            name: 'misses',
            query: `sum:macro.agent.chat.prompt_cache{${ENV} AND outcome IN (miss,partial_miss)} by {reason,section}.as_count()`,
          },
        ],
        'misses'
      ),
    ]),
    graphGroup('Tools', [
      thresholdGraph({
        // Hourly sums, as the monitor evaluates them.
        title: TOOL_FAILURES_TITLE,
        query: `100 * sum:macro.agent.tool.errors{${ENV}}.as_count().rollup(sum, 3600) / sum:macro.agent.tool.calls{${ENV}}.as_count().rollup(sum, 3600)`,
        critical: TOOL_FAILURES_CRITICAL,
        warning: TOOL_FAILURES_WARNING,
      }),
      {
        toplistDefinition: {
          title: 'Tool failure rate by tool, last window (%)',
          requests: [
            {
              queries: [
                {
                  metricQuery: {
                    name: 'errors',
                    query: `sum:macro.agent.tool.errors{${ENV}} by {tool}.as_count()`,
                    dataSource: 'metrics',
                    aggregator: 'sum',
                  },
                },
                {
                  metricQuery: {
                    name: 'calls',
                    query: `sum:macro.agent.tool.calls{${ENV}} by {tool}.as_count()`,
                    dataSource: 'metrics',
                    aggregator: 'sum',
                  },
                },
              ],
              formulas: [
                {
                  formulaExpression: '100 * errors / calls',
                  limit: { count: 25, order: 'desc' },
                },
              ],
            },
          ],
        },
      },
      {
        toplistDefinition: {
          title: 'Tool result size p90 by tool (KB)',
          requests: [
            {
              queries: [
                {
                  metricQuery: {
                    name: 'bytes',
                    query: `p90:macro.agent.tool.result_bytes{${ENV}} by {tool}`,
                    dataSource: 'metrics',
                    aggregator: 'avg',
                  },
                },
              ],
              formulas: [
                {
                  formulaExpression: 'bytes / 1000',
                  limit: { count: 25, order: 'desc' },
                },
              ],
            },
          ],
        },
      },
      timeseries(
        'Tool results cut for the model, by tool',
        [
          {
            name: 'cut',
            query: `sum:macro.agent.tool.results_cut{${ENV}} by {tool}.as_count()`,
          },
        ],
        'cut'
      ),
      timeseries(
        'Code-mode failure rate (failed programs / programs, %)',
        [
          {
            name: 'failures',
            query: `sum:macro.agent.turn.code_failures{${ENV}}.as_count()`,
          },
          {
            name: 'runs',
            query: `sum:macro.agent.turn.code_executions{${ENV}}.as_count()`,
          },
        ],
        '100 * failures / runs'
      ),
    ]),
  ],
});

// Indexed execute_tool spans in the week to 2026-10-26 failed 6-8% a day, so
// a fifth of all calls failing for an hour is well outside normal.
prodMonitor('agent-tool-failures', {
  title: TOOL_FAILURES_TITLE,
  service: 'agent-harness-service',
  query: `sum(last_1h):100 * sum:macro.agent.tool.errors{${ENV}}.as_count() / sum:macro.agent.tool.calls{${ENV}}.as_count() > ${TOOL_FAILURES_CRITICAL}`,
  monitorThresholds: {
    critical: TOOL_FAILURES_CRITICAL,
    warning: TOOL_FAILURES_WARNING,
  },
  pages: false,
  description:
    'More agent session tool calls failed in the last hour than usual. Find the tools in the "Tool failure rate by tool" widget.',
  dashboard: agentSessionsDashboard.url,
  runbook: 'docs/runbooks/agent-sessions.md#tool-failures',
  alertDetail: '{{value}}% of tool calls failed (threshold {{threshold}}%)',
  warningDetail:
    '{{value}}% of tool calls failed (warning threshold {{warn_threshold}}%)',
  recoveryDetail: '{{value}}% of tool calls failed',
});

// Within a session every request extends the one before it
// (.agents/rules/ai/prompt-cache.md), so once the known breaks are fixed a
// call that mutates its earlier prefix invalidates the cache from that point
// onward: one changed tool or system line on a 150k-token GPT-6 Astra
// ultrafast session costs about $11. Before those fixes deploy, about 1 call
// in 10 breaks the cache, and `pages: false` still opens a GoAlert Notify
// alert, so the monitor stays muted via `DowntimeSchedule` until the fixes
// deploy and the observed baseline drops below 1%/3%.
const promptCacheBreaks = prodMonitor('agent-prompt-cache-breaks', {
  title: CACHE_BREAKS_TITLE,
  service: 'agent-harness-service',
  query: `sum(last_4h):${CACHE_BREAKS_QUERY} > ${CACHE_BREAKS_CRITICAL}`,
  monitorThresholds: {
    critical: CACHE_BREAKS_CRITICAL,
    warning: CACHE_BREAKS_WARNING,
  },
  pages: false,
  description:
    'Agent model calls missed the prompt cache because the request changed its tools, system prompt or earlier messages mid-session, invalidating the cache from that prefix position onward. Find the reason and section in the "Cache misses by reason and changed section" widget. Remove agent-prompt-cache-breaks-downtime only after prefix fixes deploy and baseline is below 1%/3% (compaction misses currently count as history_changed).',
  dashboard: agentSessionsDashboard.url,
  runbook: 'docs/runbooks/agent-sessions.md#prompt-cache-breaks',
  alertDetail:
    '{{value}}% of model calls broke the prompt cache (threshold {{threshold}}%)',
  warningDetail:
    '{{value}}% of model calls broke the prompt cache (warning threshold {{warn_threshold}}%)',
  recoveryDetail: '{{value}}% of model calls broke the prompt cache',
});

// Fires by design until cache-miss telemetry and the known prefix fixes deploy
// in prod and the baseline drops below 1%/3%. Delete this downtime once ready.
new datadog.DowntimeSchedule('agent-prompt-cache-breaks-downtime', {
  scope: '*',
  monitorIdentifier: { monitorId: promptCacheBreaks.id.apply(Number) },
  // No start or end: muted from creation until this resource is deleted.
  oneTimeSchedule: {},
  message:
    'Muted until cache-miss telemetry and prompt-prefix fixes deploy and baseline is below 1%/3%.',
});
