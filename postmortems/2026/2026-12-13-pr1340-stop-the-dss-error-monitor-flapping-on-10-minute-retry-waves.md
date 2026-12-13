---
pr: 1340
title: "fix(monitoring): stop the DSS error monitor flapping on 10-minute retry waves"
date: 2026-12-13
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/monitors/logs.ts"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/logs.nix"
severity: internal
source: written
---

# fix(monitoring): stop the DSS error monitor flapping on 10-minute retry waves

[#1340](https://github.com/macro-inc/macro-internal/pull/1340).

## Symptom

The prod "Increased number of errors for DSS" monitor fired and resolved every
10 minutes from 2026-12-08 on, about 640 notifications in 5 days, during one
continuous outage.

## Root cause

OpenBao prod lost its Raft leader (two of three nodes down), so every team-vault
provisioner login returned 500. DSS's vault-setup resume worker retried every
backed-off team at once each 10 minutes, about 3,500 error lines in one
5-minute window and about 45 in the next. The monitor's 5-minute window and
lack of a recovery threshold turned that steady outage into alternating alert
and OK states.

## Fix

The monitor counts the last 15 minutes against 1,500 and recovers only below
600: every 15-minute window holds a wave, so the outage is one alert. The
Grafana copy changes the same way.

## How it was found

The alert channel's history (resolve messages every 10 minutes) and the
monitor's query in 5-minute buckets.

## Prevention

None added. The OpenBao outage itself needs #1083 applied to prod and the nodes
rolled; that is tracked on the PR.

## Prior art

- `2026-10-13-pr7922-point-dss-errors-prod-at-current-log-service.md`: the same monitor, pointed at the live log service.
- `2026-10-29-pr9122-stop-alerting-on-normal-load-and-keep-dev.md`: set this monitor's 800 threshold for a 5-minute window.
