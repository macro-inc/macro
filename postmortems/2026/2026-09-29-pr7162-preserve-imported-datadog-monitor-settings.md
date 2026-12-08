---
pr: 7162
title: "fix(infra): preserve imported Datadog monitor settings"
date: 2026-09-29
area: "infra"
crates: []
paths:
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/adopted.ts"
  - "infra/stacks/monitoring/monitors/apm.ts"
  - "infra/stacks/monitoring/monitors/rum.ts"
severity: internal
source: enriched
---

# fix(infra): preserve imported Datadog monitor settings

[#7162](https://github.com/macro-inc/macro/pull/7162), merged 2026-09-29.

## Symptom

The first production preview after importing monitoring resources proposed updates to all 35 existing monitors.

## Root cause

The monitoring declarations did not preserve imported evaluation-window, draft, monitor-type, and host-delay settings.

## Fix

The monitoring stack preserves partial evaluation windows and the draft APM monitor, omits log-specific options from RUM monitors, and explicitly declares the provider's host-delay default. The accompanying state normalization addresses omitted host-delay values without changing the existing monitor definitions.

## How it was found

The first production preview proposed changes to all 35 imported monitors.

## Prevention

No new regression test added.

## Prior art

None found.
