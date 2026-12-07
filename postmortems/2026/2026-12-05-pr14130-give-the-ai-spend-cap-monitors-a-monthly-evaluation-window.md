---
pr: 14130
title: "fix(monitoring): give the AI spend cap monitors a monthly evaluation window"
date: 2026-12-05
area: "monitoring"
crates:
  - "infra"
paths:
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/ai-providers.ts"
  - "infra/stacks/monitoring/prod-monitor.ts"
severity: internal
source: written
---

# fix(monitoring): give the AI spend cap monitors a monthly evaluation window

[#14130](https://github.com/macro-inc/macro/pull/14130), merged 2026-12-05.

## Symptom

`pulumi preview` of the monitoring stack failed with `400 Monitors with an
evaluation_window scheduling_option must have a current query period and vice
versa` on both Fireworks spend monitors. The Actions deploys of the stack failed
earlier with `403 Failed permission authorization checks` on dashboards, APM
retention filters, and log and span metrics.

## Root cause

The spend monitors (#9781) query `sum(current_1mo)`, a calendar-aligned period,
without the `evaluation_window` scheduling option Datadog requires with it. The
403s come from the CI `DD_APP_KEY`, a scoped application key that lacks
`dashboards_*`, `monitors_*`, `apm_retention_filter_write` and other scopes this
stack needs; the README said the CI key needed nothing.

## Fix

`prodMonitor` takes an `evaluationWindow` and sends it as `schedulingOptions`;
the spend monitors start on the 1st at 00:00 UTC. The README lists the scopes
the CI key needs; granting them is a Datadog settings change.

## How it was found

Failed "deploy pulumi service" runs for monitoring prod, then a local
authenticated preview.

## Prevention

None in code: only Datadog's validate endpoint catches it, so run an
authenticated `pulumi preview` (with `PULUMI_IGNORE_AMBIENT_PLUGINS=true`, or a
nix-provided provider overrides the locked one) before merging monitor changes.

## Prior art

- #7162: the last preview-driven fix to imported monitor scheduling settings;
  same lesson that only an authenticated preview shows these diffs.
