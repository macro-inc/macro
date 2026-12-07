// The connector service (services/connector_service, stack
// infra/stacks/connector-service): one dashboard for dev and prod (template
// variable `env`), the span- and log-based metrics it and the monitors read,
// and the alert definitions both share. What each metric reads from the
// service is listed in monitors/connector-service.ts, which declares the
// monitors; renaming a span, field or log line there empties a graph here.
import * as datadog from '@pulumi/datadog';
import { graphGroup, thresholdGraph } from '../prod-monitor';

export const SERVICE = 'connector-service';
const SPANS = `service:${SERVICE}`;

type GroupBy = datadog.types.input.SpansMetricGroupBy;
const ENV: GroupBy = { path: 'env', tagName: 'env' };
const field = (path: string, tagName = path): GroupBy => ({
  path: `@${path}`,
  tagName,
});

// --- Span-based metrics (from every ingested span, not only indexed ones) ---
// Their names and computes can't change once created: add a new metric.

/** `connector.call`: one per proxied call, by provider, outcome and vendor status. */
new datadog.SpansMetric('connector-call', {
  name: 'macro.connector.call',
  filter: { query: `${SPANS} resource_name:connector.call` },
  compute: { aggregationType: 'count' },
  groupBies: [ENV, field('provider'), field('outcome'), field('status')],
});

/** `connector.refresh`: one per token refresh attempt, by provider and outcome. */
new datadog.SpansMetric('connector-refresh', {
  name: 'macro.connector.refresh',
  filter: { query: `${SPANS} resource_name:connector.refresh` },
  compute: { aggregationType: 'count' },
  groupBies: [ENV, field('provider'), field('outcome')],
});

/** The connect flow's steps, by step and outcome (`ok` or an error kind). */
new datadog.SpansMetric('connector-connect', {
  name: 'macro.connector.connect',
  filter: {
    query: `${SPANS} resource_name:(connector.begin OR connector.hosted.page OR connector.hosted.callback OR connector.confirm)`,
  },
  compute: { aggregationType: 'count' },
  groupBies: [
    ENV,
    { path: 'resource_name', tagName: 'step' },
    field('connector.outcome', 'outcome'),
    field('connector.provider', 'provider'),
  ],
});

/** `connector.refresh_due`'s `backed_off`: due tokens waiting out a failed refresh, per round. */
new datadog.SpansMetric('connector-refresh-backed-off', {
  name: 'macro.connector.refresh_due.backed_off',
  filter: { query: `${SPANS} resource_name:connector.refresh_due` },
  compute: {
    aggregationType: 'distribution',
    path: '@backed_off',
    includePercentiles: false,
  },
  groupBies: [ENV],
});

/** `connector.refresh_due`'s `oldest_due_age_seconds`: how long the oldest due token has been due, per round. */
new datadog.SpansMetric('connector-refresh-oldest-due-age', {
  name: 'macro.connector.refresh_due.oldest_due_age_seconds',
  filter: { query: `${SPANS} resource_name:connector.refresh_due` },
  compute: {
    aggregationType: 'distribution',
    path: '@oldest_due_age_seconds',
    includePercentiles: false,
  },
  groupBies: [ENV],
});

/** `connector.events.deliver_due`'s `failed` and `delivered`: events per delivery round. */
for (const outcome of ['failed', 'delivered'] as const) {
  new datadog.SpansMetric(`connector-events-${outcome}`, {
    name: `macro.connector.events.${outcome}`,
    filter: { query: `${SPANS} resource_name:connector.events.deliver_due` },
    compute: {
      aggregationType: 'distribution',
      path: `@${outcome}`,
      includePercentiles: false,
    },
    groupBies: [ENV],
  });
}

// --- Log-based metrics ---

/** The vault's KMS failures: a seal failed, or a sealed credential didn't open. */
new datadog.LogsMetric('connector-kms-errors', {
  name: 'macro.connector.kms_errors',
  compute: { aggregationType: 'count' },
  filter: {
    query: `${SPANS} ("sealing a credential failed" OR "a sealed credential didn't open")`,
  },
  groupBies: [
    { path: 'env', tagName: 'env' },
    { path: '@retryable', tagName: 'retryable' },
  ],
});

/** Scheduler rounds that returned an error, by job (`refresh_due`, `expire_sessions`, `deliver_events`). */
new datadog.LogsMetric('connector-round-failures', {
  name: 'macro.connector.scheduler.round_failures',
  compute: { aggregationType: 'count' },
  filter: {
    query: `${SPANS} "scheduled round failed; retrying next round"`,
  },
  groupBies: [
    { path: 'env', tagName: 'env' },
    { path: '@job', tagName: 'job' },
  ],
});

// --- Resources, by environment (`prod`, `dev`, or `$env.value`) ---

const alb = (env: string) => `loadbalancer:app/connector-service-${env}-alb/*`;
const nlb = (env: string) => `loadbalancer:net/connector-service-${env}-nlb/*`;
const db = (env: string) => `dbinstanceidentifier:connector-${env}`;
const tasks = (env: string) =>
  `clustername:cloud-storage-cluster-${env},servicename:connector-service-${env}*`;
const waf = (env: string) => `webacl:connector-service-${env}-waf`;
/** The NAT gateways carry the stack's tags (`network.ts`); the AWS integration imports them. */
const nat = (env: string) => `project:connector-service,environment:${env}`;
/**
 * The private API's server spans: the service's, minus the public pages'
 * GET routes and health checks. A hosted form's `POST /connect/{session_code}`
 * can't be told from the private `POST /connect/{provider}` by resource, so it
 * counts here.
 */
const privateApi = (env: string) =>
  `env:${env},service:${SERVICE},!resource_name:get_/connect/*,!resource_name:get_/v1/oauth/*,!resource_name:get_/installed,!resource_name:get_/health`;

const edgeFivexx = (env: string) =>
  `default_zero(sum:aws.applicationelb.httpcode_target_5xx{${alb(env)}}.as_count()) + default_zero(sum:aws.applicationelb.httpcode_elb_5xx{${alb(env)}}.as_count())`;

/**
 * One alert: the series a monitor and its graph share, how the monitor
 * reduces it, and its thresholds. `monitors/connector-service.ts` declares
 * each once per environment, the same in dev and prod.
 */
export type ConnectorAlert = {
  /** Monitor resource name, before `-<env>`. */
  key: string;
  title: string;
  /** The graphed series for an environment (`prod`, `dev` or `$env.value`). */
  series: (env: string) => string;
  /** The monitor's reducer and window, e.g. `sum(last_10m)`. */
  window: string;
  comparator: '>' | '<';
  critical: string;
  warning?: string;
  /** Pages on-call in prod. Dev never notifies anyone. */
  pages: boolean;
  description: string;
  /** `docs/runbooks/<file>#<heading>`. */
  runbook: string;
};

export const CONNECTOR_ALERTS: ConnectorAlert[] = [
  {
    key: 'connector-edge-5xx',
    title: 'Connector public edge 5xx rate',
    series: (env) =>
      `(${edgeFivexx(env)}) / (sum:aws.applicationelb.request_count{${alb(env)}}.as_count() + 20)`,
    window: 'sum(last_10m)',
    comparator: '>',
    critical: '0.05',
    warning: '0.02',
    pages: true,
    description:
      'More than 5% of requests to the public ALB (hosted connect pages, OAuth callback, client metadata) answered 5xx over 10 minutes: users can’t connect apps. ELB 5xx with no target 5xx means no healthy task; target 5xx means the service is failing.',
    runbook: 'docs/runbooks/connector-rollback.md#edge-and-service-alerts',
  },
  {
    key: 'connector-private-api-5xx',
    title: 'Connector private API 5xx rate',
    series: (env) =>
      `default_zero(sum:trace.http.server.request.errors{${privateApi(env)}}.as_count()) / (sum:trace.http.server.request.hits{${privateApi(env)}}.as_count() + 20)`,
    window: 'sum(last_10m)',
    comparator: '>',
    critical: '0.05',
    warning: '0.02',
    pages: false,
    description:
      'More than 5% of private API requests from the agent harness and document storage answered 5xx over 10 minutes. 503 is `Unavailable`: KMS, the database or a vendor that is down. Split by resource_name in APM.',
    runbook: 'docs/runbooks/connector-rollback.md#edge-and-service-alerts',
  },
  {
    key: 'connector-kms-errors',
    title: 'Connector vault KMS errors',
    series: (env) =>
      `default_zero(sum:macro.connector.kms_errors{env:${env}}.as_count())`,
    window: 'sum(last_5m)',
    comparator: '>',
    critical: '0',
    pages: true,
    description:
      'The vault failed a KMS call: a credential could not be sealed or opened. `retryable:true` is throttling or a KMS outage (calls fail with 503); `retryable:false` is a refusal (key policy, role, encryption context), and the connection reads as needing reauth. Expected while a grant cut runbook is in progress.',
    runbook: 'docs/runbooks/connector-kms-grant-cut.md#kms-errors-alert',
  },
  {
    key: 'connector-refresh-failures',
    title: 'Connector token refresh failure rate by provider',
    series: (env) =>
      `default_zero(sum:macro.connector.refresh{env:${env},outcome:failed} by {provider}.as_count()) / (sum:macro.connector.refresh{env:${env}} by {provider}.as_count() + 10)`,
    window: 'sum(last_30m)',
    comparator: '>',
    critical: '0.2',
    warning: '0.1',
    pages: false,
    description:
      'Over 20% of token refreshes for {{provider.name}} failed in 30 minutes (not revoked: the vendor errored, timed out or answered something unreadable). Usually the vendor is down or rate-limiting; a rotated or wrong client secret also shows here.',
    runbook:
      'docs/runbooks/connector-vendor-down.md#refresh-failures-for-one-provider',
  },
  {
    key: 'connector-housekeeping-lag',
    title: 'Connector due tokens waiting over 10 minutes',
    // The oldest due token has been due for over 10 minutes in every
    // refresh round of the last 5 minutes.
    series: (env) =>
      `default_zero(max:macro.connector.refresh_due.oldest_due_age_seconds{env:${env}})`,
    window: 'min(last_5m)',
    comparator: '>',
    critical: '600',
    pages: false,
    description:
      'A token has been due for refresh for over 10 minutes, so it is close to expiring unrefreshed. See the refresh failure graph for which provider.',
    runbook: 'docs/runbooks/connector-vendor-down.md#token-refresh-lagging',
  },
  {
    key: 'connector-scheduler-failing',
    title: 'Connector scheduled rounds failing',
    series: (env) =>
      `default_zero(sum:macro.connector.scheduler.round_failures{env:${env}} by {job}.as_count().rollup(sum, 120))`,
    window: 'min(last_10m)',
    comparator: '>',
    critical: '0',
    pages: false,
    description:
      'Every {{job.name}} round for 10 minutes returned an error, so that job is doing nothing (refresh_due: tokens expire unrefreshed; deliver_events: Macro misses connection changes). Usually the database.',
    runbook: 'docs/runbooks/connector-vendor-down.md#scheduled-rounds-failing',
  },
  {
    key: 'connector-events-failing',
    title: 'Connector events delivery failing',
    series: (env) =>
      `default_zero(sum:macro.connector.events.failed{env:${env}}.rollup(sum, 60))`,
    window: 'min(last_5m)',
    comparator: '>',
    critical: '0',
    pages: false,
    description:
      'Every minute for 5 minutes, events to Macro’s events receiver failed (non-2xx, timeout or connection refused). Events wait in the outbox and are retried; after the last attempt they are given up.',
    runbook: 'docs/runbooks/connector-vendor-down.md#events-delivery-failing',
  },
  {
    key: 'connector-alb-5xx-spike',
    title: 'Connector public ALB 5xx spike',
    series: (env) => edgeFivexx(env),
    window: 'sum(last_10m)',
    comparator: '>',
    critical: '25',
    warning: '10',
    pages: false,
    description:
      'More than 25 5xx answers at the public ALB in 10 minutes, whatever the traffic: catches failures the rate alert dilutes.',
    runbook: 'docs/runbooks/connector-rollback.md#edge-and-service-alerts',
  },
  {
    key: 'connector-waf-blocked-spike',
    title: 'Connector WAF blocked requests spike',
    series: (env) =>
      `default_zero(sum:aws.wafv2.blocked_requests{${waf(env)},rule:all}.as_count())`,
    window: 'sum(last_15m)',
    comparator: '>',
    critical: '300',
    warning: '100',
    pages: false,
    description:
      'WAF blocked more than 300 requests to the public ALB in 15 minutes: a scan, an attack, or a legitimate client (an authorization server fetching client metadata) caught by a rule. The WAF log in Datadog names the rule.',
    runbook: 'docs/runbooks/connector-rollback.md#edge-and-service-alerts',
  },
  {
    key: 'connector-rds-cpu',
    title: 'Connector database CPU',
    series: (env) => `avg:aws.rds.cpuutilization{${db(env)}}`,
    window: 'avg(last_15m)',
    comparator: '>',
    critical: '80',
    warning: '60',
    pages: false,
    description:
      'The connector database averaged over 80% CPU for 15 minutes. Check Performance Insights for the top query.',
    runbook: 'docs/runbooks/connector-restore.md#database-alerts',
  },
  {
    key: 'connector-rds-storage',
    title: 'Connector database free storage (%)',
    series: (env) =>
      `100 * min:aws.rds.free_storage_space{${db(env)}} / max:aws.rds.total_storage_space{${db(env)}}`,
    window: 'avg(last_15m)',
    comparator: '<',
    critical: '5',
    warning: '8',
    pages: true,
    description:
      'Under 5% of the connector database’s storage is free. Storage autoscaling grows it at 10% free up to its cap, at most every 6 hours; this means it hit the cap or can’t keep up.',
    runbook: 'docs/runbooks/connector-restore.md#database-alerts',
  },
  {
    key: 'connector-task-count',
    title: 'Connector running tasks',
    series: (env) => `sum:aws.ecs.service.running{${tasks(env)}}`,
    window: 'max(last_10m)',
    comparator: '<',
    critical: '2',
    pages: true,
    description:
      'Fewer than 2 connector tasks ran for 10 minutes. One task left serves everything with no spare; none means the private API and the hosted pages are down. Check the service’s events and the last deploy.',
    runbook: 'docs/runbooks/connector-rollback.md#edge-and-service-alerts',
  },
];

// --- The dashboard ---

const E = '$env.value';

function lines(
  title: string,
  q: string,
  displayType: 'line' | 'bars' = 'line'
): datadog.types.input.DashboardWidget {
  return {
    timeseriesDefinition: {
      title,
      showLegend: true,
      requests: [{ q, displayType }],
    },
  };
}

export const connectorServiceDashboard = new datadog.Dashboard(
  'connector-service',
  {
    title: 'Connector service',
    description:
      'The connector service in dev or prod (pick env): every alert with its thresholds, calls and refreshes per provider, connect flows, KMS, the database, NAT and WAF. Declared in infra/stacks/monitoring/dashboards/connector-service.ts; runbooks in docs/runbooks/connector-*.md.',
    layoutType: 'ordered',
    templateVariables: [
      {
        name: 'env',
        prefix: 'env',
        availableValues: ['dev', 'prod'],
        defaults: ['prod'],
      },
    ],
    widgets: [
      graphGroup(
        'Alerts',
        CONNECTOR_ALERTS.map((alert) =>
          thresholdGraph({
            title: alert.title,
            query: alert.series(E),
            critical: alert.critical,
            warning: alert.warning,
          })
        )
      ),
      graphGroup('Traffic and errors', [
        lines(
          'Proxied calls by provider',
          `sum:macro.connector.call{env:${E}} by {provider}.as_count()`,
          'bars'
        ),
        lines(
          'Proxied call outcomes (answered or error kind)',
          `sum:macro.connector.call{env:${E}} by {outcome}.as_count()`,
          'bars'
        ),
        lines(
          'Vendor 5xx and 429 answers by provider',
          `sum:macro.connector.call{env:${E},status:5*} by {provider}.as_count(), sum:macro.connector.call{env:${E},status:429} by {provider}.as_count()`,
          'bars'
        ),
        lines(
          'Calls refused: needs reauth or rate limited, by provider',
          `sum:macro.connector.call{env:${E},outcome:needs_reauth} by {provider}.as_count(), sum:macro.connector.call{env:${E},outcome:rate_limited} by {provider}.as_count()`,
          'bars'
        ),
        lines(
          'Private API requests and errors by route',
          `sum:trace.http.server.request.hits{${privateApi(E)}} by {resource_name}.as_count(), sum:trace.http.server.request.errors{${privateApi(E)}} by {resource_name}.as_count()`,
          'bars'
        ),
        lines(
          'Private API p95 latency (s) by route',
          `p95:trace.http.server.request{${privateApi(E)}} by {resource_name}`
        ),
        lines(
          'Public ALB requests, target 5xx, ELB 5xx',
          `sum:aws.applicationelb.request_count{${alb(E)}}.as_count(), sum:aws.applicationelb.httpcode_target_5xx{${alb(E)}}.as_count(), sum:aws.applicationelb.httpcode_elb_5xx{${alb(E)}}.as_count()`,
          'bars'
        ),
        lines(
          'Private NLB active flows and unhealthy targets',
          `sum:aws.networkelb.active_flow_count{${nlb(E)}}, max:aws.networkelb.un_healthy_host_count{${nlb(E)}}`
        ),
      ]),
      graphGroup('Refreshes', [
        lines(
          'Refreshes by provider',
          `sum:macro.connector.refresh{env:${E}} by {provider}.as_count()`,
          'bars'
        ),
        lines(
          'Refresh outcomes (refreshed, reused, revoked, deferred, failed)',
          `sum:macro.connector.refresh{env:${E}} by {outcome}.as_count()`,
          'bars'
        ),
        lines(
          'Failed and revoked refreshes by provider',
          `sum:macro.connector.refresh{env:${E},outcome:failed} by {provider}.as_count(), sum:macro.connector.refresh{env:${E},outcome:revoked} by {provider}.as_count()`,
          'bars'
        ),
        lines(
          'Scheduler round failures by job',
          `sum:macro.connector.scheduler.round_failures{env:${E}} by {job}.as_count()`,
          'bars'
        ),
      ]),
      graphGroup('Connect sessions', [
        lines(
          'Connect steps (begin, page, callback, confirm)',
          `sum:macro.connector.connect{env:${E}} by {step}.as_count()`,
          'bars'
        ),
        lines(
          'Connect step failures by step and kind',
          `sum:macro.connector.connect{env:${E},!outcome:ok} by {step,outcome}.as_count()`,
          'bars'
        ),
        lines(
          'Sessions begun by provider',
          `sum:macro.connector.connect{env:${E},step:connector.begin} by {provider}.as_count()`,
          'bars'
        ),
        lines(
          'Events delivered and failed',
          `sum:macro.connector.events.delivered{env:${E}}.rollup(sum, 60), sum:macro.connector.events.failed{env:${E}}.rollup(sum, 60)`,
          'bars'
        ),
      ]),
      graphGroup('KMS', [
        lines(
          'Vault KMS errors by retryable',
          `sum:macro.connector.kms_errors{env:${E}} by {retryable}.as_count()`,
          'bars'
        ),
        // AWS/Usage has no per-key dimension: these are the whole account's.
        lines(
          'KMS API calls, whole account (Decrypt, GenerateDataKey, Sign)',
          'sum:aws.usage.call_count{service:kms AND type:api AND resource IN (decrypt,generatedatakey,sign)} by {resource}.as_count()',
          'bars'
        ),
      ]),
      graphGroup('Database', [
        lines('CPU (%)', `avg:aws.rds.cpuutilization{${db(E)}}`),
        lines(
          'Free storage (%)',
          `100 * min:aws.rds.free_storage_space{${db(E)}} / max:aws.rds.total_storage_space{${db(E)}}`
        ),
        lines('Connections', `max:aws.rds.database_connections{${db(E)}}`),
        lines(
          'Freeable memory (bytes)',
          `min:aws.rds.freeable_memory{${db(E)}}`
        ),
        lines(
          'Read and write latency (s)',
          `avg:aws.rds.read_latency{${db(E)}}, avg:aws.rds.write_latency{${db(E)}}`
        ),
      ]),
      graphGroup('Tasks, NAT and WAF', [
        lines(
          'Running and desired tasks',
          `sum:aws.ecs.service.running{${tasks(E)}}, sum:aws.ecs.service.desired{${tasks(E)}}`
        ),
        lines(
          'Task CPU and memory (%)',
          `avg:aws.ecs.service.cpuutilization{${tasks(E)}}, avg:aws.ecs.service.memory_utilization{${tasks(E)}}`
        ),
        lines(
          'NAT bytes out to vendors and back, by gateway',
          `sum:aws.natgateway.bytes_out_to_destination{${nat(E)}} by {natgatewayid}.as_count(), sum:aws.natgateway.bytes_in_from_destination{${nat(E)}} by {natgatewayid}.as_count()`,
          'bars'
        ),
        lines(
          'NAT port allocation errors and dropped packets',
          `sum:aws.natgateway.error_port_allocation{${nat(E)}}.as_count(), sum:aws.natgateway.packets_drop_count{${nat(E)}}.as_count()`,
          'bars'
        ),
        lines(
          'WAF blocked, counted and allowed requests',
          `sum:aws.wafv2.blocked_requests{${waf(E)},rule:all}.as_count(), sum:aws.wafv2.counted_requests{${waf(E)},rule:all}.as_count(), sum:aws.wafv2.allowed_requests{${waf(E)},rule:all}.as_count()`,
          'bars'
        ),
        lines(
          'WAF blocked requests by rule',
          `sum:aws.wafv2.blocked_requests{${waf(E)},!rule:all} by {rule}.as_count()`,
          'bars'
        ),
      ]),
    ],
  }
);
