---
pr: 1470
title: "fix(monitoring): prevent Outlook monitor NaN false alerts and fanout"
date: 2026-12-14
area: "monitoring"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/monitoring/monitors/outlook-sync.ts"
  - "infra/stacks/monitoring/prod-monitor.ts"
  - "infra/stacks/monitoring/routing.test.ts"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/MAPPING.md"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/outlook-sync.nix"
severity: internal
source: written
---

# fix(monitoring): prevent Outlook monitor NaN false alerts and fanout

[#1470](https://github.com/macro-inc/macro-internal/pull/1470).

## Symptom

Immediately after deploying `[PROD] Outlook mailbox sync stalled` to Datadog, 235 groups fired across healthy idle mailboxes reporting `0` (223 on the first evaluation), flooding GoAlert's `Notify` service past its 200-unacknowledged-alert cap (`400 too many unacknowledged alerts for this service`) and risking dropped alerts for other services.

## Root cause

Two bugs compounded in `infra/stacks/monitoring/monitors/outlook-sync.ts`:

1. `QUERIES.stalled` subtracted `clamp_max(max:...imported_5m, 1)` from `clamp_max(min:...oldest_waiting_seconds / 300, 1)`. Because `imported_5m` already had series points (`0.0`) before `oldest_waiting_seconds` started reporting, Datadog aligned the subtraction across timestamps where `oldest_waiting_seconds` was missing (`NaN`), and Datadog's `clamp_max(NaN, 1)` evaluates to `1.0`, turning healthy idle mailboxes into `1.0 - 0.0 = 1.0` across `min(last_10m)`.
2. Both `outlook-mailbox-stalled` and `outlook-message-parked-too-long` grouped `by {link_id}` (379 active mailboxes) without `notifyBies: ['*']`, so a burst across mailboxes opened one GoAlert alert per mailbox instead of one for the monitor. The Grafana shadow copies in `outlook-sync.nix` likewise returned one series per `link_id`.

## Fix

- Wrapped `oldest_waiting_seconds` in `default_zero(...)` inside `clamp_max(...)` (keeping `imported_5m` unguarded so missing import readings conservatively suppress alerts) and added `evaluationDelay: 120` so `default_zero` does not zero out an incomplete trailing 60s rollup bucket.
- Added optional `notifyBies` to `prodMonitor` and set `notifyBies: ['*']` on both `outlook-mailbox-stalled` and `outlook-message-parked-too-long`, removing per-group `{{link_id.name}}` and `{{value}}` placeholders from their messages.
- Wrapped both Grafana shadow queries in `outlook-sync.nix` with outer `max(...)` (and `delay = 120` on `outlook-mailbox-stalled`) and re-rendered `MAPPING.md` and the Grafana k8s manifests.

## How it was found

Live read-only inspection of Datadog monitor `24541199` group states and `/api/v1/query` timeseries, GoAlert open/closed alert counts, and the `outlook-sync.ts` monitor definition.

## Prevention

Added regression tests in `infra/stacks/monitoring/routing.test.ts` verifying `default_zero` inside `clamp_max`, `evaluationDelay: 120`, `notifyBies: ['*']`, absence of `{{link_id.name}}` and `{{value}}`, and that no monitor grouped by `link_id` can fan out per-mailbox alerts.

## Prior art

- [#1342](https://github.com/macro-inc/macro-internal/pull/1342) `postmortems/2026/2026-12-12-pr1342-notify-harness-presence-disagreement-once-not-per-harness.md`: Per-entity Datadog monitors whose failure can hit many entities at once must set `notifyBies: ['*']` and collapse in Grafana shadow rules so they notify once instead of flooding per entity.
- [#1341](https://github.com/macro-inc/macro-internal/pull/1341) `postmortems/2026/2026-12-12-pr1341-one-graphql-resolver-error-alert-per-incident.md`: Collapsing per-entity grouping to one alert per incident in both Datadog and Grafana stopped shared failures from flooding alerts.
- [#10791](https://github.com/macro-inc/macro/pull/10791) `postmortems/2026/2026-11-14-pr10791-alert-on-the-longest-pool-wait-graph-pools-per.md`: Wrap sparse Datadog metrics in `default_zero(...)` and avoid extra `by {...}` tags that multiply alerts for one incident.
- [#11818](https://github.com/macro-inc/macro/pull/11818) `postmortems/2026/2026-11-22-pr11818-stop-prod-alert-rules-firing-on-an-empty-window.md`: Guard alert expressions against missing/`NaN` inputs instead of assuming absent points stay below threshold.
- [#1227](https://github.com/macro-inc/macro-internal/pull/1227) `postmortems/2026/2026-12-12-pr1227-skip-idle-pods-in-the-remote-write-share-alerts.md`: Expressions producing `NaN` on idle/missing series can evaluate as firing unless explicitly guarded.
