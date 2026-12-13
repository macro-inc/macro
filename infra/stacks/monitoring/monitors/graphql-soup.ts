// GraphQL soup monitors, added for its rollout.
//
// New monitors, not adopted from the UI, so they are not `protect`ed — tune or
// remove them freely once the rollout settles. The rollout-era capacity
// monitors (DSS CPU and task count, macro-db-prod connections, gateway bytes
// and active connections) were removed on 2026-12-05: they fired on ordinary
// traffic. Two capacity monitors replace them: CPU at the task cap and gateway
// connection rejections. macrodb.ts watches database connections and CPU (its
// `macrodb-cpu` replaced this file's macro-db-prod CPU monitor on 2026-12-12).
//
// Thresholds sit above the 7 days before the 2026-10-11 ramp: none of these
// would have fired in that week except where noted. Request volume and
// websocket upgrades were raised on 2026-11-04 from post-rollout traffic. PostHog covers
// the client side (exceptions, browser cache and draft-queue logs, usage) on
// https://us.posthog.com/project/299018/dashboard/2198651.
//
// GraphQL resolver errors return HTTP 200 on a single path, so the endpoint
// monitors can't see them. The per-operation monitors read the `graphql.execute`
// span, whose APM resource is `graphql.<type>.<operationName>` (lowercased in
// metric tags) once https://github.com/macro-inc/macro/pull/7911 deploys; until
// then they have no data.
// Datadog files the `graphql.execute` span's stats under
// `trace.graphql.server.request`, not `trace.Internal`: the error-rate monitor
// reads that metric (`trace.Internal` keeps only a few thousand stray hits a
// day). The count, latency and unauthenticated monitors still read
// `trace.Internal`; moving them changes what they fire on, so they wait for
// their own retune.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

const GRAPHQL =
  'service:cloud-storage-service,env:prod,resource_name:post_/dss/items/soup/graphql';
// Excludes the pre-#7911 resource, which only covers the few spans that happen
// to be top-level and has a different latency profile, and the streamed cache
// sync's lane pages (`graphql.sync_stream.<operationName>`): a lane page loads
// up to 500 rows with their details, far slower than an app request, and
// soup-sync-stream.ts watches it.
const GRAPHQL_OPERATIONS =
  'service:cloud-storage-service,env:prod,resource_name:graphql.*,!resource_name:graphql.execute,!resource_name:graphql.sync_stream.*';
const GRAPHQL_WS =
  'service:cloud-storage-service,env:prod,resource_name:get_/dss/items/soup/graphql/ws';
const DSS =
  'clustername:cloud-storage-cluster-prod,servicename:cloud-storage-service*';
const DSS_TARGET_GROUP =
  'targetgroup:targetgroup/prod-cloud-storage-service-tg/efcc30d4d72a4d50';
const GATEWAY_ALB = 'loadbalancer:app/prod-gateway-alb/8e99d35bdc70b1c9';

const CLIENT_CONTEXT =
  'Client-side view: https://us.posthog.com/project/299018/dashboard/2198651';

function rolloutMonitor(
  name: string,
  args: {
    name: string;
    type: string;
    query: string;
    description: string;
    critical: string;
    warning?: string;
    criticalRecovery?: string;
    warningRecovery?: string;
    service: string;
    severe?: boolean;
  }
): datadog.Monitor {
  return new datadog.Monitor(
    name,
    {
      name: args.name,
      type: args.type,
      query: args.query,
      message: `${args.description}

${CLIENT_CONTEXT}

${notify({ pages: args.severe ?? false })}`,
      tags: ['env:prod', `service:${args.service}`, 'rollout:graphql-soup'],
      priority: args.severe ? '2' : '3',
      monitorThresholds: {
        critical: args.critical,
        warning: args.warning,
        criticalRecovery: args.criticalRecovery,
        warningRecovery: args.warningRecovery,
      },
      renotifyInterval: RENOTIFY_MINUTES,
      // APM and log counts are sparse at night; a full window would skip
      // evaluations, and an empty count must read as zero rather than alert.
      requireFullWindow: false,
      onMissingData: 'default',
      includeTags: true,
      notifyAudit: false,
    },
    { dependsOn: goalertWebhooks }
  );
}

// Latency. The endpoint's p95 is long-tailed even when healthy (30-minute p95
// had a 99th percentile of 8.5s), so the median is the user-facing signal and
// p95 only catches a broad slowdown.
rolloutMonitor('graphql-soup-latency-p50', {
  name: '[PROD] GraphQL soup: median request latency high',
  type: 'query alert',
  query: `percentile(last_30m):p50:trace.http.server.request{${GRAPHQL}} > 1`,
  description:
    'Median latency of POST /dss/items/soup/graphql is above {{threshold}}s (normal is about 35ms). No depth, complexity, or timeout limits exist yet, so check for an expensive query or DB contention.',
  critical: '1',
  warning: '0.5',
  service: 'cloud-storage-service',
});

rolloutMonitor('graphql-soup-latency-p95', {
  name: '[PROD] GraphQL soup: p95 request latency high',
  type: 'query alert',
  query: `percentile(last_30m):p95:trace.http.server.request{${GRAPHQL}} > 10`,
  description:
    'p95 latency of POST /dss/items/soup/graphql is above {{threshold}}s over 30 minutes (normal median p95 is under 1s).',
  critical: '10',
  warning: '8',
  service: 'cloud-storage-service',
});

rolloutMonitor('graphql-soup-error-spans', {
  name: '[PROD] GraphQL soup: request error spans high',
  type: 'query alert',
  query: `sum(last_15m):sum:trace.http.server.request.errors{${GRAPHQL}}.as_count() > 40`,
  description:
    'POST /dss/items/soup/graphql produced {{value}} error spans in 15 minutes (normal median 4, max 31).',
  critical: '40',
  warning: '20',
  service: 'cloud-storage-service',
});

// Per operation. Only resolver failures for signed-in callers mark the span
// errored; coded domain errors and unauthenticated requests do not. These
// series don't exist before #7911, so the thresholds below are starting points
// rather than back-tested.
rolloutMonitor('graphql-soup-operation-errors', {
  name: '[PROD] GraphQL soup: {{resource_name.name}} resolver errors high',
  type: 'query alert',
  query: `sum(last_15m):sum:trace.Internal.errors{${GRAPHQL_OPERATIONS}} by {resource_name}.as_count() > 20`,
  description:
    'GraphQL operation `{{resource_name.name}}` had {{value}} failed executions in 15 minutes. Find the failing resolver path with the "graphql resolver error" logs grouped by `@graphql.error.path`.',
  critical: '20',
  warning: '10',
  service: 'cloud-storage-service',
});

// The +200 keeps quiet operations from alerting on a couple of errors: it
// fires once errors exceed 5% of requests plus 10.
rolloutMonitor('graphql-soup-operation-error-rate', {
  name: '[PROD] GraphQL soup: {{resource_name.name}} error rate high',
  type: 'query alert',
  query: `sum(last_15m):sum:trace.graphql.server.request.errors{${GRAPHQL_OPERATIONS}} by {resource_name}.as_count() / (sum:trace.graphql.server.request.hits{${GRAPHQL_OPERATIONS}} by {resource_name}.as_count() + 200) > 0.05`,
  description:
    'More than 5% of `{{resource_name.name}}` executions failed in 15 minutes (beyond a 10-error floor).',
  critical: '0.05',
  warning: '0.02',
  service: 'cloud-storage-service',
});

rolloutMonitor('graphql-soup-operation-latency-p95', {
  name: '[PROD] GraphQL soup: {{resource_name.name}} p95 latency high',
  type: 'query alert',
  query: `percentile(last_30m):p95:trace.Internal{${GRAPHQL_OPERATIONS}} by {resource_name} > 3`,
  description:
    'p95 execution time of GraphQL operation `{{resource_name.name}}` is above {{threshold}}s over 30 minutes. The endpoint p95 mixes every operation, so one slow resolver shows up here first.',
  critical: '3',
  warning: '2',
  service: 'cloud-storage-service',
});

// One alert for the whole endpoint, not one per operation: a database
// slowdown fails every operation at once (2026-12-12: pool timeouts sent
// fifteen alerts, one per operation, within minutes). Outside such incidents
// the 15-minute total peaked at 50 in the five days to 2026-12-12 (a few in a
// typical window), so 100 fires on a broad failure; the old 20-per-operation warning fired
// on routine blips. The message says how to find the operation.
rolloutMonitor('graphql-soup-resolver-error-logs', {
  name: '[PROD] GraphQL soup: resolver error logs high',
  type: 'log alert',
  query:
    'logs("service:cloud-storage-service env:prod status:error \\"graphql resolver error\\"").index("*").rollup("count").last("15m") > 100',
  description:
    'cloud-storage-service logged {{value}} "graphql resolver error" lines in 15 minutes. Each response logs at most 10 errors. Group the logs by `@graphql.resource` to find the operations and by `@graphql.error.path` to find the resolver; the same trace\'s error logs carry the cause (a database pool or statement timeout points at macro-db-prod).',
  critical: '100',
  service: 'cloud-storage-service',
});

// Anonymous callers are collapsed into one resource per operation type, so a
// surge here is likely probing (S5). There is no baseline before #7911; retune
// after its first day.
rolloutMonitor('graphql-soup-unauthenticated-mutations', {
  name: '[PROD] GraphQL soup: unauthenticated mutations',
  type: 'query alert',
  query:
    'sum(last_15m):sum:trace.Internal.hits{service:cloud-storage-service,env:prod,resource_name:graphql.mutation.unauthenticated}.as_count() > 50',
  description:
    'cloud-storage-service received {{value}} GraphQL mutations without a signed-in user in 15 minutes. Check the caller IPs on the `graphql.mutation.unauthenticated` spans.',
  critical: '50',
  warning: '20',
  service: 'cloud-storage-service',
});

// Volume. There is no rate limit on the endpoint, so a client retry loop or
// reconnect herd shows up here before it shows up as errors. Thresholds sit
// at about 1.5x and 2x the 15-minute peaks of the 7 days to 2026-11-04, after
// the flag reached 100% and traffic levelled off; none would have fired in
// the 14 days to then. Recovery thresholds keep a value hovering at a
// threshold from flapping. Retune if the client polls or reconnects more.
rolloutMonitor('graphql-soup-request-volume', {
  name: '[PROD] GraphQL soup: request volume surge',
  type: 'query alert',
  query: `sum(last_15m):sum:trace.http.server.request.hits{${GRAPHQL}}.as_count() > 100000`,
  description:
    'POST /dss/items/soup/graphql received {{value}} requests in 15 minutes (weekday median about 27k, US daytime 39k-46k, 7-day peak 51k). Roughly double the daytime rate points to a client retry loop; check it before scaling.',
  critical: '100000',
  criticalRecovery: '80000',
  warning: '75000',
  warningRecovery: '60000',
  service: 'cloud-storage-service',
});

// Each deploy drains tasks and their clients reconnect at once: 130-340
// upgrades in a minute, up to 733 in 15 minutes. Clients also reconnect at
// about minute 27 of every hour (65-120 in that minute). In the three days to
// 2026-12-12 the 15-minute count had a median of 281, p90 358 and a peak of
// 865. The live monitor still had the rollout's 300/150 from 2026-10-29,
// because this stack had not been applied since: it fired on ordinary
// traffic until Deploy Monitoring applied main.
rolloutMonitor('graphql-soup-websocket-surge', {
  name: '[PROD] GraphQL soup: websocket upgrade surge',
  type: 'query alert',
  query: `sum(last_15m):sum:trace.http.server.request.hits{${GRAPHQL_WS}}.as_count() > 1800`,
  description:
    'GraphQL websocket upgrades reached {{value}} in 15 minutes (normal 200-460, peak 865 when a deploy drained tasks). Above that, clients are reconnecting in a loop rather than once.',
  critical: '1800',
  criticalRecovery: '1400',
  warning: '1200',
  warningRecovery: '950',
  service: 'cloud-storage-service',
});

// Document storage service capacity. CPU alone isn't news: autoscaling adds
// tasks at 70% (infra/stacks/cloud-storage-service/cloud-storage-service.ts),
// so this fires only once the service runs at its cap of 7 tasks
// (`maxCapacity`) and is still above that target. The second factor is 1 at
// 7 desired tasks and 0 below; change it with the cap.
rolloutMonitor('dss-cpu-at-capacity', {
  name: '[PROD] cloud-storage-service CPU high at its task cap',
  type: 'query alert',
  query: `avg(last_15m):avg:aws.ecs.service.cpuutilization{${DSS}} * clamp_max(clamp_min(avg:aws.ecs.service.desired{${DSS}} - 6, 0), 1) > 70`,
  description:
    'cloud-storage-service CPU is above {{threshold}}% while it already runs its maximum of 7 tasks, so autoscaling cannot add more. Raise the cap or find the expensive requests.',
  critical: '70',
  service: 'cloud-storage-service',
});

rolloutMonitor('graphql-soup-dss-memory', {
  name: '[PROD] GraphQL soup: cloud-storage-service memory high',
  type: 'query alert',
  query: `avg(last_15m):avg:aws.ecs.service.memory_utilization{${DSS}} > 70`,
  description:
    'cloud-storage-service memory is above {{threshold}}% (pre-rollout max was 41%). GraphQL request bodies are unbounded, so check for oversized requests.',
  critical: '70',
  warning: '50',
  service: 'cloud-storage-service',
});

// A rate, not a count: at about 80,000 requests in 15 minutes, a fixed 25
// errors is 0.03% and paged on routine volume (1,832 critical windows from
// 2026-11-13 to 12-04, median 0.23%). Both real November incidents (11-14 and
// 11-19) passed 1%; nothing after 11-21 reached 0.5%. Adding 1,000 to the
// requests raises the errors a quiet window needs (6 of 100 still pages); it
// is smoothing, not a minimum volume. One page, no warning band.
rolloutMonitor('graphql-soup-dss-5xx', {
  name: '[PROD] GraphQL soup: cloud-storage-service target group 5xx rate',
  type: 'query alert',
  query: `sum(last_15m):sum:aws.applicationelb.httpcode_target_5xx{${DSS_TARGET_GROUP}}.as_count() / (sum:aws.applicationelb.request_count{${DSS_TARGET_GROUP}}.as_count() + 1000) > 0.005`,
  description:
    'More than 0.5% of cloud-storage-service requests through the ALB returned 5xx in 15 minutes (normal about 0.1%). Find the failing routes in the DSS access logs by target status.',
  critical: '0.005',
  criticalRecovery: '0.004',
  service: 'cloud-storage-service',
  severe: true,
});

// Load balancer. The gateway ALB is shared by every prod-gateway service; it
// reports rejected connections only when it has some, so no data is healthy.
// A rejection means the load balancer hit its connection limit.
rolloutMonitor('gateway-alb-rejected-connections', {
  name: '[PROD] prod-gateway-alb rejecting connections',
  type: 'query alert',
  query: `sum(last_15m):sum:aws.applicationelb.rejected_connection_count{${GATEWAY_ALB}}.as_count() > 4`,
  description:
    'prod-gateway-alb rejected {{value}} connections in 15 minutes because it reached its maximum connection count. Clients see connection failures for every service behind the gateway.',
  critical: '4',
  service: 'prod-gateway-alb',
});

// Browser OTel is gated by `enable-browser-otel`, so volume is low; this only
// catches a large cache failure among users who have it.
rolloutMonitor('graphql-soup-web-cache-logs', {
  name: '[PROD] GraphQL soup: web-app graphql-cache error logs',
  type: 'log alert',
  query:
    'logs("service:web-app status:error graphql-cache").index("*").rollup("count").last("15m") > 150',
  description:
    'web-app logged {{value}} graphql-cache errors in 15 minutes. See the PostHog dashboard for the full browser view.',
  critical: '150',
  warning: '75',
  service: 'web-app',
});
