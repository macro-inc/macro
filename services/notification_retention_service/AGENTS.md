# notification_retention_handler

Role model for `pattern-lambda`; keep it exemplary, change the skill when you change the shape.

Scheduled notification cleanup as a Lambda. The notification domain enforces
30-day retention and bounded transactions; this binary only composes it.
Infra: `infra/stacks/notification-service/retention.ts`.

## Gotchas

- `{}` is read-only; `{"dry_run":false}` permanently deletes hosted data.
- Dev and prod stack configs enable hourly deletion; deployment still needs
  explicit approval and the runbook's rollout checks.
- Telemetry failure preserves the operation result and must not retry an
  already-committed deletion. Flush time comes from reserved handler headroom.
- Close handler spans before flushing; never shut down warm providers.
- Unit tests can't prove the deployed extension exported traces: verify an
  explicitly approved dry run in Datadog before production cleanup.

## Checks

- `cargo test -p notification_core -p notification_inbound -p notification_outbound -p macro_entrypoint` for policy and flush.

Runbook: `docs/runbooks/notification-retention.md`.
