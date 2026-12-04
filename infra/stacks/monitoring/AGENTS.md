# monitoring

Org-global Datadog monitors, synthetics and rollout dashboards as code. Deployed by hand,
prod stack only (even for monitors covering both environments); many resources are adopted
from Datadog (`import.json`). `README.md` covers routing, adoption, deployment and
coverage: read "Read this before deploying" first. Runbooks:
[notification retention](../../../docs/runbooks/notification-retention.md),
[search freshness](../../../docs/runbooks/search-freshness.md).

## Recipes

- Add a monitor: follow README's "Adding a monitor" in `monitors/<area>.ts` (prod threshold
  and anomaly monitors use `prodMonitor()` and graph on that file's dashboard), list it in
  `routing.test.ts`, and give it a Grafana copy when README says so.

## Checks

- From `infra/`: `bun run check` (runs `bun test stacks/monitoring`) and Biome on changes.
- An authenticated `pulumi preview` changes adopted monitors only in `message` and
  `renotifyInterval`, apart from README's exceptions.

## Gotchas

- Never deploy without explicit approval. Adopt imported resources first or alerts
  duplicate. Deploys need the `goalertIntegrationKey` and `goalertNotifyIntegrationKey`
  stack secrets and a reachable GoAlert.
- End every message with `notify({ pages })` (GoAlert only) and pass `dependsOn:
  goalertWebhooks`; never name a channel webhook, Slack handle or email (only
  `goalert-health` posts to a webhook). `routing.test.ts` enforces it.
- A monitor file's header is the contract with the code emitting its logs, spans or
  metrics: renaming a field, metric or tag, or rewording a log, turns the monitor into
  missing data. Change both.
- A prod monitor's dashboard graph repeats its query and thresholds by hand; change both.
- CloudWatch monitors in `macrodb.ts`, `redis.ts` and `queues.ts` have hand-written
  Grafana copies (`prod-alerts.nix`; shadow ports in `datadog/MAPPING.md`, both under
  `infra/stacks/observability/nixos/grafana-provisioning/`). Change thresholds in both;
  Grafana-paged ones use `pages: false`.
- Span-based metric names and computes can't change after creation: add a new metric.
  Custom spans produce no trace metrics; span queries see only indexed spans.
- Kafka lag monitors read MSK offset lag, never `aws.kafka.estimated_max_time_lag`.
- `search-freshness.ts` repeats topic retention from `infra/stacks/kafka-cluster/topics.ts`
  and reads `search.index.oldest_pending_ms` with `max`. Apply missing-data monitors only
  after their emitter is deployed.
- The long-running transaction monitor takes the 5-minute minimum of
  `postgresql.activity.xact_start_age`, or notification-service's `LISTEN` connection
  fires it ([locks](../../../docs/runbooks/macrodb.md#locks)). Notification consumers are
  measured by per-instance logs, not committed offset lag.
- `MONTHLY_CAPS` in `ai-providers.ts` must match each provider's console.
- `openbao.ts`'s snapshot-age monitor alerts on silence: apply it for an environment only
  after that vault's first Raft snapshot.
- Pulumi mock tests share bun's module cache: call `evictStackModules()` before importing
  the stack in a new test file.
