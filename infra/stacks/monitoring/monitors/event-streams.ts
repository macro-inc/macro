// Public event streams (crates/platform/events/event_stream): every cloud-storage-service
// process consumes the public Kafka topics with its own ungrouped consumer and
// fans events out to its open SSE streams. None of these pages.
//
// It reads the OTel instruments in crates/platform/events/event_stream/core/src/metrics.rs. Their
// names are this file's contract; renaming one there empties its widget and
// turns its monitor into missing data.
//
// - `events.stream.fan_out_lag`: ms from a public event's Kafka record
//   timestamp to its fan-out in one process (histogram). It rises when a
//   process's consumer or audience lookups fall behind.
// - `events.stream.feed_evicted_early`: events the resume feed dropped for
//   capacity while younger than its 2-minute retention (counter). Normally
//   zero; above it, resuming clients replay less than 2 minutes.
import * as datadog from '@pulumi/datadog';
import { graphGroup, prodMonitor, thresholdGraph } from '../prod-monitor';

const DSS = 'env:prod,service:cloud-storage-service';
const RUNBOOK = 'docs/runbooks/event-streams.md';
const FAN_OUT_LAG = `max:events.stream.fan_out_lag{${DSS}}`;
const FEED_EVICTED_EARLY = `sum:events.stream.feed_evicted_early{${DSS}}.as_count()`;

const dashboard = new datadog.Dashboard('event-stream-alerts', {
  title: 'Event stream alerts',
  description:
    'Every public event stream monitor against its thresholds. Declared in infra/stacks/monitoring/monitors/event-streams.ts; see docs/runbooks/event-streams.md.',
  layoutType: 'ordered',
  widgets: [
    graphGroup('Lag', [
      thresholdGraph({
        title: 'Event stream fan-out behind',
        query: FAN_OUT_LAG,
        critical: '60000',
        warning: '10000',
      }),
    ]),
    graphGroup('Resume window', [
      thresholdGraph({
        title: 'Event stream feed evicting early',
        query: `${FEED_EVICTED_EARLY}.rollup(sum, 600)`,
        critical: '1',
      }),
    ]),
  ],
});

prodMonitor('event-stream-fan-out-lag', {
  title: 'Event stream fan-out behind',
  service: 'cloud-storage-service',
  query: `avg(last_10m):${FAN_OUT_LAG} > 60000`,
  monitorThresholds: { critical: '60000', warning: '10000' },
  pages: false,
  description:
    'A cloud-storage-service process delivers public events to its streams {{value}} ms after they were published: its consumer or its audience lookups are behind. Live streams (agent triggers, DMs, agent mail) are that late; resuming clients replay only the last 2 minutes.',
  dashboard: dashboard.url,
  runbook: `${RUNBOOK}#fan-out-lag`,
});

prodMonitor('event-stream-feed-evicted-early', {
  title: 'Event stream feed evicting early',
  service: 'cloud-storage-service',
  query: `sum(last_10m):${FEED_EVICTED_EARLY} >= 1`,
  monitorThresholds: { critical: '1' },
  pages: false,
  description:
    'A cloud-storage-service process dropped {{value}} public events from its resume feed in 10 minutes before they were 2 minutes old: the feed is at its 4,096-event capacity, so clients that reconnect there replay less than 2 minutes and may miss agent triggers. Webhooks are unaffected.',
  dashboard: dashboard.url,
  runbook: `${RUNBOOK}#feed-evicting-early`,
});
