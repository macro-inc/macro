# notification-service stack

ECS notification delivery, queues and mobile platforms, plus the separately
scheduled notification-retention Lambda. Runtime business policy lives in
Rust.

## Gotchas

- Dev and prod configs enable hourly 30-day retention in deletion mode, so
  deploying either stack activates cleanup; deployment still needs explicit
  approval and the checks in `docs/runbooks/notification-retention.md`.
- Keep the disabled/dry-run defaults for missing config and empty manual
  events.
- The retention function needs its pinned x86_64 Datadog extension to receive
  gRPC OTLP; the ECS sidecar default alone does not work in Lambda. Pass the
  existing Datadog key ARN, not its value, and scope the role to that key.
- Where `grafanaTelemetryEnabled`, the function also runs the pinned
  OpenTelemetry Collector layer on `127.0.0.1:14317` for Grafana's copy of
  its spans. Its config is the `GRAFANA_COLLECTOR_CONFIG` env var, with a
  reference to the ingest token's ARN, never the token. The collector failing
  to start fails the function's init.
- Prod's SES configuration set (`NotificationEmailEvents`) must be deployed
  before `SES_CONFIGURATION_SET` is put in Doppler; SES rejects sends that name
  a missing set. The name is a stack output, not written to Doppler here (the
  stack has no Doppler provider token).
- Extension log shipping is off: the shared Lambda helper already forwards
  CloudWatch logs through Firehose. Monitoring deploys separately from
  `infra/stacks/monitoring`.

## Checks

From `infra/`:

- `bun test stacks/notification-service/retention.test.ts`
- `biome ci --changed --no-errors-on-unmatched --error-on-warnings` inside the
  Nix shell to match CI; the Bun-installed formatter can differ.
