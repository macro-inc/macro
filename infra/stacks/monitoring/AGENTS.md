# monitoring

## What it is

Org-global Datadog monitors, synthetics and rollout dashboards as code. The
stack is deployed by hand and has only a prod stack, even for monitors
covering both environments. Many resources are adopted from Datadog
(`import.json`), not created.

## Start here

- `README.md`: routing, adoption, deployment and per-area coverage; read
  "Read this before deploying" first.
- `monitors/*.ts`: one file per area; prod threshold and anomaly monitors use
  `prodMonitor()` (`prod-monitor.ts`) and graph on that file's dashboard.
- `notify.ts`, `goalert.ts`: routing to GoAlert.
- `dashboards/web-performance.ts`: web performance dashboard, retention filter
  and span-based metrics.
- `routing.test.ts`: routing rules and the list of every prod monitor.

## Recipes

- Add a monitor: follow README's "Adding a monitor", add it to
  `routing.test.ts`, and give it a Grafana copy when README says so.

## Checks

From `infra/`:

- `bun run check` (tsc and bun tests, including `bun test stacks/monitoring`)
- Biome on changed files.
- An authenticated `pulumi preview` changes adopted monitors only in `message`
  and `renotifyInterval`, apart from the exceptions README lists.

## Gotchas

- Never deploy without explicit approval. Adopt imported resources first or
  alerts duplicate. Deploying needs the `goalertIntegrationKey` and
  `goalertNotifyIntegrationKey` stack secrets and a reachable GoAlert.
- End every monitor message with `notify({ pages })`, which routes only to
  GoAlert, and pass `dependsOn: goalertWebhooks`. Never name a channel
  webhook, Slack handle or email; only `goalert-health` posts to a webhook
  directly. `routing.test.ts` enforces it.
- A monitor file's header is the contract with the code that emits its logs,
  spans or metrics (for example `crates/hosted_runtimes`,
  `services/whatsapp_session_service`, `crates/stripe_inbox`). Renaming a
  field, metric or tag, or rewording a log there turns the monitor into
  missing data; change both together.
- A prod monitor's dashboard graph repeats its query and thresholds by hand;
  change both.
- CloudWatch monitors in `macrodb.ts`, `redis.ts` and `queues.ts` have
  hand-written Grafana copies in
  `infra/stacks/observability/nixos/grafana-provisioning/prod-alerts.nix`;
  shadow ports are listed in
  `infra/stacks/observability/nixos/grafana-provisioning/datadog/MAPPING.md`.
  Change thresholds in both; Grafana-paged ones use `pages: false`.
- Span-based metric names and computes cannot change after creation: add a
  new metric. Custom spans produce no trace metrics, and span queries see
  only indexed spans.
- Kafka lag monitors read MSK offset lag, never
  `aws.kafka.estimated_max_time_lag`, which is not event age.
- `search-freshness.ts` repeats topic retention from
  `infra/stacks/kafka-cluster/topics.ts`; read `search.index.oldest_pending_ms`
  with `max`. Apply monitors that alert on missing data only after their
  emitter is deployed.
- The long-running transaction monitor takes the 5-minute minimum of
  `postgresql.activity.xact_start_age`, or notification-service's `LISTEN`
  connection fires it ([locks](../../../docs/runbooks/macrodb.md#locks)).
- Notification consumers are measured by per-instance logs, not committed
  offset lag. Remove the missing-telemetry downtime once DSS health
  instrumentation ships.
- `MONTHLY_CAPS` in `ai-providers.ts` must match each provider's console.
- Pulumi mock tests share bun's module cache: call `evictStackModules()` before
  importing the stack in a new test file.

## Related

- [Notification retention](../../../docs/runbooks/notification-retention.md),
  [search freshness](../../../docs/runbooks/search-freshness.md)
- Rules: `.agents/rules/infra/pulumi.md`, `.agents/rules/observability.md`
