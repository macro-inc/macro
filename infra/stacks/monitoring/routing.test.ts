import { beforeAll, expect, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';
import { evictStackModules } from './evict-stack-modules';

const resources: pulumi.runtime.MockResourceArgs[] = [];

beforeAll(async () => {
  pulumi.runtime.setAllConfig(
    {
      'monitoring:goalertIntegrationKey': 'integration-key',
      'monitoring:goalertNotifyIntegrationKey': 'notify-integration-key',
    },
    [
      'monitoring:goalertIntegrationKey',
      'monitoring:goalertNotifyIntegrationKey',
    ]
  );
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        // Datadog returns a dashboard's url as a path under the site.
        const state =
          args.type === 'datadog:index/dashboard:Dashboard'
            ? { ...args.inputs, url: `/dashboard/${args.name}/title` }
            : args.inputs;
        return { id: args.name, state };
      },
      call(args) {
        return args.inputs;
      },
    },
    'monitoring',
    'prod',
    false
  );
  evictStackModules();
  await import('./index');
  await pulumi.runtime.waitForRPCs();
});

const monitors = () =>
  resources.filter((r) => r.type === 'datadog:index/monitor:Monitor');
const dashboards = () =>
  resources.filter((r) => r.type === 'datadog:index/dashboard:Dashboard');
const synthetics = () =>
  resources.filter(
    (r) => r.type === 'datadog:index/syntheticsTest:SyntheticsTest'
  );

// Notification handles and email addresses; attribute names like `@error` in
// message text are not handles.
const handles = (message: string): string[] =>
  message.match(
    /@(?:webhook|slack|pagerduty|opsgenie|teams)-[\w-]+|[\w.+-]+@[\w-]+\.[\w.]+/g
  ) ?? [];

// Dev and staging monitors stay in Datadog but notify no one.
const nonProd = (r: pulumi.runtime.MockResourceArgs) =>
  /\[(DEV|STAGING)\]/.test(r.inputs.name);

test('dev and staging monitors notify no one', () => {
  const quiet = monitors().filter(nonProd);
  expect(quiet.length).toBeGreaterThan(5);
  for (const resource of quiet) {
    expect({
      name: resource.name,
      handles: handles(resource.inputs.message),
    }).toEqual({ name: resource.name, handles: [] });
  }
});

test('every prod monitor and synthetic test notifies only GoAlert', () => {
  const routed = [...monitors(), ...synthetics()].filter(
    (r) => r.name !== 'goalert-health' && !nonProd(r)
  );
  expect(routed.length).toBeGreaterThan(80);
  for (const resource of routed) {
    const found = handles(resource.inputs.message);
    expect({ name: resource.name, handles: found }).toEqual({
      name: resource.name,
      handles: expect.arrayContaining([
        '@webhook-goalert-notify',
        '@webhook-goalert-notify-close',
      ]),
    });
    for (const handle of found) {
      expect([
        '@webhook-goalert',
        '@webhook-goalert-close',
        '@webhook-goalert-notify',
        '@webhook-goalert-notify-close',
      ]).toContain(handle);
    }
  }
});

test('only the GoAlert health check posts to the channel directly', () => {
  const health = synthetics().find((r) => r.name === 'goalert-health');
  expect(handles(health?.inputs.message)).toEqual([
    '@webhook-macro-alert-hook',
  ]);
  expect(health?.inputs.requestDefinition.url).toBe(
    'https://oncall.macro-internal.com/health'
  );
});

test('every monitor renotifies while it stays in alert', () => {
  for (const resource of monitors()) {
    expect({
      name: resource.name,
      renotify: resource.inputs.renotifyInterval,
    }).toEqual({
      name: resource.name,
      renotify: 60,
    });
  }
  for (const resource of synthetics()) {
    expect(resource.inputs.optionsList.monitorOptions.renotifyInterval).toBe(
      60
    );
  }
});

test('a paging monitor pages on critical and notifies otherwise', () => {
  const blocked = monitors().find(
    (r) => r.name === 'macrodb-blocked-connections'
  );
  expect(blocked?.inputs.message).toEndWith(
    '{{#is_alert}}Paging on-call. @webhook-goalert{{/is_alert}}{{#is_warning}}@webhook-goalert-notify{{/is_warning}}{{#is_no_data}}@webhook-goalert-notify{{/is_no_data}}{{#is_recovery}}@webhook-goalert-close @webhook-goalert-notify-close{{/is_recovery}}'
  );
  expect(blocked?.inputs.priority).toBe('2');
});

test('a non-paging monitor notifies on every state', () => {
  // Grafana pages for this one, so Datadog only notifies.
  const freeable = monitors().find(
    (r) => r.name === 'macrodb-primary-freeable-memory'
  );
  expect(freeable?.inputs.message).toEndWith(
    '{{#is_alert}}@webhook-goalert-notify{{/is_alert}}{{#is_warning}}@webhook-goalert-notify{{/is_warning}}{{#is_no_data}}@webhook-goalert-notify{{/is_no_data}}{{#is_recovery}}@webhook-goalert-notify-close{{/is_recovery}}'
  );
  expect(freeable?.inputs.priority).toBe('3');
});

test('anomaly rules recover at zero and carry their alert window', () => {
  const anomaly = monitors().find((r) => r.name === 'apm-server-error-anomaly');
  expect(anomaly?.inputs.monitorThresholds).toEqual({
    critical: '1',
    criticalRecovery: '0',
  });
  expect(anomaly?.inputs.monitorThresholdWindows).toEqual({
    triggerWindow: 'last_30m',
    recoveryWindow: 'last_15m',
  });
});

test('a prod monitor links to its dashboard', () => {
  const cpu = monitors().find((r) => r.name === 'macrodb-cpu');
  expect(cpu?.inputs.message).toContain(
    'Runbook: https://github.com/macro-inc/macro/blob/main/docs/runbooks/macrodb.md#load\nDashboard: https://us5.datadoghq.com/dashboard/macrodb-alerts/title'
  );
});

test('every prod monitor is graphed on its dashboard with its thresholds', () => {
  const prod = monitors().filter((r) =>
    r.inputs.message.includes('Runbook: https://github.com/macro-inc/macro/')
  );
  expect(prod.map((monitor) => monitor.name).sort()).toEqual([
    'agent-harness-runtime-starvation',
    'agent-harness-task-memory',
    'agent-prompt-cache-breaks',
    'agent-runtime-reattach-dials',
    'agent-runtime-reattach-sessions',
    'agent-tool-failures',
    'ai-editing-provider-account-unavailable',
    'ai-fireworks-spend-nearing-cap',
    'ai-fireworks-spend-reached-cap',
    'ai-provider-account-unavailable',
    'apm-consumer-error-anomaly',
    'apm-internal-error-anomaly',
    'apm-latency-anomaly',
    'apm-server-error-anomaly',
    'computer-fleet-capacity',
    'computer-host-capacity',
    'error-logs-anomaly',
    'event-stream-fan-out-lag',
    'event-stream-feed-evicted-early',
    'firecracker-create-failures',
    'firecracker-create-failures-dev',
    'firecracker-golden-failures',
    'firecracker-golden-failures-dev',
    'firecracker-golden-secret-refused',
    'firecracker-golden-secret-refused-dev',
    'firecracker-hibernate-failures',
    'firecracker-hibernate-failures-dev',
    'firecracker-host-memory',
    'firecracker-host-memory-dev',
    'firecracker-host-unhealthy',
    'firecracker-host-unhealthy-dev',
    'firecracker-reconcile-drift',
    'firecracker-reconcile-drift-dev',
    'firecracker-restore-latency',
    'firecracker-restore-latency-dev',
    'firecracker-storage-pool',
    'firecracker-storage-pool-dev',
    'firecracker-storage-pool-full',
    'firecracker-storage-pool-full-dev',
    'firecracker-wake-failures',
    'firecracker-wake-failures-dev',
    'imap-credentials-fleet-guard',
    'imap-credentials-unreadable-spike',
    'imap-host-catchup-deferred',
    'imap-host-hint-stalled',
    'imap-mailbox-decode-deferral-aged',
    'imap-mailbox-decode-deferred',
    'imap-sent-copy-unresolved',
    'imap-unknown-sends-aged',
    'internal-rpc-certificate-expiry',
    'kafka-consumer-lag-high',
    'kafka-consumer-not-caught-up',
    'macrodb-blocked-connections',
    'macrodb-cpu',
    'macrodb-free-storage',
    'macrodb-free-storage-forecast',
    'macrodb-io-credits',
    'macrodb-load',
    'macrodb-long-transactions',
    'macrodb-primary-connections',
    'macrodb-primary-cpu-saturated',
    'macrodb-primary-freeable-memory',
    'macrodb-read-latency',
    'macrodb-replica-connections',
    'macrodb-replica-freeable-memory',
    'macrodb-replica-lag',
    'macrodb-swap',
    'outlook-graph-throttling',
    'outlook-mailbox-stalled',
    'outlook-message-parked-too-long',
    'outlook-persistence-errors',
    'outlook-reauthorization-spike',
    'outlook-token-failures',
    'redis-evictions',
    'redis-memory',
    'redis-memory-forecast',
    'routine-suggestions-failures',
    'search-dropped-events',
    'search-email-backlog',
    'search-email-indexer-silent',
    'search-email-near-retention',
    'search-failed-bulk-items',
    'search-indexer-silent',
    'search-live-backlog',
    'search-near-retention',
    'search-offset-reset',
    'search-probe-failing',
    'search-probe-late',
    'search-probe-prefix-unseen',
    'search-probe-unseen',
    'search-refused-stale',
    'sqs-dlq-inflow',
    'sqs-email-backfill-age',
    'sqs-link-maintenance-age',
    'sqs-work-queue-age',
    'storage-pool-wait',
  ]);
  for (const monitor of prod) {
    const linked = monitor.inputs.message.match(
      /Dashboard: https:\/\/us5\.datadoghq\.com\/dashboard\/([\w-]+)\//
    )?.[1];
    const dashboard = dashboards().find((d) => d.name === linked);
    const title = monitor.inputs.name.replace(/^\[(PROD|DEV)\] /, '');
    const graph = dashboard?.inputs.widgets
      .flatMap(
        (group: { groupDefinition: { widgets: unknown[] } }) =>
          group.groupDefinition.widgets
      )
      .find(
        (widget: { timeseriesDefinition?: { title: string } }) =>
          widget.timeseriesDefinition?.title === title
      );
    const { critical, warning } = monitor.inputs.monitorThresholds;
    const anomaly = monitor.inputs.query.includes('anomalies(');
    expect({
      name: monitor.name,
      markers: graph?.timeseriesDefinition.markers.map(
        (marker: { value: string }) => marker.value
      ),
    }).toEqual({
      name: monitor.name,
      markers: anomaly
        ? []
        : [`y = ${critical}`, ...(warning ? [`y = ${warning}`] : [])],
    });
  }
});

test('routine suggestion failures notify over an hour, above a floor', () => {
  const failures = monitors().find(
    (r) => r.name === 'routine-suggestions-failures'
  );
  expect(failures?.inputs.query).toBe(
    'sum(last_1h):sum:macro.routine_suggestions.generation{env:prod,outcome:failed}.as_count() / (sum:macro.routine_suggestions.generation{env:prod,!outcome:cancelled}.as_count() + 20) > 0.1'
  );
  expect(failures?.inputs.priority).toBe('3');
  expect(failures?.inputs.message).not.toContain('@webhook-goalert ');
});

test('instance I/O credits alert per instance, well before they run out', () => {
  const credits = monitors().find((r) => r.name === 'macrodb-io-credits');
  expect(credits?.inputs.query).toBe(
    'avg(last_15m):min:aws.rds.ebsiobalance{dbinstanceidentifier:macro-db-prod*} by {dbinstanceidentifier} < 40'
  );
  expect(credits?.inputs.monitorThresholds).toEqual({
    critical: '40',
    warning: '70',
  });
  expect(credits?.inputs.message).toContain('{{dbinstanceidentifier.name}}');
  expect(credits?.inputs.message).toContain('macrodb.md#io-credits');
});

test('Kafka lag alerts per prod consumer group and topic, without paging', () => {
  const lag =
    'max:aws.kafka.sum_offset_lag{cluster_name:prod-macro-event-kafka-cluster,!topic:_amazon_msk_canary} by {consumer_group,topic}';
  const high = monitors().find((r) => r.name === 'kafka-consumer-lag-high');
  expect(high?.inputs.query).toBe(`avg(last_15m):${lag} > 5000000`);
  expect(high?.inputs.monitorThresholds).toEqual({
    critical: '5000000',
    warning: '2000000',
  });
  const behind = monitors().find(
    (r) => r.name === 'kafka-consumer-not-caught-up'
  );
  expect(behind?.inputs.query).toBe(
    `min(last_1d):${lag}.rollup(min, 300) > 100`
  );
  expect(behind?.inputs.requireFullWindow).toBe(true);
  expect(high?.inputs.requireFullWindow).toBe(false);
  for (const monitor of [high, behind]) {
    expect(monitor?.inputs.name).toStartWith('[PROD] Kafka consumer ');
    expect(monitor?.inputs.priority).toBe('3');
    expect(monitor?.inputs.message).toContain('{{consumer_group.name}}');
    expect(monitor?.inputs.message).toContain('{{topic.name}}');
    expect(monitor?.inputs.message).toContain(
      'Runbook: https://github.com/macro-inc/macro/blob/main/docs/runbooks/queues.md#kafka-consumer-lag\nDashboard: https://us5.datadoghq.com/dashboard/queue-alerts/title'
    );
    expect(monitor?.inputs.message).not.toContain('Paging on-call');
  }
});

test('pool waits alert names the environment and the pool', () => {
  const wait = monitors().find((r) => r.name === 'storage-pool-wait');
  expect(wait?.inputs.name).toStartWith('[PROD] ');
  expect(wait?.inputs.query).toBe(
    'avg(last_10m):default_zero(max:db.client.connection.wait_time{env:prod,service:cloud-storage-service} by {db.client.connection.pool.name}) > 5'
  );
  expect(wait?.inputs.onMissingData).toBe('default');
  expect(wait?.inputs.message).toContain(
    '{{[db.client.connection.pool.name].name}}'
  );
  expect(wait?.inputs.message).toContain('macrodb.md#pool-waits');
  expect(wait?.inputs.message).toContain(
    'Dashboard: https://us5.datadoghq.com/dashboard/storage-pool-saturation/title'
  );
});

test('pool graphs never sum or take percentiles across tasks', () => {
  const dashboard = dashboards().find(
    (d) => d.name === 'storage-pool-saturation'
  );
  const queries: string[] = dashboard?.inputs.widgets
    .flatMap(
      (group: { groupDefinition: { widgets: unknown[] } }) =>
        group.groupDefinition.widgets
    )
    .flatMap(
      (widget: { timeseriesDefinition?: { requests: { q?: string }[] } }) =>
        widget.timeseriesDefinition?.requests.map((request) => request.q) ?? []
    )
    .filter((q: string | undefined) => q?.includes('db.client.connection'));
  expect(queries.length).toBeGreaterThan(4);
  for (const q of queries) {
    expect(q).not.toMatch(/(sum|avg|p\d+):db\.client\.connection/);
  }
  expect(queries.join()).toContain(
    'max:db.client.connection.used{env:$env.value,service:cloud-storage-service} by {db.client.connection.pool.name,availability-zone}, max:db.client.connection.max{'
  );
});

test('Firecracker readiness detects lost telemetry without paging idle operations', () => {
  const hosts = monitors().filter((r) =>
    ['firecracker-host-unhealthy', 'firecracker-host-unhealthy-dev'].includes(
      r.name
    )
  );
  expect(hosts.length).toBe(2);
  for (const host of hosts) {
    expect(host.inputs.notifyNoData).toBe(true);
    expect(host.inputs.noDataTimeframe).toBe(5);
    expect(host.inputs.query).toContain('by {host}.fill(null) < 1');
  }
  for (const resource of monitors().filter(
    (r) => r.name.startsWith('firecracker-') && !hosts.includes(r)
  )) {
    expect(resource.inputs.notifyNoData).not.toBe(true);
  }
});

test('a heartbeat uses one missing-data mode', () => {
  const heartbeats = monitors().filter((r) => r.inputs.notifyNoData === true);
  expect(heartbeats.map((r) => r.name).sort()).toEqual([
    'firecracker-host-unhealthy',
    'firecracker-host-unhealthy-dev',
    'search-email-indexer-silent',
    'search-indexer-silent',
  ]);
  for (const resource of heartbeats) {
    expect({
      name: resource.name,
      onMissingData: resource.inputs.onMissingData,
    }).toEqual({ name: resource.name, onMissingData: undefined });
  }
  for (const name of ['search-indexer-silent', 'search-email-indexer-silent']) {
    const silent = heartbeats.find((r) => r.name === name);
    expect(silent?.inputs.noDataTimeframe).toBe(10);
  }
});

test('Firecracker restore percentiles use an enabled distribution of successful snapshot launches', () => {
  const duration = resources.find(
    (r) => r.name === 'firecracker-restore-duration'
  );
  expect(duration?.inputs.compute).toEqual({
    aggregationType: 'distribution',
    path: '@duration',
    includePercentiles: true,
  });
  expect(duration?.inputs.filter.query).toContain(
    '@source:(golden OR hibernation) status:ok'
  );
  expect(duration?.inputs.groupBies).toEqual([
    { path: 'env', tagName: 'env' },
    { path: 'host', tagName: 'host' },
    { path: '@source', tagName: 'source' },
  ]);
});

test('Firecracker memory follows admission policy and unresolved drift persists before alerting', () => {
  const memory = monitors().find((r) => r.name === 'firecracker-host-memory');
  expect(memory?.inputs.query).toContain(
    'computer.host.memory.used_ratio{env:prod}'
  );
  expect(memory?.inputs.query).toContain(
    '/ min:computer.host.memory.high_watermark_ratio{env:prod}'
  );
  const drift = monitors().find(
    (r) => r.name === 'firecracker-reconcile-drift'
  );
  expect(drift?.inputs.query).toBe(
    'min(last_5m):max:firecracker_host.reconcile.drift{env:prod,service:firecracker-host} by {host} > 0'
  );
});

test('Firecracker alerts repeat on dev, which notifies no one and never pages', () => {
  const prod = monitors().filter(
    (r) => r.name.startsWith('firecracker-') && !r.name.endsWith('-dev')
  );
  expect(prod.length).toBe(11);
  for (const monitor of prod) {
    const dev = monitors().find((r) => r.name === `${monitor.name}-dev`);
    expect({
      name: dev?.name,
      title: dev?.inputs.name,
      query: dev?.inputs.query,
      tags: dev?.inputs.tags,
      priority: dev?.inputs.priority,
      handles: handles(dev?.inputs.message ?? ''),
    }).toEqual({
      name: `${monitor.name}-dev`,
      title: monitor.inputs.name.replace('[PROD] ', '[DEV] '),
      query: monitor.inputs.query.replaceAll('env:prod', 'env:dev'),
      tags: ['env:dev', 'service:firecracker-host'],
      priority: '3',
      handles: [],
    });
  }
  const dashboard = dashboards().find(
    (r) => r.name === 'firecracker-computers-dev'
  );
  expect(dashboard?.inputs.title).toBe('Firecracker computer alerts (dev)');
});

test('Firecracker storage pool usage is a per-host percentage of used plus available', () => {
  const storage = monitors().find((r) => r.name === 'firecracker-storage-pool');
  const tags = '{env:prod,service:firecracker-host} by {host}';
  expect(storage?.inputs.query).toBe(
    `avg(last_15m):100 * max:firecracker_host.storage.used${tags} / (max:firecracker_host.storage.used${tags} + max:firecracker_host.storage.available${tags}) > 85`
  );
  expect(storage?.inputs.monitorThresholds).toEqual({
    critical: '85',
    warning: '70',
  });
  expect(storage?.inputs.priority).toBe('3');
  const full = monitors().find(
    (r) => r.name === 'firecracker-storage-pool-full'
  );
  expect(full?.inputs.query).toBe(
    `avg(last_15m):100 * max:firecracker_host.storage.used${tags} / (max:firecracker_host.storage.used${tags} + max:firecracker_host.storage.available${tags}) > 95`
  );
  expect(full?.inputs.monitorThresholds).toEqual({ critical: '95' });
  expect(full?.inputs.priority).toBe('2');
});

test('the probe judges rotation rounds per type, the crowded prefix apart and failures per operation', () => {
  const query = (name: string) =>
    monitors().find((r) => r.name === name)?.inputs.query as string;

  for (const name of ['search-probe-late', 'search-probe-unseen']) {
    expect(query(name)).toContain('!operation:crowded_prefix');
    expect(query(name)).toContain('by {entity_type}.as_count()');
  }
  expect(query('search-probe-prefix-unseen')).toBe(
    'sum(last_30m):sum:search.freshness.probe_rounds{env:prod,service:search-freshness-probe,operation:crowded_prefix,outcome:unseen} by {entity_type}.as_count() >= 2'
  );
  expect(query('search-probe-failing')).toContain(
    'by {entity_type,operation}.as_count()'
  );
});

test('failed bulk items alert only when they last, on complete buckets', () => {
  const failed = monitors().find((r) => r.name === 'search-failed-bulk-items');
  expect(failed?.inputs.query).toBe(
    'min(last_30m):default_zero(sum:search.index.failed_bulk_items{env:prod,service:search-processing-service} by {entity_type,failure}.as_rate().rollup(avg, 300)) * 300 > 0'
  );
  // An unfinished 5-minute bucket reads as none; the delay keeps the alert
  // from recovering every 5 minutes.
  expect(failed?.inputs.evaluationDelay).toBe(420);
});

test('OpenBao watches leader churn, quorum loss, snapshot age and signing, paging only prod quorum and signing', () => {
  const openbao = monitors().filter((r) => r.name.startsWith('openbao-'));
  expect(openbao.map((r) => r.name).sort()).toEqual([
    'openbao-jwt-sign-errors-dev',
    'openbao-jwt-sign-errors-prod',
    'openbao-leader-churn-dev',
    'openbao-leader-churn-prod',
    'openbao-quorum-lost-dev',
    'openbao-quorum-lost-prod',
    'openbao-snapshot-missing-dev',
    'openbao-snapshot-missing-prod',
  ]);
  const query = (name: string) =>
    openbao.find((r) => r.name === name)?.inputs.query;
  expect(query('openbao-snapshot-missing-prod')).toBe(
    'logs("service:openbao-prod \\"openbao raft snapshot saved\\"").index("*").rollup("count").last("2h") < 1'
  );
  expect(query('openbao-leader-churn-prod')).toBe(
    'logs("service:openbao-prod \\"acquired lock, enabling active operation\\"").index("*").rollup("count").last("1h") > 2'
  );
  expect(query('openbao-quorum-lost-prod')).toBe(
    'logs("service:openbao-prod (\\"failed to contact quorum of nodes, stepping down\\" OR \\"pre-vote campaign failed\\")").index("*").rollup("count").last("5m") > 0'
  );
  for (const name of [
    'openbao-jwt-sign-errors-prod',
    'openbao-quorum-lost-prod',
  ]) {
    const monitor = openbao.find((r) => r.name === name);
    expect(monitor?.inputs.message).toContain('@webhook-goalert{{/is_alert}}');
  }
  for (const dev of openbao.filter((r) => r.name.endsWith('-dev'))) {
    expect(handles(dev.inputs.message)).toEqual([]);
  }
});

test('prompt cache break monitor stays muted via downtime until prefix fixes deploy', () => {
  const downtime = resources.find(
    (r) =>
      r.type === 'datadog:index/downtimeSchedule:DowntimeSchedule' &&
      r.name === 'agent-prompt-cache-breaks-downtime'
  );
  expect(downtime?.inputs.scope).toBe('*');
  expect(downtime?.inputs.oneTimeSchedule).toEqual({});
});

test('ALB non-200 responses excludes the scaled-to-zero legacy GraphQL ALB and resolves on missing data', () => {
  const alb = monitors().find((r) => r.name === 'alb-non-200-responses');
  expect(alb?.inputs.query).toBe(
    'sum(last_1h):(sum:aws.applicationelb.httpcode_elb_5xx{(level:prod OR environment:prod*) AND NOT loadbalancer:app/macro-gql-service-lb-prod/56da482c282f5e77} by {loadbalancer}.as_count() / sum:aws.applicationelb.request_count{(level:prod OR environment:prod*) AND NOT loadbalancer:app/macro-gql-service-lb-prod/56da482c282f5e77} by {loadbalancer}.as_count()) * 100 > 90'
  );
  expect(alb?.inputs.onMissingData).toBe('resolve');
});

test('RDS IOPS alerts at the provisioned 12,000 IOPS, not on normal load', () => {
  const iops = monitors().find((r) => r.name === 'rds-high-iops');
  expect(iops?.inputs.query).toEndWith('.as_rate() > 12000');
  expect(iops?.inputs.monitorThresholds).toEqual({
    critical: '12000',
    warning: '11000',
  });
});

test('Outlook stalled monitor guards clamp_max against missing wait points and notifies once per incident', () => {
  const stalled = monitors().find((r) => r.name === 'outlook-mailbox-stalled');
  expect(stalled?.inputs.query).toBe(
    'min(last_10m):clamp_max(default_zero(min:macro.outlook.mailbox.oldest_waiting_seconds{env:prod,sync_active:true,needs_reauth:false} by {link_id}.rollup(min, 60)) / 300, 1) - clamp_max(max:macro.outlook.mailbox.imported_5m{env:prod,sync_active:true,needs_reauth:false} by {link_id}.rollup(max, 60), 1) >= 1'
  );
  expect(stalled?.inputs.notifyBies).toEqual(['*']);
  expect(stalled?.inputs.evaluationDelay).toBe(120);
  expect(stalled?.inputs.message).not.toContain('{{link_id.name}}');
  expect(stalled?.inputs.message).not.toContain('{{value}}');
});

test('per-mailbox Outlook monitors never fan out one GoAlert alert per link_id', () => {
  const parked = monitors().find(
    (r) => r.name === 'outlook-message-parked-too-long'
  );
  expect(parked?.inputs.notifyBies).toEqual(['*']);
  expect(parked?.inputs.message).not.toContain('{{link_id.name}}');
  expect(parked?.inputs.message).not.toContain('{{value}}');

  // Monitors that do not opt into notifyBies keep Datadog's default unset.
  const throttling = monitors().find(
    (r) => r.name === 'outlook-graph-throttling'
  );
  expect(throttling?.inputs.notifyBies).toBeUndefined();

  const linkIdGroupPattern =
    /by\s*\{[^}]*\blink_id\b[^}]*\}|\.by\([^)]*link_id[^)]*\)/;
  const matched: string[] = [];
  for (const monitor of monitors()) {
    const query = String(monitor.inputs.query ?? '');
    if (!linkIdGroupPattern.test(query)) continue;
    matched.push(monitor.name);
    const collapsesOnlyInsideCountNotNull = !linkIdGroupPattern.test(
      query.replace(/count_not_null\([^)]*\)/g, '')
    );
    expect({
      name: monitor.name,
      bounded:
        collapsesOnlyInsideCountNotNull ||
        JSON.stringify(monitor.inputs.notifyBies) === JSON.stringify(['*']),
    }).toEqual({ name: monitor.name, bounded: true });
  }
  expect(matched.sort()).toEqual([
    'outlook-mailbox-stalled',
    'outlook-message-parked-too-long',
    'outlook-reauthorization-spike',
  ]);
});
