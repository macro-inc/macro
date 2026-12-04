// Mailbox work that waits on a person or a newer binary. Counts claim spans and
// their recorded backlog ages, never distinct mailboxes; env is the only
// dimension. Code only: these resources require a separately authorized deployment.
import * as datadog from '@pulumi/datadog';
import { graphGroup, prodMonitor, thresholdGraph } from '../prod-monitor';

const DAY_SECONDS = 86_400;

const counters = [
  {
    metric: 'macro.email.mailbox.decode_deferred',
    filter:
      'service:email-service ((resource_name:email.mailbox.claim @mailbox.decode_deferred:true) OR (resource_name:email.projection.claim @projection.outcome:decode_deferred))',
  },
] as const;

const ages = [
  {
    metric: 'macro.email.mailbox.decode_oldest_seconds',
    filter: 'service:email-service resource_name:email.mailbox.claim @mailbox.decode_deferred:true',
    path: '@mailbox.decode_oldest_seconds',
  },
  {
    metric: 'macro.email.projection.decode_oldest_seconds',
    filter: 'service:email-service resource_name:email.projection.claim @projection.outcome:decode_deferred',
    path: '@projection.decode_oldest_seconds',
  },
] as const;

for (const counter of counters) {
  new datadog.SpansMetric(counter.metric, {
    name: counter.metric,
    compute: { aggregationType: 'count' },
    filter: { query: counter.filter },
    groupBies: [{ path: 'env', tagName: 'env' }],
  });
}

for (const age of ages) {
  new datadog.SpansMetric(age.metric, {
    name: age.metric,
    compute: { aggregationType: 'distribution', path: age.path, includePercentiles: false },
    filter: { query: age.filter },
    groupBies: [{ path: 'env', tagName: 'env' }],
  });
}

const oldestDecodeDeferral = ages
  .map((age) => `max:${age.metric}{env:prod}`)
  .join(', ');

const monitors = [
  {
    name: 'imap-mailbox-decode-deferred',
    title: 'Mailbox work this binary cannot decode',
    query: `sum(last_30m):sum:${counters[0].metric}{env:prod}.as_count() >= 1`,
    critical: '1',
    description:
      'A claim found command, draft or projection work it could not decode and deferred it unchanged. Expected briefly while a rollout or rollback runs two binaries; outside one, find the writer of the payload. Never delete or quarantine the rows: a binary that can read them drains them.',
  },
  {
    name: 'imap-mailbox-decode-deferral-aged',
    title: 'Mailbox work has waited a day for a binary that can decode it',
    query: `max(last_1h):max(${oldestDecodeDeferral}) >= ${DAY_SECONDS}`,
    critical: String(DAY_SECONDS),
    description:
      'The oldest decode deferral is a day old, so no running binary can read that work. Deploy a binary that can, or restore the one that wrote it. The rows keep their payload; see email_mailbox_work_decode_deferrals.',
  },
];

const dashboard = new datadog.Dashboard('imap-mailbox-backlog', {
  title: 'Mailbox work waiting on a reader or a person',
  description:
    'Decode deferrals across mailbox commands, drafts and projections. Counts are claim attempts, not distinct mailboxes.',
  layoutType: 'ordered',
  widgets: [
    graphGroup('Decode deferrals', [
      thresholdGraph({
        title: 'Deferred claims',
        query: `sum:${counters[0].metric}{env:prod}.as_count()`,
        critical: '1',
      }),
      thresholdGraph({
        title: 'Oldest deferral (seconds)',
        query: `max(${oldestDecodeDeferral})`,
        critical: String(DAY_SECONDS),
      }),
    ]),
  ],
});

for (const monitor of monitors) {
  prodMonitor(monitor.name, {
    title: monitor.title,
    service: 'email-service',
    query: monitor.query,
    monitorThresholds: { critical: monitor.critical },
    pages: false,
    description: monitor.description,
    dashboard: dashboard.url,
    runbook: 'docs/architecture/email-backend.md#imap-integration',
  });
}
