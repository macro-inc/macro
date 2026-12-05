// Public event streams (crates/event_stream): the `public-event-log` writer
// appends every public event to the Redis stream `events:v1`, and every
// cloud-storage-service process tails it and fans events out to open SSE
// streams. None of these pages.
//
// It reads the OTel instruments in crates/event_stream/src/metrics.rs. Their
// names are this file's contract; renaming one there empties its widget and
// turns its monitor into missing data.
//
// - `events.log.append_lag`: ms from the Kafka record's timestamp to its log
//   append (histogram). It rises when the writer falls behind.
// - `events.stream.fan_out_lag`: ms from a log append to its fan-out in one
//   process (histogram). It rises when a process's tail or audience lookups
//   fall behind.
// - `events.stream.tail_gaps`: times a process's tail lost its place and reset
//   every stream (counter). Normally zero: the log was trimmed past where the
//   tail stood.
//
// Covered elsewhere, so not repeated here: the writer group's Kafka lag
// (`kafka-consumer-lag-high` and `kafka-consumer-not-caught-up` in queues.ts
// alert on every consumer group, `public-event-log` included) and Redis memory
// and evictions (redis.ts, every prod cache).
import * as datadog from '@pulumi/datadog';
import { graphGroup, prodMonitor, thresholdGraph } from '../prod-monitor';

const DSS = 'env:prod,service:cloud-storage-service';
const RUNBOOK = 'docs/runbooks/event-streams.md';
const APPEND_LAG = `max:events.log.append_lag{${DSS}}`;
const FAN_OUT_LAG = `max:events.stream.fan_out_lag{${DSS}}`;
const TAIL_GAPS = `sum:events.stream.tail_gaps{${DSS}}.as_count()`;

const dashboard = new datadog.Dashboard('event-stream-alerts', {
  title: 'Event stream alerts',
  description:
    'Every public event stream monitor against its thresholds. Declared in infra/stacks/monitoring/monitors/event-streams.ts; see docs/runbooks/event-streams.md.',
  layoutType: 'ordered',
  widgets: [
    graphGroup('Lag', [
      thresholdGraph({
        title: 'Event log writer behind',
        query: APPEND_LAG,
        critical: '120000',
        warning: '30000',
      }),
      thresholdGraph({
        title: 'Event stream fan-out behind',
        query: FAN_OUT_LAG,
        critical: '60000',
        warning: '10000',
      }),
    ]),
    graphGroup('Gaps', [
      thresholdGraph({
        title: 'Event stream tail lost its place',
        query: `${TAIL_GAPS}.rollup(sum, 600)`,
        critical: '1',
      }),
    ]),
  ],
});

prodMonitor('event-log-writer-lag', {
  title: 'Event log writer behind',
  service: 'cloud-storage-service',
  query: `avg(last_10m):${APPEND_LAG} > 120000`,
  monitorThresholds: { critical: '120000', warning: '30000' },
  pages: false,
  description:
    'Public events reach the Redis log {{value}} ms after they were published. Live streams (agent triggers, DMs, agent mail) are that late; resuming clients replay only the last 2 minutes.',
  dashboard: dashboard.url,
  runbook: `${RUNBOOK}#writer-lag`,
});

prodMonitor('event-stream-fan-out-lag', {
  title: 'Event stream fan-out behind',
  service: 'cloud-storage-service',
  query: `avg(last_10m):${FAN_OUT_LAG} > 60000`,
  monitorThresholds: { critical: '60000', warning: '10000' },
  pages: false,
  description:
    'A cloud-storage-service process delivers log entries to its streams {{value}} ms after they were appended: its tail or its audience lookups are behind.',
  dashboard: dashboard.url,
  runbook: `${RUNBOOK}#fan-out-lag`,
});

prodMonitor('event-stream-tail-gaps', {
  title: 'Event stream tail lost its place',
  service: 'cloud-storage-service',
  query: `sum(last_10m):${TAIL_GAPS} >= 1`,
  monitorThresholds: { critical: '1' },
  pages: false,
  description:
    'A process lost its place in the public event log {{value}} times in 10 minutes and reset every open stream: the log was trimmed past its tail (volume above `MAX_LEN` within the hour; the log has no TTL and is never evicted).',
  dashboard: dashboard.url,
  runbook: `${RUNBOOK}#tail-gaps`,
});
