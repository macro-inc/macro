// Streamed cache sync (`POST /dss/items/soup/graphql/stream`) monitors, added
// for its rollout behind the `enable-streamed-cache-sync` client flag.
//
// New monitors, not adopted from the UI, so they are not `protect`ed — tune or
// remove them freely once the rollout settles. There is no baseline yet: every
// threshold is a starting point. None pages; the operator's kill switch is the
// PostHog service flag `disable-soup-sync-stream` (every stream answers 403
// and clients sync by paging).
//
// The server's spans and fields are described in
// services/document_storage_service/AGENTS.md and crates/graphql/soup_sync_stream;
// `soup.sync_stream` and its `.page`, `.budget_admit` and `.budget_charge`
// children are `_dd.measured`, so they produce `trace.Internal.*` metrics by
// resource. Span fields are read through span-based metrics, which count
// every ingested span rather than the indexed sample.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

const DSS = 'service:cloud-storage-service';
const STREAM_ROUTE = `${DSS},env:prod,resource_name:post_/dss/items/soup/graphql/stream`;
const STREAM = `${DSS} operation_name:soup.sync_stream`;
const PAGE = `${DSS} operation_name:soup.sync_stream.page`;
const PASS = 'service:web-app operation_name:graphql_cache.sync.pass';
const PAGED_RUN = 'service:web-app operation_name:graphql_cache.backfill.run';
const LOGS = `${DSS} env:prod`;

const byEnv = { path: 'env', tagName: 'env' };
const spanTag = (path: string, tagName: string) => ({
  path: `@${path}`,
  tagName,
});

function syncMonitor(
  name: string,
  args: {
    name: string;
    type: string;
    query: string;
    description: string;
    critical: string;
    warning: string;
  }
): datadog.Monitor {
  return new datadog.Monitor(
    name,
    {
      name: args.name,
      type: args.type,
      query: args.query,
      message: `${args.description}

Turn the stream off for everyone with the PostHog flag \`disable-soup-sync-stream\` (clients then sync by paging within about 30 s); roll the client flag \`enable-streamed-cache-sync\` back by percentage when the cause is load. Runbook: docs/runbooks/streamed-cache-sync.md.

${notify({ pages: false })}`,
      tags: [
        'env:prod',
        'service:cloud-storage-service',
        'rollout:streamed-cache-sync',
      ],
      priority: '3',
      monitorThresholds: { critical: args.critical, warning: args.warning },
      renotifyInterval: RENOTIFY_MINUTES,
      // Counts are sparse while the rollout is small; an empty count must
      // read as zero rather than alert.
      requireFullWindow: false,
      onMissingData: 'default',
      includeTags: true,
      notifyAudit: false,
    },
    { dependsOn: goalertWebhooks }
  );
}

// Span-based metrics over every ingested span.
new datadog.SpansMetric('soup-sync-stream-streams', {
  name: 'macro.soup_sync.streams',
  compute: { aggregationType: 'count' },
  filter: { query: STREAM },
  groupBies: [
    byEnv,
    spanTag('sync.pass', 'pass'),
    spanTag('sync.end_reason', 'end_reason'),
    spanTag('sync.out_of_budget', 'out_of_budget'),
    spanTag('sync.budget_unavailable', 'budget_unavailable'),
    spanTag('sync.client', 'client'),
  ],
});

new datadog.SpansMetric('soup-sync-stream-replica-lag', {
  name: 'macro.soup_sync.replica_lag_ms',
  compute: {
    aggregationType: 'distribution',
    path: '@sync.replica_lag_ms',
    includePercentiles: true,
  },
  filter: { query: `${STREAM} @sync.replica_position:known` },
  groupBies: [byEnv],
});

new datadog.SpansMetric('soup-sync-stream-page-wait', {
  name: 'macro.soup_sync.page.wait_ms',
  compute: {
    aggregationType: 'distribution',
    path: '@sync.wait_ms',
    includePercentiles: true,
  },
  filter: { query: PAGE },
  groupBies: [byEnv],
});

new datadog.SpansMetric('soup-sync-stream-pages', {
  name: 'macro.soup_sync.pages',
  compute: { aggregationType: 'count' },
  filter: { query: PAGE },
  groupBies: [
    byEnv,
    spanTag('sync.lane', 'lane'),
    spanTag('sync.page_outcome', 'outcome'),
    spanTag('sync.listed', 'listed'),
  ],
});

// Client spans (apps/web/src/lib/queries/soup/sync/telemetry.ts). A pass
// ends `complete`, `interrupted`, `fallback` (handed to the paged backfill;
// `cache.sync_fallback_reason` says why), or the failure kind it gave up on.
// `app.platform` is the web app's resource attribute (`web`, `desktop`,
// `ios`, `android`).
new datadog.SpansMetric('soup-sync-stream-passes', {
  name: 'macro.soup_sync.client.passes',
  compute: { aggregationType: 'count' },
  filter: { query: PASS },
  groupBies: [
    byEnv,
    spanTag('cache.sync_pass', 'pass'),
    spanTag('cache.sync_outcome', 'outcome'),
    spanTag('cache.sync_fallback_reason', 'fallback_reason'),
    spanTag('app.platform', 'platform'),
  ],
});

// Paged backfill runs (apps/web/src/lib/queries/soup/backfill.ts):
// `cache.sync_mode` is `paged` with the streamed sync flag off
// (`fallback_reason:flag_off`) and `paged_fallback` after a pass handed
// over, with the pass's reason.
new datadog.SpansMetric('soup-sync-stream-paged-runs', {
  name: 'macro.soup_sync.client.paged_runs',
  compute: { aggregationType: 'count' },
  filter: { query: PAGED_RUN },
  groupBies: [
    byEnv,
    spanTag('cache.sync_mode', 'mode'),
    spanTag('cache.sync_fallback_reason', 'fallback_reason'),
    spanTag('cache.sync_outcome', 'outcome'),
    spanTag('app.platform', 'platform'),
  ],
});

// Keeps every failed stream, client stream and pass with the rest of its
// trace; successes are left to the default sampling.
new datadog.ApmRetentionFilter('soup-sync-stream-errors', {
  name: 'Streamed cache sync failures',
  enabled: true,
  filterType: 'spans-sampling-processor',
  filter: {
    query: `(${STREAM} OR (service:web-app operation_name:graphql_cache.sync.*)) status:error`,
  },
  rate: '1.0',
  traceRate: '1.0',
});

// M1: the route's own error spans. Refusals are 403, 409, 426 and 429, which
// are not errors; this counts 5xx (a catalog bug answers 500) and dropped
// connections.
syncMonitor('soup-sync-stream-route-errors', {
  name: '[PROD] Streamed cache sync: stream request errors',
  type: 'query alert',
  query: `sum(last_15m):sum:trace.http.server.request.errors{${STREAM_ROUTE}}.as_count() > 40`,
  description:
    'POST /dss/items/soup/graphql/stream produced {{value}} error spans in 15 minutes. A 500 with "soup sync stream lane catalog is invalid" in the logs is a server bug: switch the stream off.',
  critical: '40',
  warning: '20',
});

// M2: a task holding its most open streams (128) answers 429.
syncMonitor('soup-sync-stream-slots-full', {
  name: '[PROD] Streamed cache sync: stream slots full',
  type: 'log alert',
  query: `logs("${LOGS} \\"soup sync stream refused: every stream slot is taken\\"").index("*").rollup("count").last("15m") > 50`,
  description:
    'cloud-storage-service refused {{value}} sync streams in 15 minutes because a task held its most open streams. Check `soup_sync.streams.open` and `soup_sync.turns.waiting` by task; more tasks or fewer streaming clients relieve it.',
  critical: '50',
  warning: '1',
});

// M3: per-user budget refusals (429).
syncMonitor('soup-sync-stream-budget-refusals', {
  name: '[PROD] Streamed cache sync: {{[@sync.budget].name}} budget refusals high',
  type: 'log alert',
  query: `logs("${LOGS} \\"soup sync stream refused: the user's budget is spent\\"").index("*").rollup("count").by("@sync.budget").last("15m") > 200`,
  description:
    '{{value}} sync streams were refused in 15 minutes because a user spent their `{{[@sync.budget].name}}` budget. Many users at once points to a client restarting streams in a loop (starts) or a slow lane (page time).',
  critical: '200',
  warning: '50',
});

// M4: one lane failing for many users.
syncMonitor('soup-sync-stream-lane-failures', {
  name: '[PROD] Streamed cache sync: lane {{[@sync.lane].name}} failing',
  type: 'log alert',
  query: `logs("${LOGS} \\"soup sync stream lane failed\\"").index("*").rollup("count").by("@sync.lane").last("15m") > 50`,
  description:
    'Lane `{{[@sync.lane].name}}` failed {{value}} times in 15 minutes. `@sync.error` says why; "page timed out" means its statement takes over 45 s for some users.',
  critical: '50',
  warning: '20',
});

// M5: the budget store failing open.
syncMonitor('soup-sync-stream-budget-unavailable', {
  name: '[PROD] Streamed cache sync: budget store unavailable',
  type: 'log alert',
  query: `logs("${LOGS} \\"soup sync stream budget unavailable\\"").index("*").rollup("count").last("15m") > 100`,
  description:
    'cloud-storage-service could not read the sync budget in Redis {{value}} times in 15 minutes; streams run uncharged meanwhile. Check the DSS Redis.',
  critical: '100',
  warning: '20',
});

// M6: streams waiting for a page slot.
syncMonitor('soup-sync-stream-page-wait', {
  name: '[PROD] Streamed cache sync: page-turn wait high',
  type: 'query alert',
  query:
    'percentile(last_30m):p95:macro.soup_sync.page.wait_ms{env:prod} > 10000',
  description:
    'p95 wait for a page slot is {{value}} ms over 30 minutes: tasks have more streaming users than their 8 page slots serve.',
  critical: '10000',
  warning: '5000',
});

// M7: streams ending at their deadline or failing.
syncMonitor('soup-sync-stream-deadline-share', {
  name: '[PROD] Streamed cache sync: streams ending at their deadline',
  type: 'query alert',
  query:
    'sum(last_30m):sum:macro.soup_sync.streams{env:prod,end_reason:deadline}.as_count() / (sum:macro.soup_sync.streams{env:prod}.as_count() + 50) > 0.2',
  description:
    'More than 20% of sync streams ended at their 5-minute deadline or out of budget (beyond a floor of 50 streams). Pages are slow or waiting long for their turn.',
  critical: '0.2',
  warning: '0.1',
});

syncMonitor('soup-sync-stream-end-error', {
  name: '[PROD] Streamed cache sync: streams ending in error',
  type: 'query alert',
  query:
    'sum(last_15m):sum:macro.soup_sync.streams{env:prod,end_reason:error}.as_count() > 5',
  description:
    '{{value}} sync streams ended with `end: error` (a frame failed to encode) in 15 minutes. Find them by `@sync.end_reason:error` and the "soup sync stream frame failed to encode" log.',
  critical: '5',
  warning: '1',
});

// M8: client passes failing or falling back to paging. A pass's failure
// outcomes are `http`, `stream`, `stalled` and `write` (its span is an
// error); `interrupted` (the app stopped it), `aborted` (the cache host
// stopped it), `busy` and `fallback` are not failures.
syncMonitor('soup-sync-stream-client-failures', {
  name: '[PROD] Streamed cache sync: client passes failing',
  type: 'query alert',
  query:
    'sum(last_30m):sum:macro.soup_sync.client.passes{env:prod,!outcome:complete,!outcome:interrupted,!outcome:aborted,!outcome:busy,!outcome:fallback,!outcome:unsupported}.as_count() / (sum:macro.soup_sync.client.passes{env:prod}.as_count() + 50) > 0.1',
  description:
    'More than 10% of client sync passes failed in 30 minutes (beyond a floor of 50). Group by `platform` and `outcome`. Only clients in the `enable-browser-otel` cohort report.',
  critical: '0.1',
  warning: '0.05',
});

syncMonitor('soup-sync-stream-client-fallback', {
  name: '[PROD] Streamed cache sync: clients falling back to paging ({{fallback_reason.name}})',
  type: 'query alert',
  query:
    'sum(last_30m):sum:macro.soup_sync.client.passes{env:prod,outcome:fallback} by {fallback_reason}.as_count() > 20',
  description:
    '{{value}} client sync passes handed over to the paged backfill in 30 minutes because of `{{fallback_reason.name}}`. `server_refused` is expected while `disable-soup-sync-stream` is on (403); otherwise the server refused with a 4xx (`@cache.sync_refused_status`: 426 protocol, 400 bad request). `host_unsupported` is a native build without the stream, `repeated_stops` a sync stopped after its retries again and again, `busy_too_long` a server that stayed busy past the wait, `defect` an unexpected error in the sync code of the web app (its `Telemetry.error` log has the cause). `macro.soup_sync.client.paged_runs` by `mode` and `fallback_reason` shows the paged runs that follow.',
  critical: '20',
  warning: '10',
});
