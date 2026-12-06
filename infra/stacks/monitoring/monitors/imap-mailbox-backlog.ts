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
  {
    metric: 'macro.imap.sent_copy.unresolved',
    filter:
      'service:email-service resource_name:imap.sent_effects @imap.sent_copy.state:unresolved',
  },
  {
    metric: 'macro.imap.unknown_sends.aged',
    filter:
      'service:email-service resource_name:email.imap.catch_up @catchup.unknown_sends_aged:>0',
  },
] as const;
const [decodeDeferred, sentCopyUnresolved, unknownSendsAged] = counters;

const ages = [
  {
    metric: 'macro.email.mailbox.decode_oldest_seconds',
    filter:
      'service:email-service resource_name:email.mailbox.claim @mailbox.decode_deferred:true',
    path: '@mailbox.decode_oldest_seconds',
  },
  {
    metric: 'macro.email.projection.decode_oldest_seconds',
    filter:
      'service:email-service resource_name:email.projection.claim @projection.outcome:decode_deferred',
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
    compute: {
      aggregationType: 'distribution',
      path: age.path,
      includePercentiles: false,
    },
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
    query: `sum(last_30m):sum:${decodeDeferred.metric}{env:prod}.as_count() >= 1`,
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
  {
    name: 'imap-sent-copy-unresolved',
    title: 'IMAP Sent copies stay unresolved',
    query: `sum(last_2h):sum:${sentCopyUnresolved.metric}{env:prod}.as_count() >= 12`,
    critical: '12',
    description:
      'Sent-copy rounds keep finding an APPEND whose outcome is unknown: the copy may be missing from the provider Sent folder. Recovery only searches by exact Message-ID and never APPENDs again. Counts are rounds, not mailboxes. Check the account; whether to give up on a copy is a product decision, not an automatic one.',
  },
  {
    name: 'imap-unknown-sends-aged',
    title: 'IMAP sends Unknown for over an hour',
    query: `sum(last_1h):sum:${unknownSendsAged.metric}{env:prod}.as_count() >= 1`,
    critical: '1',
    description:
      'The catch-up job found IMAP sends whose SMTP outcome has stayed Unknown for over an hour. They are never resent automatically; only an exact Sent-folder match settles them. Follow up with the mailbox owner. The span records the count and the oldest age.',
  },
];

const dashboard = new datadog.Dashboard('imap-mailbox-backlog', {
  title: 'Mailbox work waiting on a reader or a person',
  description:
    'Decode deferrals across mailbox commands, drafts and projections, unresolved IMAP Sent copies and aged Unknown IMAP sends. Counts are attempts, not distinct mailboxes.',
  layoutType: 'ordered',
  widgets: [
    graphGroup('Decode deferrals', [
      thresholdGraph({
        title: 'Mailbox work this binary cannot decode',
        query: `sum:${decodeDeferred.metric}{env:prod}.as_count()`,
        critical: '1',
      }),
      thresholdGraph({
        title: 'Mailbox work has waited a day for a binary that can decode it',
        query: `max(${oldestDecodeDeferral})`,
        critical: String(DAY_SECONDS),
      }),
    ]),
    graphGroup('Uncertain sends', [
      thresholdGraph({
        title: 'IMAP Sent copies stay unresolved',
        query: `sum:${sentCopyUnresolved.metric}{env:prod}.as_count()`,
        critical: '12',
      }),
      thresholdGraph({
        title: 'IMAP sends Unknown for over an hour',
        query: `sum:${unknownSendsAged.metric}{env:prod}.as_count()`,
        critical: '1',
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
